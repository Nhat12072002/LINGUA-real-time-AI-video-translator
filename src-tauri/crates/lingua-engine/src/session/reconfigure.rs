//! Carries changed settings into the running session, and follows devices that come and go.

use super::{
    Breaker, Recognition, Session, Sketch, Slot, Translation, Voice, blocking, listen, listening_source, retire,
    sketch, wants_translation,
};
use crate::language::LanguageTracker;
use lingua_types::{
    ActiveService, AppResult, CaptureSource, LOCAL_CONNECTION_ID, LocalModelKind, NoticeLevel, Settings, VoiceRef,
};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// How often LINGUA looks which devices are there.
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 1_000 });
/// LINGUA returns to a device after it was there so many times in a row. Following one that comes and
/// goes would tear the dialogue apart.
const STEADY: u32 = 5;
/// Pause before a service is opened again that could not be reached.
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 5_000 });

/// Something has changed that the settings do not show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Renewal {
    /// The key, the address or the models of a connection.
    Connection(String),
    /// A model of this kind was installed on this computer.
    Model(LocalModelKind),
}

impl Renewal {
    /// Whether a service of this connection, which works with these kinds of models, can be another one now.
    fn concerns(&self, connection_id: &str, models: &[LocalModelKind]) -> bool {
        match self {
            Self::Connection(id) => id == connection_id,
            Self::Model(kind) => connection_id == LOCAL_CONNECTION_ID && models.contains(kind),
        }
    }
}

/// Handles one change after the other. Changes that arrive meanwhile are taken together.
///
/// `active` are the settings with which the services were opened. They can be out of date already.
pub(super) async fn run(session: Arc<Session>, mut active: Arc<Settings>) {
    let mut changes = session.settings.subscribe();
    let mut news = session.renewals.subscribe();
    let mut seen = 0;
    let mut tried = Instant::now();
    let mut replaced = vec![];
    loop {
        let wanted = changes.borrow_and_update().clone();
        let mut renewals = vec![];
        session.renewals.send_if_modified(|all| {
            renewals = std::mem::take(all);
            false
        });
        // The voice may have been switched off and on again while something else was loading.
        let misses_voice = wanted.features.voice && matches!(session.voice(), Slot::Off);
        let work = async {
            if wanted != active || !renewals.is_empty() || misses_voice {
                adopt(&session, &active, &wanted, &renewals, &mut replaced).await;
                // The user expects to see the effect at once.
                seen = STEADY;
            }
            follow_devices(&session, &wanted, &mut seen).await;
            free_models(&session, &mut replaced).await;
        };
        tokio::select! {
            _ = session.hush.cancelled() => return,
            _ = work => {}
        }
        active = wanted;
        let look = async {
            tokio::time::sleep(LOOK).await;
            if tried.elapsed() > PAUSE {
                try_again(&session, &active).await;
                tried = Instant::now();
            }
        };
        let changed = tokio::select! {
            _ = session.hush.cancelled() => return,
            changed = changes.changed() => changed,
            changed = news.changed() => changed,
            () = look => Ok(()),
        };
        if changed.is_err() {
            return;
        }
    }
}

/// Opens what could not be reached when it was needed. Meanwhile everything else has gone on without it.
async fn try_again(session: &Arc<Session>, settings: &Settings) {
    if matches!(session.translation(), Slot::Broken(error) if error.retryable) {
        change_translation(session, settings).await;
    }
    if matches!(session.voice(), Slot::Broken(error) if error.retryable) {
        change_voice(session, settings).await;
    }
}

