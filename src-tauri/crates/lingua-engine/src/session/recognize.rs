//! Turns heard audio into lines of text, one after the other.

use super::{Session, needs_user, new_id, sketch, translate, wants_translation};
use crate::board::Work;
use crate::language;
use crate::queue::{Heard, HeardKind};
use crate::text::{self, Piece};
use lingua_audio::dsp::pitch;
use lingua_providers::{Recognition, RecognitionRequest};
use lingua_types::{
    AppError, ErrorCode, LatencyMode, SegmentLatency, Settings, TranscriptSegment, TranscriptionStatus,
    TranslationStatus, VoiceStatus, Word, same_language,
};
use std::sync::Arc;
use std::time::Instant;
use tokio_util::sync::DropGuard;

/// Previews pause while recognition takes longer than this share of real time.
/// They would delay the finished lines and slow the video down.
const MAX_PREVIEW_PACE: f32 = 0.25;
/// The same for lines that may be complete. Most of them are, so this work is seldom in vain.
const MAX_SETTLED_PACE: f32 = 0.5;
/// Previous text that is sent along as a hint, in characters.
const HINT_CHARS: usize = 200;

pub(super) async fn run(session: Arc<Session>) {
    let mut desk = Desk { session, partial: None, carried: None, early: vec![], pace: 0.0 };
    while let Some(heard) = desk.next().await {
        match heard.kind {
            HeardKind::Preview { settled } => desk.preview(heard, settled).await,
            HeardKind::Final { cut } => desk.line(heard, cut).await,
            HeardKind::Discarded => {
                desk.drop_partial();
                desk.publish_carried();
            }
        }
    }
    desk.drop_partial();
    desk.publish_carried();
}

/// The beginning of a sentence whose rest is in the next piece of audio.
struct Carried {
    /// Index of the audio that continues the sentence.
    next: u64,
    text: String,
    start_ms: i64,
    end_ms: i64,
    origin: Origin,
}

/// What all lines from one piece of audio have in common.
#[derive(Clone)]
struct Origin {
    language: Option<String>,
    speaker_id: Option<String>,
    recognition_ms: u32,
}

/// The line that shows what is being said.
struct Partial {
    /// Index of the audio.
    index: u64,
    /// Position in the dialogue.
    sequence: i64,
    /// Work on the translation of the text so far.
    guess: Option<DropGuard>,
}

/// What was recognised when a pause began. It is valid if nobody said another word.
struct Early {
    heard: Heard,
    recognition: Recognition,
    print: Option<Vec<f32>>,
    recognition_ms: u32,
}

struct Desk {
    session: Arc<Session>,
    partial: Option<Partial>,
    carried: Option<Carried>,
    /// One for each pause in the open line.
    early: Vec<Early>,
    /// Seconds of work per second of audio, averaged.
    pace: f32,
}

impl Desk {
    async fn next(&self) -> Option<Heard> {
        tokio::select! {
            _ = self.session.cancel.cancelled() => None,
            heard = self.session.heard.next() => heard,
        }
    }

    fn request(&self, heard: &Heard, settings: &Settings, words: bool, preview: bool) -> RecognitionRequest {
        let duration_ms = heard.end_ms - heard.start_ms;
        let book = self.session.book();
        RecognitionRequest {
            samples: heard.samples.clone(),
            language: settings.recognition.source_language.clone().or_else(|| book.language.hint(duration_ms)),
            prompt: book.conversation.recent_text(HINT_CHARS),
            words,
            preview,
            draft: None,
        }
    }

    /// Recognises a line that is still being spoken. A settled one may be complete.
    async fn preview(&mut self, heard: Heard, settled: bool) {
        let session = self.session.clone();
        let settings = session.settings();
        if let Some(written) = &heard.written {
            if settings.recognition.live_preview {
                self.show(&heard, &written.recognition, false, &settings);
            }
            return;
        }
        let stage = session.recognition();
        let too_slow = self.pace > if settled { MAX_SETTLED_PACE } else { MAX_PREVIEW_PACE };
        // With a cloud service every preview would be paid like a finished line.
        if !stage.service.info.is_local || too_slow || !(settled || settings.recognition.live_preview) {
            return;
        }
        let words = settled && stage.service.worker.capabilities().word_timestamps;
        let request = self.request(&heard, &settings, words, !settled);
        let cancel = session.cancel.child_token();
        let started = Instant::now();
        let (result, print) = {
            let _busy = session.board.busy(Work::Transcribing);
            let print = async { if settled { voice_print(&session, &heard).await } else { None } };
            tokio::select! {
                done = async { tokio::join!(stage.service.worker.transcribe(request, &cancel), print) } => done,
                _ = session.heard.overtaken(&heard) => {
                    cancel.cancel();
                    return;
                }
            }
        };
        self.measure(&heard, started);
        // An error will come up again with the finished line.
        let Ok(recognition) = result else { return };
        if settings.recognition.live_preview {
            self.show(&heard, &recognition, settled, &settings);
        }
        if settled {
            self.early.retain(|e| e.heard.index == heard.index);
            let recognition_ms = started.elapsed().as_millis() as u32;
            self.early.push(Early { heard, recognition, print, recognition_ms });
        }
    }

