//! Speaks the translation.
//!
//! One task owns the player, the schedule and the volume of the original sound.
//! Voices are generated beside it and handed over while they are still arriving.

use super::{Book, Breaker, Session, VOICE_LIMIT, blocking};
use crate::board::Work;
use crate::ports::{OriginalSound, Service, VoiceOutput};
use crate::recordings::Recording;
use crate::speakers::{SpeakerTracker, pick_voice};
use lingua_audio::playback::schedule::{Decision, ScheduleConfig, Scheduler};
use lingua_audio::playback::{PlayerEvent, VoiceLine};
use lingua_audio::volume::{MUTED_LEVEL, VolumeTarget};
use lingua_providers::{SpeechRequest, SpeechSynthesizer};
use lingua_types::{
    ActiveService, AppError, AppResult, CaptureSource, ErrorCode, Gender, LOCAL_CONNECTION_ID, OriginalAudio, Settings,
    SpeakerProfile, VoiceRef, VoiceStatus, WINDOWS_CONNECTION_ID, find_language,
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, mpsc};
use tokio_util::sync::CancellationToken;

/// How often the schedule is checked while something waits.
const TICK: Duration = Duration::from_millis(40);
/// Nobody hears a smaller change of the speed.
const PACE_STEP: f32 = 0.02;
/// The original sound stays low this long after a line, because the next line
/// often follows. Without it the volume would pump.
const STAY_LOW_MS: i64 = 500;
const CLOUD_REQUESTS: usize = 2;
/// Protects against a provider that never stops talking.
const LONGEST_VOICE_S: usize = 60;

pub(crate) struct Voice {
    pub service: Service<dyn SpeechSynthesizer>,
    /// Everything that the service offers, also what is not installed or speaks another language.
    voices: Mutex<Arc<[lingua_types::Voice]>>,
    language: String,
    slots: Semaphore,
    /// One for each voice. When the provider has lost one of them, the others can still speak.
    breakers: Mutex<HashMap<String, Arc<Breaker>>>,
    messages: mpsc::UnboundedSender<Message>,
    cancel: CancellationToken,
    /// The chosen playback device cannot be used, so the default one plays.
    is_replaced: AtomicBool,
}

enum Message {
    /// A line was heard and will be spoken once it is translated.
    Expect {
        sequence: i64,
        end_ms: i64,
    },
    Speak {
        sequence: i64,
    },
    /// There will be no voice for this line.
    Forget {
        sequence: i64,
    },
    /// The first audio arrived. More follows in the channel.
    Ready {
        sequence: i64,
        audio: Audio,
        cancel: CancellationToken,
    },
    Failed {
        sequence: i64,
        error: AppError,
        cancel: CancellationToken,
    },
    Player(PlayerEvent),
    CaptureChanged,
    SettingsChanged,
    VoicesChanged,
}

struct Audio {
    rate: u32,
    chunks: std::sync::mpsc::Receiver<Vec<f32>>,
    /// Set when nothing more comes to the `chunks`.
    has_arrived: Arc<AtomicBool>,
}

impl Voice {
    /// Like [`Self::open`], but nobody waits long for a provider that does not answer.
    pub async fn open_in_time(session: &Arc<Session>, service: Service<dyn SpeechSynthesizer>) -> AppResult<Arc<Self>> {
        let limit = if service.info.is_local { Duration::MAX } else { VOICE_LIMIT };
        let message = format!("{} did not answer in time.", service.info.name);
        let late = AppError::new(ErrorCode::Timeout, message).with_hint("LINGUA tries again by itself.");
        tokio::time::timeout(limit, Self::open(session, service)).await.unwrap_or(Err(late))
    }

    /// Loads the voice, opens the playback device and starts to wait for lines. Gives up as soon as the
    /// user does not want to hear it any more.
    pub async fn open(session: &Arc<Session>, service: Service<dyn SpeechSynthesizer>) -> AppResult<Arc<Self>> {
        tokio::select! {
            biased;
            () = unwanted(session, &service.info) => Err(AppError::cancelled()),
            voice = Self::load(session, service.clone()) => voice,
        }
    }

