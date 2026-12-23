//! Translates finished lines.

use super::{Breaker, Session, Slot, unix_ms};
use crate::board::Work;
use crate::context::matching_glossary;
use crate::ports::Service;
use lingua_providers::{TranslationRequest, Translator};
use lingua_types::{
    AppError, AppEvent, AppResult, ErrorCode, TranscriptSegment, TranscriptionStatus, TranslationStatus,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Requests that run at the same time. A local model works on one line at a
/// time, and then knows the translation of the line before.
const CLOUD_REQUESTS: usize = 3;
/// When more lines than this wait behind a line, the line is given up.
const MAX_WAITING: usize = 6;
/// Time between two states of a translation that is being written.
const DRAFT_PACE: Duration = Duration::from_millis(100);

pub(crate) struct Translation {
    pub service: Service<dyn Translator>,
    slots: Arc<Semaphore>,
    breaker: Breaker,
}

impl Translation {
    /// Loads what the translator needs.
    pub async fn open(service: Service<dyn Translator>) -> AppResult<Arc<Self>> {
        service.worker.prepare().await?;
        let slots = Arc::new(Semaphore::new(if service.info.is_local { 1 } else { CLOUD_REQUESTS }));
        Ok(Arc::new(Self { service, slots, breaker: Breaker::default() }))
    }
}

/// Queues a line. Its text and the settings are read when its turn comes.
pub(super) fn spawn(session: &Arc<Session>, sequence: i64) {
    let session = session.clone();
    session.tasks.clone().spawn(async move {
        let outcome = tokio::select! {
            _ = session.cancel.cancelled() => return,
            outcome = translate(&session, sequence) => outcome,
        };
        if let Err(error) = outcome {
            failed(&session, sequence, &error);
        }
    });
}

/// Waits for a free place at the translator that is in use by then. `None` when
/// translation was switched off.
async fn turn(session: &Session) -> AppResult<Option<(Arc<Translation>, OwnedSemaphorePermit)>> {
    loop {
        let stage = match session.translation() {
            Slot::On(stage) => stage,
            Slot::Broken(error) => return Err(error),
            Slot::Off => return Ok(None),
        };
        // The semaphore is fair, so lines get their turn in the order of the dialogue.
        let permit = stage.slots.clone().acquire_owned().await.map_err(|_| AppError::cancelled())?;
        // The user may have chosen another provider while the line waited.
        if session.translation().on().is_some_and(|now| Arc::ptr_eq(now, &stage)) {
            return Ok(Some((stage, permit)));
        }
    }
}

async fn translate(session: &Arc<Session>, sequence: i64) -> AppResult<()> {
    let Some((stage, _permit)) = turn(session).await? else {
        skip(session, sequence);
        return Ok(());
    };
    if waiting_behind(session, sequence) > MAX_WAITING {
        session.stats().dropped_lines += 1;
        return Err(AppError::new(ErrorCode::Timeout, "The translation could not keep up, so this line was skipped.")
            .with_hint("Choose a faster translation provider."));
    }

    let Some(request) = request(session, sequence) else { return Ok(()) };
    let before = session.change(sequence, |l| l.translation_status = TranslationStatus::Translating);
    let draft = Arc::new(Draft {
        session: session.clone(),
        sequence,
        original: request.text.clone(),
        before: before.and_then(|l| l.translated_text),
        shown: Mutex::new(Some(Instant::now())),
    });
    let _end_of_draft = EndOfDraft(draft.clone());
    let started = Instant::now();
    let line_end_ms = session.book().line(sequence).map_or(0, |l| l.end_ms);
    let translated = {
        let _busy = session.board.busy(Work::Translating);
        session
            .patiently(&stage.breaker, stage.service.info.is_local, line_end_ms, || {
                let (worker, request) = (stage.service.worker.clone(), request.clone());
                let (cancel, draft) = (session.cancel.clone(), draft.clone());
                async move { worker.translate_live(&request, &cancel, Arc::new(move |text| draft.show(text))).await }
            })
            .await?
    };
    if translated.trim().is_empty() {
        return Err(AppError::new(ErrorCode::InvalidResponse, "The provider returned an empty translation."));
    }
    let translation_ms = started.elapsed().as_millis() as u32;
    let delay_ms = (session.clock.now_ms() - line_end_ms).max(0) as u32;
    {
        let mut stats = session.stats();
        stats.translation.record(translation_ms);
        stats.subtitle_delay.record(delay_ms);
    }
    let mut current = false;
    session.change(sequence, |l| {
        // The user was faster: the line was corrected or translated by hand.
        current = l.original_text == request.text && l.translation_status == TranslationStatus::Translating;
        if current {
            l.translated_text = Some(translated.trim().to_owned());
            l.target_language = request.target_language.clone();
            l.translation_status = TranslationStatus::Done;
            l.error = None;
            l.latency.translation_ms = Some(translation_ms);
            l.latency.subtitle_delay_ms = Some(delay_ms);
        }
    });
    if current {
        if session.settings().translation.target_language == request.target_language {
            session.book().conversation.set_translation(sequence, translated.trim());
        }
        if let Some(voice) = session.voice().on() {
            voice.speak(sequence);
        }
    }
    Ok(())
}

/// A translation that is still being written. The windows see it grow, but it is not stored.
struct Draft {
    session: Arc<Session>,
    sequence: i64,
    original: String,
    /// The translation the line had before, when it is translated again.
    before: Option<String>,
    /// Time of the last state that was shown. `None` after the end.
    shown: Mutex<Option<Instant>>,
}

impl Draft {
    fn show(&self, text: &str) {
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        if shown.is_none_or(|at| at.elapsed() < DRAFT_PACE) {
            return;
        }
        *shown = Some(Instant::now());
        self.write(Some(text.to_owned()));
    }

    /// Does nothing when somebody else has finished the line.
    fn write(&self, text: Option<String>) {
        let mut book = self.session.book();
        let Some(line) = book.lines.get_mut(&self.sequence) else { return };
        if line.translation_status != TranslationStatus::Translating
            || line.original_text != self.original
            || line.translated_text == text
        {
            return;
        }
        line.translated_text = text;
        line.revision += 1;
        line.updated_at = unix_ms();
        self.session.ports.events.event(AppEvent::Segment { segment: line.clone() });
    }
}

/// Takes half a translation back when the work ends without a result.
struct EndOfDraft(Arc<Draft>);

impl Drop for EndOfDraft {
    fn drop(&mut self) {
        // The model may still write for a moment.
        *self.0.shown.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.0.write(self.0.before.clone());
    }
}

fn request(session: &Session, sequence: i64) -> Option<TranslationRequest> {
    let settings = session.settings();
    let book = session.book();
    let line = book.line(sequence)?;
    if line.translation_status != TranslationStatus::Pending {
        return None;
    }
    let target = settings.translation.target_language.clone();
    let source = line.source_language.as_deref();
    let glossary = if settings.translation.use_glossary {
        matching_glossary(&book.glossary, &line.original_text, source, &target)
    } else {
        vec![]
    };
    let count = settings.translation.context_lines as usize;
    Some(TranslationRequest {
        text: line.original_text.clone(),
        source_language: line.source_language.clone(),
        style: settings.translation.style,
        speaker: book.speaker_name(line.speaker_id.as_deref()),
        context: book.conversation.before(sequence, line.start_ms, count),
        glossary,
        target_language: target,
    })
}

fn waiting_behind(session: &Session, sequence: i64) -> usize {
    let book = session.book();
    let waits = |l: &TranscriptSegment| {
        l.translation_status == TranslationStatus::Pending && l.transcription_status != TranscriptionStatus::Partial
    };
    book.lines.range(sequence + 1..).filter(|(_, l)| waits(l)).count()
}

fn skip(session: &Session, sequence: i64) {
    session.change(sequence, |l| l.translation_status = TranslationStatus::Skipped);
    if let Some(voice) = session.voice().on() {
        voice.forget(sequence);
    }
}

/// The original stays visible, the translation does not come.
fn failed(session: &Session, sequence: i64, error: &AppError) {
    if error.is_cancelled() {
        return;
    }
    session.change(sequence, |l| {
        l.translation_status = TranslationStatus::Failed;
        l.error = Some(error.message.clone());
    });
    if let Some(voice) = session.voice().on() {
        voice.forget(sequence);
    }
    session.board.problem("A line could not be translated", error);
}