    /// Shows the text of a line that is still being spoken.
    fn show(&mut self, heard: &Heard, recognition: &Recognition, settled: bool, settings: &Settings) {
        let session = self.session.clone();
        let text = text::clean(&recognition.text);
        if text.is_empty() {
            return;
        }
        let (text, start_ms) = match &self.carried {
            Some(c) if c.next == heard.index => (text::join(&c.text, &text), c.start_ms),
            _ => (text, heard.start_ms),
        };
        let language = settings.recognition.source_language.clone().or_else(|| {
            let guess = recognition.language.as_ref().map(|l| l.code.clone());
            guess.or_else(|| session.book().language.current().map(Into::into))
        });
        let translate = needs_translation(language.as_deref(), settings);
        let same_line = self.partial.as_mut().filter(|p| p.index == heard.index);
        let mut guess = same_line.and_then(|p| p.guess.take());
        let mut is_new = false;
        let fill = |line: &mut TranscriptSegment| {
            is_new = line.original_text != text;
            line.start_ms = start_ms;
            line.end_ms = heard.end_ms;
            line.source_language = language;
            if is_new {
                line.original_text = text;
                line.translation_status = waiting(line);
                line.latency = SegmentLatency::default();
                // Ends the work on the shorter text before it can take the new one.
                guess = None;
            }
        };
        let partial = match &mut self.partial {
            Some(partial) if partial.index == heard.index => {
                session.reword(&mut session.book(), partial.sequence, fill);
                partial
            }
            _ => {
                self.drop_partial();
                let sequence = session.add(&mut session.book(), fill).sequence;
                self.partial.insert(Partial { index: heard.index, sequence, guess: None })
            }
        };
        // The words so far are not the whole line. In the cloud a guess would be paid as well.
        let is_wanted = || {
            let is_free = session.translation().on().is_some_and(|t| t.service.info.is_local);
            let book = session.book();
            let is_sketched = |l| sketch::is_final(&session, &translate::request(&book, l, settings));
            is_free && !book.line(partial.sequence).is_some_and(is_sketched)
        };
        if is_new && settled && translate && is_wanted() {
            guess = Some(translate::guess(&session, partial.sequence));
        }
        partial.guess = guess;
    }

    fn measure(&mut self, heard: &Heard, started: Instant) {
        let audio = (heard.end_ms - heard.start_ms).max(1_000) as f32 / 1000.0;
        let pace = started.elapsed().as_secs_f32() / audio;
        self.pace = if self.pace == 0.0 { pace } else { self.pace * 0.7 + pace * 0.3 };
    }

    fn drop_partial(&mut self) {
        if let Some(partial) = self.partial.take() {
            self.session.remove_partial(partial.sequence);
        }
    }