    async fn load(session: &Arc<Session>, service: Service<dyn SpeechSynthesizer>) -> AppResult<Arc<Self>> {
        let settings = session.settings();
        let language = settings.translation.target_language.clone();
        let voices = service.worker.voices().await?;
        if !voices.iter().any(|v| v.installed && v.speaks(&language)) {
            let name = find_language(&language).map_or(language.as_str(), |l| l.name);
            let message = format!("{} has no voice for {name}.", service.info.name);
            // The languages of an online provider depend on its model.
            let hint = if service.info.model.is_some() && !service.info.is_local {
                "Choose another model for the voice, another provider, or another language."
            } else {
                "Choose another provider or download a voice in the voice library."
            };
            return Err(AppError::new(ErrorCode::UnsupportedLanguage, message).with_hint(hint));
        }
        let (messages, inbox) = mpsc::unbounded_channel();
        let voice = Arc::new(Self {
            slots: Semaphore::new(if service.info.is_local { 1 } else { CLOUD_REQUESTS }),
            service,
            voices: Mutex::new(voices.into()),
            language,
            breakers: Mutex::default(),
            messages: messages.clone(),
            cancel: session.cancel.child_token(),
            is_replaced: AtomicBool::new(false),
        });
        let first = voice.choose(None, &settings);
        let sound = session.ports.sound.clone();
        let device = settings.audio.output_device_id.clone();
        let (player, ()) = tokio::try_join!(
            blocking(move || {
                sound.open_voice(device, Box::new(move |event| drop(messages.send(Message::Player(event)))))
            }),
            async { if let Some(v) = &first { voice.service.worker.prepare(&v.voice_id).await } else { Ok(()) } },
        )?;
        let speaker = Speaker {
            session: session.clone(),
            voice: voice.clone(),
            schedule: Scheduler::new(schedule_config(&settings)),
            lines: HashMap::new(),
            loaded: first.into_iter().map(|v| v.voice_id).collect(),
            player,
            original: None,
            playing: None,
            speed: 1.0,
            pace: 1.0,
            has_arrived: Arc::default(),
            held: false,
            lowered: false,
            quiet_since_ms: 0,
        };
        session.tasks.spawn(speaker.run(inbox));
        // The voices of others load while the session waits for the larger models.
        voice.voices_changed();
        Ok(voice)
    }

    fn send(&self, message: Message) {
        let _ = self.messages.send(message);
    }

    pub fn expect(&self, sequence: i64, end_ms: i64) {
        self.send(Message::Expect { sequence, end_ms });
    }

    pub fn speak(&self, sequence: i64) {
        self.send(Message::Speak { sequence });
    }

    pub fn forget(&self, sequence: i64) {
        self.send(Message::Forget { sequence });
    }

    pub fn capture_changed(&self) {
        self.send(Message::CaptureChanged);
    }

    pub fn settings_changed(&self) {
        self.send(Message::SettingsChanged);
    }

    /// Somebody may speak with another voice from now on.
    pub fn voices_changed(&self) {
        self.send(Message::VoicesChanged);
    }

