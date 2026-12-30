//! Translates a line while it is still being spoken.
//!
//! A quick translator reads the words so far again and again. Its text is a draft: the next words
//! change it, and the translator that the user has chosen replaces it when the line is complete.
//! When that one would use the same models, the draft of the complete line is its translation.

use super::{Book, Session, recognize, translate};
use crate::ports::Service;
use crate::text;
use lingua_providers::{TranslationRequest, Translator};
use lingua_types::{Settings, TranscriptSegment, TranscriptionStatus, TranslationStatus};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Older lines are over before a draft could help.
const NEWEST_LINES: usize = 6;

type Languages = (Option<String>, String);

pub(crate) struct Sketch {
    service: Service<dyn Translator>,
    /// Languages that it could not translate. They are not tried again with every word.
    refused: Mutex<HashSet<Languages>>,
}

impl Sketch {
    /// Loads the translator. A session also works without it.
    pub async fn open(service: Option<Service<dyn Translator>>) -> Option<Arc<Self>> {
        let service = service?;
        match service.worker.prepare().await {
            Ok(()) => Some(Arc::new(Self { service, refused: Mutex::default() })),
            Err(error) => {
                tracing::warn!(%error, "there is no quick translation");
                None
            }
        }
    }

    fn has_refused(&self, line: &TranscriptSegment, settings: &Settings) -> bool {
        let languages = (line.source_language.clone(), settings.translation.target_language.clone());
        self.refused.lock().unwrap_or_else(|e| e.into_inner()).contains(&languages)
    }
}

/// Whether the draft of a complete line is what the chosen translator would write.
pub(super) fn is_final(session: &Session, request: &TranslationRequest) -> bool {
    session.sketch().is_some() && session.translation().on().is_some_and(|t| t.service.worker.accepts_drafts(request))
}

/// The quick translator for these settings, if somebody wants to see what it writes.
pub(super) fn wanted(session: &Session, settings: &Settings) -> Option<Service<dyn Translator>> {
    let is_wanted = super::wants_translation(settings) && settings.recognition.live_preview;
    is_wanted.then(|| session.ports.services.quick_translator(settings)).flatten()
}

pub(super) async fn run(session: Arc<Session>) {
    loop {
        tokio::select! {
            _ = session.hush.cancelled() => return,
            _ = session.new_words.notified() => {}
        }
        while let Some((sketch, sequence, request)) = next(&session) {
            let started = Instant::now();
            let result = tokio::select! {
                _ = session.hush.cancelled() => return,
                result = sketch.service.worker.translate(&request, &session.cancel) => result,
            };
            match result {
                Ok(text) => write(&session, sequence, &request, &text, started),
                Err(error) => {
                    tracing::info!(%error, source = ?request.source_language, "no quick translation");
                    let languages = (request.source_language, request.target_language);
                    sketch.refused.lock().unwrap_or_else(|e| e.into_inner()).insert(languages);
                }
            }
        }
    }
}

/// The oldest of the newest lines that has words nobody has translated yet.
fn next(session: &Session) -> Option<(Arc<Sketch>, i64, TranslationRequest)> {
    let sketch = session.sketch()?;
    let settings = session.settings();
    let book = session.book();
    let can_help = |l: &&TranscriptSegment| {
        book.wants_draft(l)
            && l.source_language.is_some()
            && recognize::needs_translation(l.source_language.as_deref(), &settings)
            && !sketch.has_refused(l, &settings)
    };
    let line = book.lines.values().rev().take(NEWEST_LINES).rfind(can_help)?;
    let request = translate::request(&book, line, &settings);
    Some((sketch, line.sequence, request))
}

fn write(session: &Session, sequence: i64, request: &TranslationRequest, translated: &str, started: Instant) {
    let translated = text::draft_of(&request.text, translated);
    let mut book = session.book();
    let Some(line) = book.line(sequence).filter(|l| book.wants_draft(l)) else { return };
    // When the speaker has gone on, the first words are still better than nothing.
    if !line.original_text.starts_with(&request.text) {
        return;
    }
    let is_open = line.transcription_status == TranscriptionStatus::Partial;
    let is_complete = line.original_text == request.text;
    let is_free = line.translation_status != TranslationStatus::Translating;
    let is_done = is_complete && is_free && !translated.is_empty() && is_final(session, request);
    let delay_ms = (session.clock.now_ms() - line.end_ms).max(0) as u32;
    let translation_ms = started.elapsed().as_millis() as u32;

    book.drafts.insert(sequence, request.text.clone());
    let line = session.change_in(&mut book, sequence, |l| {
        l.translated_text = (!translated.is_empty()).then(|| translated.to_owned());
        l.target_language = request.target_language.clone();
        if is_done {
            l.translation_status = TranslationStatus::Done;
            l.latency.translation_ms = Some(translation_ms);
        } else if is_free {
            l.translation_status = TranslationStatus::Draft;
        }
        if is_complete && !is_open && !translated.is_empty() {
            l.latency.subtitle_delay_ms = Some(delay_ms);
        }
    });
    if is_done {
        book.drafts.remove(&sequence);
    }
    drop(book);
    // A line that is still being spoken is completed when it ends.
    if let Some(line) = line.filter(|_| is_done && !is_open) {
        session.stats().translation.record(translation_ms);
        session.stats().subtitle_delay.record(delay_ms);
        translate::complete(session, &line);
    }
}

impl Book {
    /// Whether the visible translation belongs to all words of the line.
    pub(super) fn has_draft(&self, line: &TranscriptSegment) -> bool {
        line.translated_text.is_some() && self.drafts.get(&line.sequence) == Some(&line.original_text)
    }

    /// Whether the line is waiting for a translation, and the visible one is older than its words.
    fn wants_draft(&self, line: &TranscriptSegment) -> bool {
        line.translation_status.is_open()
            && !line.original_text.is_empty()
            && match self.drafts.get(&line.sequence) {
                Some(words) => *words != line.original_text,
                // What is visible comes from somebody who knows better.
                None => line.translated_text.is_none(),
            }
    }
}