    async fn line(&mut self, mut heard: Heard, cut: bool) {
        let session = self.session.clone();
        let settings = session.settings();
        if self.partial.as_ref().is_some_and(|p| p.index != heard.index) {
            self.drop_partial();
        }
        if self.carried.as_ref().is_some_and(|c| c.next != heard.index) {
            self.publish_carried();
        }

        let early = std::mem::take(&mut self.early).into_iter().find(|e| e.heard.has_words_of(&heard));
        let (recognition, print, recognition_ms) = match (heard.written.take(), early) {
            (Some(written), _) => (written.recognition, voice_print(&session, &heard).await, written.took_ms),
            (None, Some(early)) => (early.recognition, early.print, early.recognition_ms),
            (None, None) => {
                let started = Instant::now();
                let (result, print) = {
                    let _busy = session.board.busy(Work::Transcribing);
                    tokio::join!(self.recognize(&heard, &settings), voice_print(&session, &heard))
                };
                self.measure(&heard, started);
                match result {
                    Ok(recognition) => (recognition, print, started.elapsed().as_millis() as u32),
                    Err(error) => return self.failed(&heard, error),
                }
            }
        };
        session.stats().recognition.record(recognition_ms);

        let duration_ms = heard.end_ms - heard.start_ms;
        let text = text::clean(&recognition.text);
        if text.is_empty() || text::is_implausible(&text, duration_ms, heard.level) {
            self.drop_partial();
            return self.publish_carried();
        }
        let origin = Origin {
            language: self.language(&recognition, &text, duration_ms, &settings),
            speaker_id: print.and_then(|p| self.speaker(&p, &heard)),
            recognition_ms,
        };
        let (text, start_ms, words) = match self.carried.take() {
            Some(c) => (text::join(&c.text, &text), c.start_ms, vec![]),
            None => (text, heard.start_ms, placed(recognition.words, &heard)),
        };
        let (complete, unfinished) = if cut { text::split_unfinished(&text) } else { (text.as_str(), "") };
        let end_ms = text::moment_after(complete, &text, start_ms, heard.end_ms);
        let pieces = text::split_long(complete, start_ms, end_ms);
        for (piece, words) in text::with_words(pieces, words) {
            self.publish(piece, words, &origin);
        }
        if !unfinished.is_empty() {
            self.carried = Some(Carried {
                next: heard.index + 1,
                text: unfinished.to_owned(),
                start_ms: end_ms,
                end_ms: heard.end_ms,
                origin,
            });
        }
    }

    async fn recognize(&self, heard: &Heard, settings: &Settings) -> Result<Recognition, AppError> {
        let session = &self.session;
        let stage = session.recognition();
        let is_local = stage.service.info.is_local;
        // Word times are free on this computer and slow in the cloud.
        let words = stage.service.worker.capabilities().word_timestamps
            && (is_local || settings.recognition.latency_mode == LatencyMode::Accuracy);
        let request = self.request(heard, settings, words, false);
        session
            .patiently(&stage.breaker, is_local, heard.end_ms, || {
                let (worker, request, cancel) = (stage.service.worker.clone(), request.clone(), session.cancel.clone());
                async move { worker.transcribe(request, &cancel).await }
            })
            .await
    }

    /// Language of the line. Automatic detection is smoothed over several lines.
    fn language(&self, recognition: &Recognition, text: &str, duration_ms: i64, settings: &Settings) -> Option<String> {
        if let Some(fixed) = &settings.recognition.source_language {
            return Some(fixed.clone());
        }
        let guess = recognition.language.clone().or_else(|| language::detect(text));
        let (language, current) = {
            let mut book = self.session.book();
            let language = book.language.observe(guess.as_ref(), duration_ms);
            (language, book.language.current().map(str::to_owned))
        };
        self.session.board.update(|s| s.detected_language = current);
        language
    }

    /// Finds out who said the line, and gives a new person a voice.
    fn speaker(&self, print: &[f32], heard: &Heard) -> Option<String> {
        let session = &self.session;
        let pitch = pitch::median_pitch(&heard.samples);
        let mut book = session.book();
        let found = book.speakers.assign(print, pitch, heard.end_ms - heard.start_ms, new_id);
        let mut id = found.speaker_id;
        let merged = book.speakers.merge_similar();
        let cast = session.voice().on().is_some_and(|voice| voice.cast(&mut book.speakers, &session.settings()));
        if found.changed || merged.is_some() || cast {
            session.publish_speakers(&book);
        }
        if let Some((gone, kept)) = merged {
            let theirs: Vec<i64> = book
                .lines
                .values()
                .filter(|l| l.speaker_id.as_deref() == Some(gone.as_str()))
                .map(|l| l.sequence)
                .collect();
            for sequence in theirs {
                session.change_in(&mut book, sequence, |l| l.speaker_id = Some(kept.clone()));
            }
            session.ports.journal.speaker_removed(&gone);
            if id.as_ref() == Some(&gone) {
                id = Some(kept);
            }
        }
        id
    }