    fn voices(&self) -> Arc<[lingua_types::Voice]> {
        self.voices.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether the voice for the language, as the user has chosen it, is in the list of this service.
    pub fn knows_choice(&self, settings: &Settings) -> bool {
        let chosen = settings.dubbing.voices.get(&self.language);
        let own = chosen.filter(|voice| voice.connection_id == self.service.info.connection_id);
        own.is_none_or(|own| self.voices().iter().any(|voice| voice.reference() == *own))
    }

    /// Whether the voice that the user has chosen for the language is known, but not installed.
    pub fn misses_choice(&self, settings: &Settings) -> bool {
        let chosen = settings.dubbing.voices.get(&self.language);
        chosen.is_some_and(|own| self.voices().iter().any(|voice| voice.reference() == *own && !voice.installed))
    }

    /// More voices were installed, or the user has named one by its id. All others go on speaking.
    pub async fn look_again(&self, session: &Session, settings: &Settings) {
        let voices = async { session.ports.services.synthesizer(settings)?.worker.voices().await };
        let found = tokio::select! {
            biased;
            () = unwanted(session, &self.service.info) => return,
            found = voices => found,
        };
        match found {
            Ok(voices) => *self.voices.lock().unwrap_or_else(|e| e.into_inner()) = voices.into(),
            Err(error) => tracing::warn!(%error, "the new voices are not known"),
        }
    }

    /// True while the default playback device stands in for the chosen one.
    pub fn is_replaced(&self) -> bool {
        self.is_replaced.load(Ordering::Relaxed)
    }

    /// Ends the stage. The voice stops at once.
    pub fn silence(&self) {
        self.cancel.cancel();
    }

    /// Gives every speaker without a voice one of their own. True when something changed.
    pub fn cast(&self, speakers: &mut SpeakerTracker, settings: &Settings) -> bool {
        let preferred = settings.dubbing.voices.get(&self.language);
        let mode = settings.recognition.latency_mode;
        settings.dubbing.auto_assign && speakers.cast(&self.voices(), &self.language, preferred, mode)
    }

    /// The voice of a line: that of the speaker, else the one the user prefers, else any.
    fn choose(&self, speaker: Option<&SpeakerProfile>, settings: &Settings) -> Option<VoiceRef> {
        let all = self.voices();
        let can_speak = |v: &lingua_types::Voice| v.installed && v.speaks(&self.language);
        let usable = |wanted: &&VoiceRef| match all.iter().find(|v| v.reference() == **wanted) {
            Some(voice) => can_speak(voice),
            None => self.takes_any_id() && wanted.connection_id == self.service.info.connection_id,
        };
        let own = speaker.filter(|s| settings.dubbing.auto_assign || s.voice_locked).and_then(|s| s.voice.as_ref());
        let preferred = settings.dubbing.voices.get(&self.language);
        let mode = settings.recognition.latency_mode;
        let any = || {
            let voices: Vec<_> = all.iter().filter(|v| can_speak(v)).collect();
            pick_voice(&voices, Gender::Unknown, None, &HashMap::new(), mode)
        };
        own.filter(usable).or(preferred.filter(usable)).cloned().or_else(any)
    }

    /// The voices that the next lines can need: the one for everybody, those of the known speakers, and those
    /// that the next man and the next woman would get.
    fn needed(&self, session: &Session) -> Vec<VoiceRef> {
        let settings = session.settings();
        let expects_others = settings.dubbing.auto_assign && session.identifier().is_some();
        let book = session.book();
        let known = book.speakers.profiles();
        let mut needed: Vec<_> =
            [None].into_iter().chain(known.iter().map(Some)).filter_map(|s| self.choose(s, &settings)).collect();
        if expects_others {
            let preferred = settings.dubbing.voices.get(&self.language);
            let mode = settings.recognition.latency_mode;
            needed.extend(book.speakers.next_voices(&self.voices(), &self.language, preferred, mode));
        }
        needed
    }

    /// Whether the user can enter the id of a voice that is not in the list. A server may know more voices
    /// than it lists. The lists of this computer are complete.
    fn takes_any_id(&self) -> bool {
        ![LOCAL_CONNECTION_ID, WINDOWS_CONNECTION_ID].contains(&self.service.info.connection_id.as_str())
    }

    /// What the line says now, and whose voice it has. `None` when there is nothing to say.
    fn request(&self, book: &Book, sequence: i64, settings: &Settings) -> Option<(SpeechRequest, String, i64)> {
        let line = book.line(sequence).filter(|l| l.target_language == self.language)?;
        let speaker = line.speaker_id.as_deref().and_then(|id| book.speakers.get(id));
        let mut tuning = settings.dubbing.tuning.clone();
        if !self.service.worker.capabilities().speed {
            tuning.speed = 1.0; // the player changes the speed instead
        }
        let request = SpeechRequest {
            // Dots alone make no sound, and some services take money for them.
            text: line.translated_text.clone().filter(|t| t.chars().any(char::is_alphanumeric))?,
            language: self.language.clone(),
            voice_id: self.choose(speaker, settings)?.voice_id,
            tuning,
        };
        Some((request, line.id.clone(), line.end_ms))
    }

    fn breaker(&self, voice_id: &str) -> Arc<Breaker> {
        let mut breakers = self.breakers.lock().unwrap_or_else(|e| e.into_inner());
        breakers.entry(voice_id.to_owned()).or_default().clone()
    }

    /// Generates the voice of one line and passes the audio on as it arrives.
    async fn generate(&self, session: &Session, sequence: i64, cancel: &CancellationToken) -> AppResult<()> {
        let _permit = self.slots.acquire().await.map_err(|_| AppError::cancelled())?;
        let ordered = self.request(&session.book(), sequence, &session.settings());
        let Some((request, segment_id, line_end_ms)) = ordered else {
            self.forget(sequence);
            return Ok(());
        };
        session.change(sequence, |l| {
            // Nobody waits for a line that was skipped a moment ago.
            if !cancel.is_cancelled() {
                l.voice_status = VoiceStatus::Generating;
            }
        });
        let _busy = session.board.busy(Work::GeneratingVoice);
        let started = Instant::now();
        let breaker = self.breaker(&request.voice_id);
        let mut stream = session
            .patiently(&breaker, self.service.info.is_local, line_end_ms, || {
                let (worker, request, cancel) = (self.service.worker.clone(), request.clone(), cancel.clone());
                async move { worker.synthesize(&request, &cancel).await }
            })
            .await?;
        let (sender, chunks) = std::sync::mpsc::channel();
        let mut chunks = Some(chunks);
        let has_arrived = Arc::new(AtomicBool::new(false));
        let mut all: Vec<f32> = vec![];
        let is_whole = loop {
            let Some(chunk) = stream.chunks.recv().await else { break true };
            match chunk {
                Ok(chunk) if chunk.is_empty() => continue,
                Ok(chunk) => {
                    all.extend_from_slice(&chunk);
                    let _ = sender.send(chunk);
                }
                Err(error) if all.is_empty() => return Err(error),
                // Half a line is better than none.
                Err(error) => {
                    session.board.problem("A voice line is incomplete", &error);
                    break false;
                }
            }
            if let Some(chunks) = chunks.take() {
                let voice_ms = started.elapsed().as_millis() as u32;
                session.stats().voice.record(voice_ms);
                session.change(sequence, |l| l.latency.voice_ms = Some(voice_ms));
                let audio = Audio { rate: stream.rate, chunks, has_arrived: has_arrived.clone() };
                self.send(Message::Ready { sequence, audio, cancel: cancel.clone() });
            }
            if all.len() > LONGEST_VOICE_S * stream.rate as usize {
                break false;
            }
        };
        has_arrived.store(true, Ordering::Relaxed);
        if all.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidResponse, "The provider returned no audio."));
        }
        // The user may have corrected the line meanwhile, and cannot do it now while the book is locked.
        let book = session.book();
        let is_current = self
            .request(&book, sequence, &session.settings())
            .is_some_and(|(now, ..)| now.text == request.text && now.voice_id == request.voice_id);
        if is_whole && is_current {
            let voice = VoiceRef { connection_id: self.service.info.connection_id.clone(), voice_id: request.voice_id };
            let has_speed = self.service.worker.capabilities().speed;
            session.recordings.put(&segment_id, Recording { samples: all.into(), rate: stream.rate, voice, has_speed });
        }
        Ok(())
    }
}

