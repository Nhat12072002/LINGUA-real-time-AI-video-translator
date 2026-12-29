//! Translates finished lines.

use super::{Book, Breaker, Session, Slot, recognize, unix_ms};
use crate::board::Work;
use crate::context::matching_glossary;
use crate::ports::Service;
use lingua_providers::{TranslationRequest, Translator};
use lingua_types::{
    AppError, AppEvent, AppResult, ErrorCode, Settings, TranscriptSegment, TranscriptionStatus, TranslationStatus,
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

/// Queues a line. Its text and the settings are read when its turn comes. `is_live` is false when the
/// user asks for another translation. Its delay says nothing about the speed of LINGUA.
pub(super) fn spawn(session: &Arc<Session>, sequence: i64, is_live: bool) {
    let session = session.clone();
    session.tasks.clone().spawn(async move {
        let outcome = tokio::select! {
            _ = session.cancel.cancelled() => return,
            outcome = translate(&session, sequence, is_live, &session.cancel) => outcome,
        };
        if let Err(error) = outcome {
            failed(&session, sequence, &error);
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
            outcome = translate(&session, sequence, true, &cancel) => outcome,
        };
        if outcome.is_ok() || cancel.is_cancelled() {
            return;
        }
        let line = session.change(sequence, |l| {
            if l.translation_status == TranslationStatus::Translating {
                l.translation_status = recognize::waiting(l);
            }
        });
        // The finished line tries again, and then the user hears about it.
        if line.is_some_and(|l| l.transcription_status != TranscriptionStatus::Partial && waits(&l)) {
            spawn(&session, sequence, true);
        }
    });
    guard
}

/// Uses the translation of a finished line.
pub(super) fn complete(session: &Session, line: &TranscriptSegment) {
    let is_wanted = session.settings().translation.target_language == line.target_language;
    let mut book = session.book();
    // What the line says now, because the user may have corrected it a moment ago.
    let Some(translated) = book.line(line.sequence).and_then(|l| l.translated_text.clone()) else { return };
    if is_wanted {
        book.conversation.set_translation(line.sequence, &translated);
    }
    drop(book);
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

/// Works on a line for as long as it waits. That takes more than one attempt when the user corrects
/// the words meanwhile.
async fn translate(session: &Arc<Session>, sequence: i64, is_live: bool, cancel: &CancellationToken) -> AppResult<()> {
    let Some((stage, _permit)) = turn(session).await? else {
        skip(session, sequence);
        return Ok(());
    };
    if is_left_behind(session, sequence) {
        session.stats().dropped_lines += 1;
        return Err(AppError::new(ErrorCode::Timeout, "The translation could not keep up, so this line was skipped.")
            .with_hint("Choose a faster translation provider."));
    }
    while let Some((request, line_end_ms)) = take(session, sequence, cancel) {
        let started = Instant::now();
        let result = attempt(session, &stage, sequence, &request, line_end_ms, cancel).await;
        accept(session, sequence, &request, result, started.elapsed(), is_live)?;
    }
    Ok(())
}

/// Takes a line that waits. The look and the mark happen under one lock, because the line can be
/// finished at any moment, and then somebody else works on it.
fn take(session: &Session, sequence: i64, cancel: &CancellationToken) -> Option<(TranslationRequest, i64)> {
    let mut book = session.book();
    if !waits(book.line(sequence)?) || cancel.is_cancelled() {
        return None;
    }
    let line = session.change_in(&mut book, sequence, |l| l.translation_status = TranslationStatus::Translating)?;
    Some((request(&book, &line, &session.settings()), line.end_ms))
}

/// Asks the translator. The windows see the translation grow meanwhile.
async fn attempt(
    session: &Arc<Session>,
    stage: &Translation,
    sequence: i64,
    request: &TranslationRequest,
    line_end_ms: i64,
    cancel: &CancellationToken,
) -> AppResult<String> {
    let growing = Arc::new(Growing {
        session: session.clone(),
        sequence,
        original: request.text.clone(),
        shown: Mutex::new((Instant::now(), String::new())),
    });
    let _busy = session.board.busy(Work::Translating);
    let translated = session
        .patiently(&stage.breaker, stage.service.info.is_local, line_end_ms, || {
            let (worker, request) = (stage.service.worker.clone(), request.clone());
            let (cancel, growing) = (cancel.clone(), growing.clone());
            async move { worker.translate_live(&request, &cancel, Arc::new(move |text| growing.show(text))).await }
        })
        .await?;
    let translated = translated.trim();
    if translated.is_empty() {
        return Err(AppError::new(ErrorCode::InvalidResponse, "The provider returned an empty translation."));
    }
    Ok(translated.to_owned())
}

/// Finishes a line with the result of an attempt. The result does not count any more, not even an error,
/// when the line has other words by now or when the user has finished it.
fn accept(
    session: &Session,
    sequence: i64,
    request: &TranslationRequest,
    result: AppResult<String>,
    took: Duration,
    is_live: bool,
) -> AppResult<()> {
    let mut book = session.book();
    if !book.line(sequence).is_some_and(|l| is_current(l, &request.text)) {
        return Ok(());
    }
    let translated = result?;
    let translation_ms = took.as_millis() as u32;
    let line = session.change_in(&mut book, sequence, |l| {
        l.translated_text = Some(translated);
        l.target_language = request.target_language.clone();
        l.translation_status = TranslationStatus::Done;
        l.error = None;
        l.latency.translation_ms = Some(translation_ms);
        if is_live {
            let delay_ms = (session.clock.now_ms() - l.end_ms).max(0) as u32;
            // A draft of the same words was there earlier.
            l.latency.subtitle_delay_ms.get_or_insert(delay_ms);
        }
    });
    book.drafts.remove(&sequence);
    drop(book);
    session.stats().translation.record(translation_ms);
    // A line that is still being spoken is completed when it ends.
    if let Some(line) = line.filter(|l| l.transcription_status != TranscriptionStatus::Partial) {
        if let Some(delay_ms) = line.latency.subtitle_delay_ms.filter(|_| is_live) {
            session.stats().subtitle_delay.record(delay_ms);
        }
        complete(session, &line);
    }
    Ok(())
}

/// Whether somebody still works on these words of the line.
fn is_current(line: &TranscriptSegment, words: &str) -> bool {
    line.translation_status == TranslationStatus::Translating && line.original_text == words
}

/// A translation that is still being written. The windows see it grow, but it is not stored.
struct Growing {
    session: Arc<Session>,
    sequence: i64,
    original: String,
    /// The last state that was shown, and when that was.
    shown: Mutex<(Instant, String)>,
}

impl Growing {
    fn show(&self, text: &str) {
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        if shown.0.elapsed() < DRAFT_PACE {
            return;
        }
        shown.0 = Instant::now();
        let mut book = self.session.book();
        let Some(line) = book.line(self.sequence).filter(|l| is_current(l, &self.original)) else { return };
        // Better than half a translation are a draft of the whole line and the finished translation that the
        // line had before. A longer draft of fewer words stays until this text has caught up with it. What this
        // text was a moment ago does not count, because its beginning may have been a remark of the model.
        let is_whole = book.drafts.get(&self.sequence).is_none_or(|words| *words == line.original_text);
        let is_better = |visible: &String| *visible != shown.1 && (is_whole || text.len() <= visible.len());
        if line.translated_text.as_ref().is_some_and(is_better) {
            return;
        }
        book.drafts.insert(self.sequence, String::new());
        let Some(line) = book.lines.get_mut(&self.sequence) else { return };
        line.translated_text = Some(text.to_owned());
        shown.1 = text.to_owned();
        line.revision += 1;
        line.updated_at = unix_ms();
        self.session.ports.events.event(AppEvent::Segment { segment: line.clone() });
    }
}

/// Nobody works on the line.
fn waits(line: &TranscriptSegment) -> bool {
    matches!(line.translation_status, TranslationStatus::Pending | TranslationStatus::Draft)
}

/// What a translator should know about a line.
pub(super) fn request(book: &Book, line: &TranscriptSegment, settings: &Settings) -> TranslationRequest {
    let target = settings.translation.target_language.clone();
    let source = line.source_language.as_deref();
    let glossary = if settings.translation.use_glossary {
        matching_glossary(&book.glossary, &line.original_text, source, &target)
    } else {
        vec![]
    };
    let count = settings.recognition.latency_mode.context_lines(settings.translation.context_lines);
    TranslationRequest {
        text: line.original_text.clone(),
        source_language: line.source_language.clone(),
        style: settings.translation.style,
        speaker: book.speaker_name(line.speaker_id.as_deref()),
        context: book.conversation.before(line.sequence, line.start_ms, count),
        glossary,
        target_language: target,
    }
}

/// Whether a line waits while too many others wait behind it.
fn is_left_behind(session: &Session, sequence: i64) -> bool {
    let book = session.book();
    let is_final = |l: &TranscriptSegment| l.transcription_status != TranscriptionStatus::Partial;
    let behind = book.lines.range(sequence + 1..).filter(|(_, l)| is_final(l) && waits(l)).count();
    behind > MAX_WAITING && book.line(sequence).is_some_and(waits)
}

/// Translation was switched off while the line waited.
fn skip(session: &Session, sequence: i64) {
    let mut book = session.book();
    if !book.line(sequence).is_some_and(|l| l.translation_status.is_open()) {
        return;
    }
    let was_draft = book.drafts.remove(&sequence).is_some();
    session.change_in(&mut book, sequence, |l| {
        l.translation_status = TranslationStatus::Skipped;
        if was_draft {
            l.translated_text = None;
        }
    });
    drop(book);
    if let Some(voice) = session.voice().on() {
        voice.forget(sequence);
    }
}

/// Finishes a line that nobody will translate any more. The original stays visible, and so does the draft
/// when there is one for all words of the line. `None` when somebody has finished the line already.
pub(super) fn give_up(session: &Session, sequence: i64, reason: &str) -> Option<TranscriptSegment> {
    let mut book = session.book();
    let line = book.line(sequence).filter(|l| l.translation_status.is_open())?;
    let has_draft = book.has_draft(line);
    let is_unfinished = book.drafts.remove(&sequence).is_some();
    session.change_in(&mut book, sequence, |l| {
        if has_draft {
            l.translation_status = TranslationStatus::Done;
            return;
        }
        l.translation_status = TranslationStatus::Failed;
        l.error = Some(reason.to_owned());
        if is_unfinished {
            l.translated_text = None;
        }
    })
}

fn failed(session: &Session, sequence: i64, error: &AppError) {
    if error.is_cancelled() {
        return;
    }
    let Some(line) = give_up(session, sequence, &error.message) else { return };
    if line.translation_status == TranslationStatus::Done {
        session.stats().subtitle_delay.record(line.latency.subtitle_delay_ms.unwrap_or_default());
        complete(session, &line);
    } else if let Some(voice) = session.voice().on() {
        voice.forget(sequence);
    }
    session.board.problem("A line could not be translated", error);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::testing::{Fakes, problem};
    use lingua_types::SegmentPatch;
    use lingua_types::TranslationStatus::*;

    /// A session in which nobody speaks.
    async fn quiet() -> (Fakes, Arc<Session>) {
        let (fakes, ports) = Fakes::new(&[]);
        let board = Arc::new(Board::new(ports.events.clone()));
        let opened = Session::open(ports, board, Arc::default(), Default::default(), Arc::default()).await;
        (fakes, opened.unwrap())
    }

    /// Adds a finished line in this state, with this translation.
    fn add(session: &Session, sequence: i64, status: TranslationStatus, visible: Option<&str>) -> TranscriptSegment {
        session.add(&mut session.book(), sequence, |l| {
            l.original_text = "Hello Jon.".into();
            l.translated_text = visible.map(Into::into);
            l.transcription_status = TranscriptionStatus::Final;
            l.translation_status = status;
        })
    }

    #[tokio::test]
    async fn a_correction_counts_in_every_state_of_a_line() {
        let (fakes, session) = quiet().await;
        // The state of a line, its visible translation, and the state after a correction of the original.
        let states = [
            (Pending, None, Pending),
            (Draft, Some("Chào"), Draft),
            (Translating, None, Pending),
            (Translating, Some("Chào"), Draft),
            (Done, Some("Chào Jon."), Done),
            (Edited, Some("Chào Jon."), Edited),
            (Failed, None, Failed),
            (Skipped, None, Skipped),
        ];
        for (sequence, (status, visible, expected)) in (0..).zip(states) {
            let line = add(&session, sequence, status, visible);
            let old_words = request(&session.book(), &line, &session.settings());
            let accept = |result| accept(&session, sequence, &old_words, result, Duration::ZERO, true);

            let original = SegmentPatch { original_text: Some("Hello John.".into()), ..Default::default() };
            let corrected = session.edit(&line.id, &original).unwrap();
            assert_eq!((corrected.translation_status, corrected.translated_text.as_deref()), (expected, visible));
            assert!(accept(Ok("Chào Jon!".into())).is_ok() && accept(Err(problem(ErrorCode::Offline))).is_ok());
            assert_eq!(session.book().line(sequence), Some(&corrected), "a result for the old words counted");

            let translation = SegmentPatch { translated_text: Some("Chào John.".into()), ..Default::default() };
            let typed = session.edit(&line.id, &translation).unwrap();
            assert_eq!((typed.translation_status, typed.translated_text.as_deref()), (Edited, Some("Chào John.")));
            assert!(accept(Ok("Chào Jon!".into())).is_ok());
            assert!(take(&session, sequence, &session.cancel).is_none());
            failed(&session, sequence, &problem(ErrorCode::Offline));
            skip(&session, sequence);
            session.settle();
            assert_eq!(session.book().line(sequence), Some(&typed), "a machine changed what the user has typed");
        }
        assert_eq!(fakes.recorder.notices().len(), 0);
    }

    #[tokio::test]
    async fn a_line_that_is_given_up_keeps_only_a_whole_translation() {
        let (_fakes, session) = quiet().await;
        // The visible translation, the words that it belongs to, and what is left.
        let cases = [
            (None, None, (Failed, None)),
            (Some("Chào"), Some(""), (Failed, None)),
            (Some("Chào"), Some("Hello"), (Failed, None)),
            (Some("Chào Jon."), Some("Hello Jon."), (Done, Some("Chào Jon."))),
            (Some("Bản dịch cũ."), None, (Failed, Some("Bản dịch cũ."))),
        ];
        for (sequence, (visible, words, expected)) in (0..).zip(cases) {
            add(&session, sequence, Translating, visible);
            session.book().drafts.extend(words.map(|words| (sequence, words.to_owned())));
            let line = give_up(&session, sequence, "Too late.").unwrap();
            assert_eq!((line.translation_status, line.translated_text.as_deref()), expected);
            assert_eq!(line.error.is_some(), line.translation_status == Failed);
            assert!(give_up(&session, sequence, "Too late.").is_none(), "it is finished");
        }
        assert!(session.book().drafts.is_empty());
    }

    #[tokio::test]
    async fn a_growing_translation_hides_nothing_that_is_better() {
        let (_fakes, session) = quiet().await;
        // The visible translation, the words that it belongs to, what the growing one was a moment ago, and
        // whether it replaces the visible one.
        let remark = "Here is the translation";
        let cases = [
            (None, None, "", true),
            (Some("Chào"), Some(""), "", true),
            (Some("Chào"), Some("Hello"), "", true),
            (Some("Chào anh bạn"), Some("Hello"), "", false),
            (Some(remark), Some(""), remark, true),
            (Some("Chào"), Some("Hello Jon."), "", false),
            (Some("Chào"), None, "", false),
        ];
        for (sequence, (visible, words, before, is_replaced)) in (0..).zip(cases) {
            add(&session, sequence, Translating, visible);
            session.book().drafts.extend(words.map(|words| (sequence, words.to_owned())));
            let shown = Mutex::new((Instant::now() - DRAFT_PACE, before.to_owned()));
            Growing { session: session.clone(), sequence, original: "Hello Jon.".into(), shown }.show("Chào Jo");
            let expected = if is_replaced { Some("Chào Jo") } else { visible };
            assert_eq!(session.book().line(sequence).unwrap().translated_text.as_deref(), expected);
        }
    }
}