    /// Makes a finished line and sends it on to the translation.
    fn publish(&mut self, piece: Piece, words: Vec<Word>, origin: &Origin) {
        let session = self.session.clone();
        let settings = session.settings();
        let target = settings.translation.target_language.clone();
        let translate = needs_translation(origin.language.as_deref(), &settings);
        let voice = session.voice().on().cloned().filter(|_| translate);
        let (partial, mut guess) = self.partial.take().map_or((None, None), |p| (Some(p.sequence), p.guess));

        let mut guessed = false;
        let delay_ms = (session.clock.now_ms() - piece.end_ms).max(0) as u32;
        let fill = |line: &mut TranscriptSegment| {
            let has_guess = matches!(line.translation_status, TranslationStatus::Translating | TranslationStatus::Done);
            let is_same = line.original_text == piece.text && line.target_language == target;
            guessed = translate && has_guess && is_same;
            if translate && is_same && line.translated_text.is_some() {
                line.latency.subtitle_delay_ms.get_or_insert(delay_ms);
            }
            line.start_ms = piece.start_ms;
            line.end_ms = piece.end_ms;
            line.original_text = piece.text.clone();
            line.source_language = origin.language.clone();
            line.target_language = target;
            line.speaker_id = origin.speaker_id.clone();
            line.transcription_status = TranscriptionStatus::Final;
            if !translate {
                line.translated_text = None;
                line.translation_status = TranslationStatus::Skipped;
            } else if !guessed {
                line.translation_status = waiting(line);
            }
            if !guessed {
                // Ends the work on the shorter text before somebody else can take the line.
                guess = None;
            }
            line.voice_status = if voice.is_some() { VoiceStatus::Pending } else { VoiceStatus::Off };
            line.words = words;
            line.latency.recognition_ms = Some(origin.recognition_ms);
        };
        let line = {
            // A translation can be ready at any moment. Whoever brings it needs the book first,
            // so by then the line has its place in the dialogue and in the queue of the voice.
            let mut book = session.book();
            let line = match partial {
                Some(sequence) => session.reword(&mut book, sequence, fill),
                None => Some(session.add(&mut book, fill)),
            };
            let Some(line) = line else { return };
            if let Some(voice) = &voice {
                voice.expect(line.sequence, piece.end_ms);
            }
            let name = book.speaker_name(origin.speaker_id.as_deref());
            book.conversation.add(line.sequence, piece.end_ms, name, &piece.text);
            line
        };
        if let Some(guess) = guess {
            guess.disarm();
        }
        if translate && !guessed {
            translate::spawn(&session, line.sequence, None);
        } else if guessed && line.translation_status == TranslationStatus::Done {
            session.stats().subtitle_delay.record(line.latency.subtitle_delay_ms.unwrap_or_default());
            translate::complete(&session, &line);
        }
    }

    fn publish_carried(&mut self) {
        if let Some(c) = self.carried.take() {
            let piece = Piece { text: c.text, start_ms: c.start_ms, end_ms: c.end_ms };
            self.publish(piece, vec![], &c.origin);
        }
    }

    /// The line could not be recognised.
    fn failed(&mut self, heard: &Heard, error: AppError) {
        self.publish_carried();
        if error.is_cancelled() {
            return self.drop_partial();
        }
        if needs_user(error.code) || error.code == ErrorCode::UnsupportedLanguage {
            // Without recognition there is nothing left to do.
            return self.session.fail(error);
        }
        let fill = |line: &mut TranscriptSegment| {
            line.start_ms = heard.start_ms;
            line.end_ms = heard.end_ms;
            line.original_text = String::new();
            line.translated_text = None;
            line.transcription_status = TranscriptionStatus::Failed;
            line.translation_status = TranslationStatus::Skipped;
            line.error = Some(error.message.clone());
        };
        match self.partial.take() {
            Some(partial) => {
                self.session.change(partial.sequence, fill);
            }
            None => {
                self.session.add(&mut self.session.book(), fill);
            }
        }
        self.session.board.problem("A line could not be recognised", &error);
    }
}

/// Status of a line that got new words. The translation of the old ones stays visible for now.
fn waiting(line: &TranscriptSegment) -> TranslationStatus {
    if line.translated_text.is_some() { TranslationStatus::Draft } else { TranslationStatus::Pending }
}

pub(super) fn needs_translation(language: Option<&str>, settings: &Settings) -> bool {
    let is_foreign = language.is_none_or(|l| !same_language(l, &settings.translation.target_language));
    is_foreign && wants_translation(settings)
}

async fn voice_print(session: &Session, heard: &Heard) -> Option<Vec<f32>> {
    let identifier = session.identifier()?;
    // Without a voice print the line simply has no speaker.
    identifier.voice_print(heard.samples.clone()).await.ok().flatten()
}

/// Moves word times from the start of the audio to the start of the session.
fn placed(words: Vec<Word>, heard: &Heard) -> Vec<Word> {
    let place = |ms: i64| (heard.start_ms + ms).clamp(heard.start_ms, heard.end_ms);
    words.into_iter().map(|w| Word { start_ms: place(w.start_ms), end_ms: place(w.end_ms), ..w }).collect()
}