/// Whether the user wants to hear this service. An online one must be silent when nothing may leave this
/// computer.
pub(super) fn is_wanted(service: &ActiveService, settings: &Settings) -> bool {
    settings.features.voice && (service.is_local || !settings.privacy.local_only)
}

/// Completes when the user does not want to hear it any more.
async fn unwanted(session: &Session, service: &ActiveService) {
    let _ = session.settings.subscribe().wait_for(|settings| !is_wanted(service, settings)).await;
}

fn schedule_config(settings: &Settings) -> ScheduleConfig {
    let d = &settings.dubbing;
    ScheduleConfig { pause_ms: d.pause_ms, delay_ms: d.delay_ms, max_lag_ms: d.max_lag_ms, catch_up: d.catch_up }
}

#[derive(Default)]
struct Pending {
    cancel: CancellationToken,
    audio: Option<Audio>,
}

/// The task behind [`Voice`].
struct Speaker {
    session: Arc<Session>,
    voice: Arc<Voice>,
    schedule: Scheduler,
    /// Lines that were not spoken yet.
    lines: HashMap<i64, Pending>,
    /// Ids of the voices that are loaded, or that somebody is loading.
    loaded: HashSet<String>,
    player: Box<dyn VoiceOutput>,
    original: Option<Box<dyn OriginalSound>>,
    playing: Option<i64>,
    /// How fast the user wants the current line, when the player has to see to it.
    speed: f32,
    /// How much faster the current line is spoken to catch up.
    pace: f32,
    /// Whether the current line is here as a whole.
    has_arrived: Arc<AtomicBool>,
    /// The user listens to a voice sample, so this voice is silent.
    held: bool,
    /// The original sound is turned down for a spoken line.
    lowered: bool,
    quiet_since_ms: i64,
}

