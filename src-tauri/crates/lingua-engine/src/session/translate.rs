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
use tokio_util::sync::{CancellationToken, DropGuard};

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

/// Queues a line. Its text and the settings are read when its turn comes. `before` is the
/// translation that comes back when the work fails.
pub(super) fn spawn(session: &Arc<Session>, sequence: i64, before: Option<String>) {
    let session = session.clone();
    session.tasks.clone().spawn(async move {
        let outcome = tokio::select! {
            _ = session.cancel.cancelled() => return,
            outcome = translate(&session, sequence, before.clone(), &session.cancel) => outcome,
        };
        if let Err(error) = outcome {
            failed(&session, sequence, before, &error);
        }
    });
}

/// Translates a line that may still get more words, so that nobody has to wait when it does not.
/// The work ends when the guard is dropped.
pub(super) fn guess(session: &Arc<Session>, sequence: i64) -> DropGuard {
    let session = session.clone();
    let cancel = session.cancel.child_token();
    let guard = cancel.clone().drop_guard();
    session.tasks.clone().spawn(async move {
        let outcome = tokio::select! {
            _ = cancel.cancelled() => return,
            outcome = translate(&session, sequence, None, &cancel) => outcome,
        };
        if outcome.is_ok() || cancel.is_cancelled() {
            return;
        }
        let line = session.change(sequence, |l| {
            if l.translation_status == TranslationStatus::Translating {
                l.translation_status = TranslationStatus::Pending;
            }
        });
        // The finished line tries again, and then the user hears about it.
        let waits = |l: &TranscriptSegment| {
            l.transcription_status == TranscriptionStatus::Final && l.translation_status == TranslationStatus::Pending
        };
        if line.is_some_and(|l| waits(&l)) {
            spawn(&session, sequence, None);
        }
    });
    guard
}

/// Uses the translation of a finished line.
pub(super) fn complete(session: &Session, line: &TranscriptSegment) {
    let Some(translated) = line.translated_text.as_deref() else { return };
    if session.settings().translation.target_language == line.target_language {
        session.book().conversation.set_translation(line.sequence, translated);
    }
    if let Some(voice) = session.voice().on() {
        voice.speak(line.sequence);
    }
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

async fn translate(
    session: &Arc<Session>,
    sequence: i64,
    before: Option<String>,
    cancel: &CancellationToken,
) -> AppResult<()> {
    let Some((stage, _permit)) = turn(session).await? else {
        skip(session, sequence);
        return Ok(());
    };
    if waiting_behind(session, sequence) > MAX_WAITING {
        session.stats().dropped_lines += 1;
        return Err(AppError::new(ErrorCode::Timeout, "The translation could not keep up, so this line was skipped.")
            .with_hint("Choose a faster translation provider."));
    }

    let Some(request) = take(session, sequence, cancel) else { return Ok(()) };
    let is_new = before.is_none();
    let draft = Arc::new(Draft {
        session: session.clone(),
        sequence,
        original: request.text.clone(),
        before,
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
                let (cancel, draft) = (cancel.clone(), draft.clone());
                async move { worker.translate_live(&request, &cancel, Arc::new(move |text| draft.show(text))).await }
            })
            .await?
    };
    if translated.trim().is_empty() {
        return Err(AppError::new(ErrorCode::InvalidResponse, "The provider returned an empty translation."));
    }
    let translation_ms = started.elapsed().as_millis() as u32;
    let delay_ms = (session.clock.now_ms() - line_end_ms).max(0) as u32;
    session.stats().translation.record(translation_ms);
    let mut current = false;
    let line = session.change(sequence, |l| {
        // The line got more words, or the user was faster and has corrected it.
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
    // A line that is still being spoken is completed when it ends.
    if let Some(line) = line.filter(|l| current && l.transcription_status == TranscriptionStatus::Final) {
        if is_new {
            session.stats().subtitle_delay.record(delay_ms);
        }
        complete(session, &line);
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

    /// Does nothing when somebody else has finished the line. A longer text that is visible
    /// already stays until this one has caught up with it.
    fn write(&self, text: Option<String>) {
        let mut book = self.session.book();
        let Some(line) = book.lines.get_mut(&self.sequence) else { return };
        let is_behind = match (&line.translated_text, &text) {
            (Some(visible), Some(text)) => text.len() <= visible.len(),
            (visible, text) => visible == text,
        };
        if is_behind || line.translation_status != TranslationStatus::Translating || line.original_text != self.original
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

/// Takes a line that waits. The look and the mark happen under one lock, because the line can be
/// finished at any moment, and then somebody else works on it.
fn take(session: &Session, sequence: i64, cancel: &CancellationToken) -> Option<TranslationRequest> {
    let settings = session.settings();
    let mut book = session.book();
    let waits = book.line(sequence)?.translation_status == TranslationStatus::Pending;
    if !waits || cancel.is_cancelled() {
        return None;
    }
    let line = session.change_in(&mut book, sequence, |l| l.translation_status = TranslationStatus::Translating)?;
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
fn failed(session: &Session, sequence: i64, before: Option<String>, error: &AppError) {
    if error.is_cancelled() {
        return;
    }
    session.change(sequence, |l| {
        l.translation_status = TranslationStatus::Failed;
        l.translated_text = before;
        l.error = Some(error.message.clone());
    });
    if let Some(voice) = session.voice().on() {
        voice.forget(sequence);
    }
    session.board.problem("A line could not be translated", error);
}