/// Exchanges the services that the settings or `renewals` concern. All others go on with their work.
/// A recogniser that is not the current one any more comes to the `replaced` ones.
async fn adopt(
    session: &Arc<Session>,
    old: &Settings,
    new: &Settings,
    renewals: &[Renewal],
    replaced: &mut Vec<Arc<Recognition>>,
) {
    let target_changed = old.translation.target_language != new.translation.target_language;
    if target_changed {
        let mut book = session.book();
        book.conversation.forget_translations();
        book.speakers.uncast();
    }

    // These two decide about every service.
    let has_other_threads = old.performance.threads != new.performance.threads;
    let general = has_other_threads || old.privacy.local_only != new.privacy.local_only;
    let is_stale = |service: &ActiveService, models: &[LocalModelKind]| {
        renewals.iter().any(|renewal| renewal.concerns(&service.connection_id, models))
    };

    // Without live text nobody writes along.
    let recognition = |s: &Settings| {
        let r = &s.recognition;
        (r.service.clone(), r.source_language.clone(), r.live_preview)
    };
    let models = [LocalModelKind::Recognition, LocalModelKind::InstantText];
    let running = session.recognition().service.info.clone();
    let chosen = &new.recognition.service.connection_id;
    // Another recogniser goes on while the chosen one waits for its key, its model or the permission to go online.
    let has_arrived = renewals.iter().any(|r| r.concerns(chosen, &models));
    let is_affected = general && (has_other_threads || !running.is_local || running.connection_id != *chosen);
    if is_affected || has_arrived || is_stale(&running, &models) || recognition(old) != recognition(new) {
        replaced.extend(change_recognition(session, new).await);
        // Loading the other services takes long, and it needs memory as well.
        free_models(session, replaced).await;
    }
    let listening = |s: &Settings| (s.recognition.latency_mode, s.recognition.voice_threshold.to_bits());
    if listening(old) != listening(new) {
        tune(session, new);
    }
    let wanted = new.recognition.identify_speakers;
    // The model for this may have been installed just now.
    if wanted != old.recognition.identify_speakers || (wanted && !renewals.is_empty() && session.identifier().is_none())
    {
        let identifier = wanted.then(|| session.ports.services.speaker_identifier(new)).flatten();
        session.stages_mut().identifier = identifier;
    }
    // On this computer the mode and the languages decide which model translates.
    let model = |s: &Settings| {
        let (target, source) = (s.translation.target_language.clone(), s.recognition.source_language.clone());
        (s.recognition.latency_mode, target, source)
    };
    let translation = |s: &Settings| (wants_translation(s), s.translation.service.clone(), model(s));
    let models = [LocalModelKind::Translation, LocalModelKind::QuickTranslation];
    let renewed = match session.translation() {
        Slot::On(stage) => is_stale(&stage.service.info, &models),
        Slot::Broken(_) => !renewals.is_empty(),
        Slot::Off => false,
    };
    if general || renewed || translation(old) != translation(new) {
        change_translation(session, new).await;
    }
    let drafts = |s: &Settings| (wants_translation(s), s.recognition.live_preview, model(s));
    let has_new_pack = renewals.iter().any(|r| r.concerns(LOCAL_CONNECTION_ID, &[LocalModelKind::QuickTranslation]));
    if general || has_new_pack || drafts(old) != drafts(new) {
        let sketch = Sketch::open(sketch::wanted(session, new)).await;
        session.stages_mut().sketch = sketch;
        session.new_words.notify_one();
    }
    let speech = |s: &Settings| {
        let language = &s.translation.target_language;
        // A chosen voice decides which service speaks.
        let speaker = s.dubbing.voices.get(language).map_or(&s.dubbing.service.connection_id, |v| &v.connection_id);
        (s.features.voice, s.dubbing.service.clone(), speaker.clone(), language.clone())
    };
    let renewed = match session.voice() {
        // Everybody hears when it breaks off, so it goes on whenever it can. An online voice that the
        // user has just forbidden is silent already, and the chosen one comes back when it is allowed again.
        Slot::On(stage) => {
            let belongs_to_another = || {
                let service = session.ports.services.synthesizer(new);
                service.is_ok_and(|s| s.info.connection_id != stage.service.info.connection_id)
            };
            has_other_threads || is_stale(&stage.service.info, &[]) || (general && belongs_to_another())
        }
        Slot::Broken(_) => general || !renewals.is_empty() || old.dubbing != new.dubbing,
        Slot::Off => new.features.voice,
    };
    // Another voice stands in for a chosen one that is not installed. Another language has a choice of its own.
    let has_stand_in = || session.voice().on().is_some_and(|voice| voice.misses_choice(new));
    let had_stand_in = !target_changed && has_stand_in();
    if renewed || speech(old) != speech(new) {
        change_voice(session, new).await;
    } else if let Slot::On(voice) = session.voice() {
        if is_stale(&voice.service.info, &[LocalModelKind::Voice]) || !voice.knows_choice(new) {
            voice.look_again(session, new).await;
        }
        if (&old.dubbing, &old.audio) != (&new.dubbing, &new.audio) {
            voice.settings_changed();
        }
    }
    // Speakers keep their voices when their service is opened again.
    if let Slot::On(voice) = session.voice() {
        let has_arrived = had_stand_in && !has_stand_in();
        if has_arrived {
            session.recordings.clear();
        }
        if has_arrived || casting(old) != casting(new) {
            recast(session, &voice, new);
        }
        voice.voices_changed();
    }
    if old.audio.source != new.audio.source
        && let Err(error) = change_source(session).await
    {
        session.board.problem("The audio source was not changed", &error);
    }
}

/// Frees the models that only the `replaced` recognisers needed. That has to wait for their last lines, which
/// would load them again.
async fn free_models(session: &Session, replaced: &mut Vec<Arc<Recognition>>) {
    if replaced.is_empty() || replaced.iter().any(|old| Arc::strong_count(old) > 1) {
        return;
    }
    let _ = retire(std::mem::take(replaced)).await;
    session.recognition().service.worker.free_others().await;
}