impl Speaker {
    async fn run(mut self, mut inbox: mpsc::UnboundedReceiver<Message>) {
        self.take_volume().await;
        loop {
            let waiting = self.lowered || self.playing.is_some() || self.schedule.waiting() > 0;
            let message = tokio::select! {
                biased;
                _ = self.voice.cancel.cancelled() => break,
                message = inbox.recv() => message,
                _ = tokio::time::sleep(TICK), if waiting => None,
            };
            self.make_room();
            if let Some(message) = message {
                self.handle(message).await;
            }
            self.advance();
        }
        self.finish().await;
    }

    async fn finish(mut self) {
        self.player.stop();
        let left: Vec<i64> = self.lines.keys().copied().chain(self.playing).collect();
        left.into_iter().for_each(|sequence| self.skip(sequence));
        self.session.speaking(false);
        self.session.board.activity(|a| a.playing_voice = false);
        // Closing the device and restoring the volume takes a moment.
        let _ = tokio::task::spawn_blocking(move || drop((self.player, self.original))).await;
    }

    /// Stops for a voice sample. The lines wait until it is over.
    fn make_room(&mut self) {
        let held = self.session.has_sample();
        if held == self.held {
            return;
        }
        self.held = held;
        self.schedule.pause(held);
        if held {
            self.player.stop();
        }
    }

    async fn handle(&mut self, message: Message) {
        match message {
            Message::Expect { sequence, end_ms } => {
                if self.schedule.expect(sequence, end_ms) {
                    self.lines.insert(sequence, Pending::default());
                } else {
                    self.skip(sequence);
                }
            }
            Message::Speak { sequence } => {
                let Some(line) = self.lines.get_mut(&sequence) else { return };
                // The line may have a voice already that says something else.
                std::mem::take(line).cancel.cancel();
                self.schedule.renew(sequence);
                let (session, voice, cancel) = (self.session.clone(), self.voice.clone(), line.cancel.clone());
                self.session.tasks.spawn(async move {
                    let result = tokio::select! {
                        _ = cancel.cancelled() => return,
                        _ = voice.cancel.cancelled() => return,
                        result = voice.generate(&session, sequence, &cancel) => result,
                    };
                    if let Err(error) = result {
                        voice.send(Message::Failed { sequence, error, cancel });
                    }
                });
            }
            Message::Forget { sequence } => {
                if self.lines.contains_key(&sequence) {
                    self.schedule.remove(sequence);
                    self.skip(sequence);
                }
            }
            // The line got another voice meanwhile, or it was given up.
            Message::Ready { cancel, .. } | Message::Failed { cancel, .. } if cancel.is_cancelled() => {}
            Message::Ready { sequence, audio, .. } => {
                if let Some(line) = self.lines.get_mut(&sequence) {
                    line.audio = Some(audio);
                    self.schedule.ready(sequence);
                    self.session.change(sequence, |l| l.voice_status = VoiceStatus::Ready);
                }
            }
            Message::Failed { sequence, error, .. } => {
                self.schedule.remove(sequence);
                if self.lines.remove(&sequence).is_some() && !error.is_cancelled() {
                    self.session.change(sequence, |l| {
                        l.voice_status = VoiceStatus::Failed;
                        l.error = Some(error.message.clone());
                    });
                    self.session.board.problem("A line could not be spoken", &error);
                }
            }
            Message::Player(event) => self.player_event(event),
            Message::VoicesChanged => self.load_voices(),
            Message::CaptureChanged => self.take_volume().await,
            Message::SettingsChanged => {
                let settings = self.session.settings();
                self.schedule.set_config(schedule_config(&settings));
                self.player.set_device(settings.audio.output_device_id.clone());
                // Taking the volume anew would let the original through for a moment.
                if self.original.is_none() || settings.audio.original_audio == OriginalAudio::Keep {
                    self.take_volume().await;
                } else {
                    self.set_volume();
                }
            }
        }
    }

    /// Loads what the next lines can need, so that nobody waits for a voice in the middle of the dialogue. An
    /// error comes up again with the line that needs the voice.
    fn load_voices(&mut self) {
        // An online voice needs no time.
        if !self.voice.service.info.is_local {
            return;
        }
        let mut needed = self.voice.needed(&self.session);
        needed.retain(|voice| self.loaded.insert(voice.voice_id.clone()));
        let voice = self.voice.clone();
        self.session.tasks.spawn(async move {
            for wanted in needed {
                let loaded = tokio::select! {
                    biased;
                    () = voice.cancel.cancelled() => return,
                    loaded = voice.service.worker.prepare(&wanted.voice_id) => loaded,
                };
                if let Err(error) = loaded {
                    tracing::warn!(voice = wanted.voice_id, %error, "a voice could not be loaded in advance");
                }
            }
        });
    }

    fn player_event(&mut self, event: PlayerEvent) {
        let now_ms = self.session.clock.now_ms();
        match event {
            PlayerEvent::Started { id } if self.playing == Some(id as i64) => {
                self.session.board.activity(|a| a.playing_voice = true);
                let mut delay_ms = 0;
                self.session.change(id as i64, |l| {
                    delay_ms = (now_ms - l.end_ms).max(0) as u32;
                    l.voice_status = VoiceStatus::Playing;
                    l.latency.voice_delay_ms = Some(delay_ms);
                });
                self.session.stats().voice_delay.record(delay_ms);
            }
            PlayerEvent::Finished { id, completed } if self.playing == Some(id as i64) => {
                self.playing = None;
                self.quiet_since_ms = now_ms;
                self.schedule.finished(now_ms);
                self.session.speaking(false);
                self.session.board.activity(|a| a.playing_voice = false);
                self.session.change(id as i64, |l| {
                    l.voice_status = if completed { VoiceStatus::Played } else { VoiceStatus::Skipped };
                });
            }
            PlayerEvent::DeviceProblem(error) => {
                self.voice.is_replaced.store(true, Ordering::Relaxed);
                self.session.board.problem("The device for the voice has a problem", &error);
            }
            PlayerEvent::DeviceReady => self.voice.is_replaced.store(false, Ordering::Relaxed),
            _ => {}
        }
    }