/// Returns the old recogniser when there is another one now.
async fn change_recognition(session: &Session, settings: &Settings) -> Option<Arc<Recognition>> {
    let opened = async {
        let service = session.ports.services.recognizer(settings)?;
        service.worker.prepare().await?;
        let live = session.writer(service.worker.listen().await?);
        AppResult::Ok((service, live))
    };
    match opened.await {
        Ok((service, live)) => {
            session.board.update(|s| s.recognition = Some(service.info.clone()));
            let language = settings.recognition.source_language.clone();
            // What was detected before the user chose a language says nothing about now.
            if language != session.recognition().language {
                session.book().language = LanguageTracker::default();
                session.board.update(|s| s.detected_language = None);
            }
            let recognition = Arc::new(Recognition { service, breaker: Breaker::default(), language });
            let old = std::mem::replace(&mut session.stages_mut().recognition, recognition);
            session.tell_ears(listen::Command::Write(live));
            return Some(old);
        }
        // The old provider may go on in the old language, unless the user has just forbidden it.
        Err(error) if settings.privacy.local_only && !session.recognition().service.info.is_local => {
            session.fail(error);
        }
        Err(error) => session.board.problem("The speech recognition was not changed", &error),
    }
    None
}

fn tune(session: &Session, settings: &Settings) {
    match session.ports.services.voice_detector(settings) {
        Ok(detector) => {
            let mode = settings.recognition.latency_mode;
            session.tell_ears(listen::Command::Tune { detector, mode });
        }
        Err(error) => session.board.problem("The voice detector was not changed", &error),
    }
}

async fn change_translation(session: &Session, settings: &Settings) {
    if !wants_translation(settings) {
        session.board.update(|s| s.translation = None);
        session.stages_mut().translation = Slot::Off;
        return;
    }
    let opened = async { Translation::open(session.ports.services.translator(settings)?).await };
    let slot = match opened.await {
        Ok(translation) => Slot::On(translation),
        Err(error) => {
            session.board.problem("The translation is not available", &error);
            Slot::Broken(error)
        }
    };
    session.board.update(|s| s.translation = slot.on().map(|t| t.service.info.clone()));
    retire(std::mem::replace(&mut session.stages_mut().translation, slot));
}

async fn change_voice(session: &Arc<Session>, settings: &Settings) {
    let old = std::mem::replace(&mut session.stages_mut().voice, Slot::Off);
    if let Slot::On(old) = old {
        old.silence();
    }
    session.board.update(|s| s.speech = None);
    if !settings.features.voice {
        return;
    }
    let opened = async { Voice::open_in_time(session, session.ports.services.synthesizer(settings)?).await };
    session.put_voice(opened.await);
}

/// What decides about the voices of the speakers.
fn casting(settings: &Settings) -> (bool, Option<&VoiceRef>) {
    (settings.dubbing.auto_assign, settings.dubbing.voices.get(&settings.translation.target_language))
}

/// Gives the speakers new voices, except those that got theirs from the user.
fn recast(session: &Session, voice: &Voice, settings: &Settings) {
    let mut book = session.book();
    book.speakers.uncast();
    voice.cast(&mut book.speakers, settings);
    session.publish_speakers(&book);
}

/// Returns when LINGUA listens to the new source and the status shows it.
async fn change_source(session: &Arc<Session>) -> AppResult<()> {
    let stream = session.open_capture().await?;
    let (done, is_done) = oneshot::channel();
    session.tell_ears(listen::Command::Source(stream, done));
    let _ = is_done.await;
    Ok(())
}

/// Compares the source that is open with the one that should be, when the user has chosen a device.
///
/// The voice of LINGUA can move to this device at any time. Then LINGUA must not listen to it any
/// more. The device itself can also be gone for a while. In both cases LINGUA hears all applications
/// until it can return. `seen` counts how often in a row that was possible.
///
/// Without a live voice LINGUA stays on the device, but it has to ignore the samples that play there.
async fn follow_devices(session: &Arc<Session>, settings: &Arc<Settings>, seen: &mut u32) {
    let CaptureSource::Device { device_id } = settings.audio.source.clone() else { return };
    let Some(open) = session.board.status().capture else { return };
    let looking = {
        let (session, settings, device_id) = (session.clone(), settings.clone(), device_id.clone());
        move || Ok((session.own_device(&settings), session.ports.sound.is_connected(&device_id)))
    };
    let Ok((own_device, is_there)) = blocking(looking).await else { return };
    let is_excluded = own_device.as_ref() != Some(&device_id);
    if open.source == settings.audio.source && open.excludes_own_voice != is_excluded {
        session.tell_ears(listen::Command::OwnVoice { is_excluded });
    }

    let (source, _) = listening_source(settings, own_device.as_ref());
    let must_leave = source == CaptureSource::System;
    if source == open.source || !(must_leave || is_there) {
        *seen = 0;
        return;
    }
    *seen += 1;
    if !must_leave && *seen < STEADY {
        return;
    }
    *seen = 0;
    match change_source(session).await {
        Ok(()) => {
            let label = session.board.status().capture.map(|c| c.label).unwrap_or_default();
            session.board.notice(NoticeLevel::Info, "The audio source has changed", format!("Source: {label}."));
        }
        Err(error) if must_leave => session.board.problem("The audio source was not changed", &error),
        // Another program may use the device alone. All applications are still heard.
        Err(_) => {}
    }
}