    /// Starts and drops lines as the schedule demands.
    fn advance(&mut self) {
        let now_ms = self.session.clock.now_ms();
        while let Some(decision) = self.schedule.next(now_ms) {
            match decision {
                Decision::Play { sequence, speed } => self.play(sequence, speed),
                Decision::Drop { sequence } => {
                    self.session.stats().dropped_voices += 1;
                    self.skip(sequence);
                }
            }
        }
        self.hurry(now_ms);
        let quiet = self.playing.is_none() && now_ms - self.quiet_since_ms > STAY_LOW_MS;
        if self.lowered && quiet && !self.held {
            self.lowered = false;
            self.set_volume();
        }
    }

    /// A line that waits makes the current one faster. That one never gets slower again, so the voice does not waver.
    fn hurry(&mut self, now_ms: i64) {
        let pace = self.schedule.speed_for_the_rest(now_ms);
        // An online voice that still arrives would only break into pieces.
        let can_hurry = self.playing.is_some() && self.has_arrived.load(Ordering::Relaxed);
        if can_hurry && pace >= self.pace + PACE_STEP {
            self.pace = pace;
            self.player.set_speed(self.speed * pace);
        }
    }

    fn play(&mut self, sequence: i64, catch_up: f32) {
        let Some(audio) = self.lines.remove(&sequence).and_then(|l| l.audio) else {
            // Cannot happen, because only ready lines are played. The dialogue must go on anyway.
            return self.schedule.finished(self.session.clock.now_ms());
        };
        let tuning = self.session.settings().dubbing.tuning.clone();
        self.speed = if self.voice.service.worker.capabilities().speed { 1.0 } else { tuning.speed };
        self.pace = catch_up;
        self.has_arrived = audio.has_arrived;
        self.playing = Some(sequence);
        self.lowered = true;
        self.set_volume();
        self.session.speaking(true);
        self.player.play(VoiceLine {
            id: sequence as u64,
            rate: audio.rate,
            audio: audio.chunks,
            speed: self.speed * self.pace,
            pitch: tuning.pitch,
            gain: tuning.volume,
        });
    }

    /// The line will not be spoken.
    fn skip(&mut self, sequence: i64) {
        if let Some(line) = self.lines.remove(&sequence) {
            line.cancel.cancel();
        }
        self.session.change(sequence, |l| {
            if l.voice_status != VoiceStatus::Failed {
                l.voice_status = VoiceStatus::Skipped;
            }
        });
    }

    /// Takes control of the volume of what LINGUA listens to, if the user wants that.
    async fn take_volume(&mut self) {
        if let Some(original) = self.original.take() {
            // Restoring the volume takes a moment.
            let _ = tokio::task::spawn_blocking(move || drop(original)).await;
        }
        let settings = self.session.settings();
        if settings.audio.original_audio == OriginalAudio::Keep {
            return;
        }
        let source = self.session.board.status().capture.map(|c| c.source);
        let target = match source {
            Some(CaptureSource::System) => VolumeTarget::AllApplications,
            Some(CaptureSource::Application { process_id, .. }) => VolumeTarget::Application(process_id),
            Some(CaptureSource::Device { device_id }) => VolumeTarget::Device(device_id),
            // The voice in a room has no volume control.
            Some(CaptureSource::Microphone { .. }) | None => return,
        };
        if let Some(control) = self.session.capture_control() {
            self.original = Some(self.session.ports.sound.original(target, control));
            self.set_volume();
        }
    }

    fn set_volume(&self) {
        let audio = &self.session.settings().audio;
        let level = match audio.original_audio {
            OriginalAudio::Mute => MUTED_LEVEL,
            OriginalAudio::Duck if self.lowered => audio.duck_level,
            _ => 1.0,
        };
        if let Some(original) = &self.original {
            original.set_level(level);
        }
    }
}
