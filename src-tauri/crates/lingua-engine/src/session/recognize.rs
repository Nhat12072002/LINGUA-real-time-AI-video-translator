//! Turns heard audio into lines of text, one after the other.

use super::{Session, needs_user, new_id, translate, wants_translation};
use crate::board::Work;
use crate::language;
use crate::queue::{Heard, HeardKind};
use crate::text::{self, Piece};
use lingua_audio::dsp::pitch;
use lingua_providers::{Recognition, RecognitionRequest};
use lingua_types::{
    AppError, ErrorCode, LatencyMode, Settings, TranscriptionStatus, TranslationStatus, VoiceStatus, Word,
    same_language,
};
use std::sync::Arc;
use std::time::Instant;

/// Previews pause while recognition takes longer than this share of real time.
/// They would delay the finished lines and slow the video down.
const MAX_PREVIEW_PACE: f32 = 0.25;
/// Previous text that is sent along as a hint, in characters.
const HINT_CHARS: usize = 200;

pub(super) async fn run(session: Arc<Session>) {
    let mut desk = Desk { session, partial: None, carried: None, pace: 0.0 };
    while let Some(heard) = desk.next().await {
        match heard.kind {
            HeardKind::Preview => desk.preview(heard).await,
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

struct Desk {
    session: Arc<Session>,
    /// The line that shows what is being said: index of the audio, position in the dialogue.
    partial: Option<(u64, i64)>,
    carried: Option<Carried>,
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
        }
    }

    /// Shows the text of a line that is still being spoken.
    async fn preview(&mut self, heard: Heard) {
        let session = self.session.clone();
        let settings = session.settings();
        let stage = session.recognition();
        // With a cloud service every preview would be paid like a finished line.
        if !settings.recognition.live_preview || !stage.service.info.is_local || self.pace > MAX_PREVIEW_PACE {
            return;
        }
        let request = self.request(&heard, &settings, false, true);
        let cancel = session.cancel.child_token();
        let started = Instant::now();
        let result = {
            let _busy = session.board.busy(Work::Transcribing);
            tokio::select! {
                result = stage.service.worker.transcribe(request, &cancel) => result,
                _ = session.heard.overtaken() => {
                    cancel.cancel();
                    return;
                }
            }
        };
        self.measure(&heard, started);
        // An error will come up again with the finished line.
        let Ok(recognition) = result else { return };
        let text = text::clean(&recognition.text);
        if text.is_empty() {
            return;
        }
        let (text, start_ms) = match &self.carried {
            Some(c) if c.next == heard.index => (text::join(&c.text, &text), c.start_ms),
            _ => (text, heard.start_ms),
        };
        let language = settings.recognition.source_language.clone().or_else(|| {
            recognition.language.map(|l| l.code).or_else(|| session.book().language.current().map(Into::into))
        });
        let fill = |line: &mut lingua_types::TranscriptSegment| {
            line.start_ms = start_ms;
            line.end_ms = heard.end_ms;
            line.original_text = text;
            line.source_language = language;
        };
        match self.partial {
            Some((index, sequence)) if index == heard.index => {
                session.change(sequence, fill);
            }
            _ => {
                self.drop_partial();
                self.partial = Some((heard.index, session.add(fill)));
            }
        }
    }

    fn measure(&mut self, heard: &Heard, started: Instant) {
        let audio = (heard.end_ms - heard.start_ms).max(1_000) as f32 / 1000.0;
        let pace = started.elapsed().as_secs_f32() / audio;
        self.pace = if self.pace == 0.0 { pace } else { self.pace * 0.7 + pace * 0.3 };
    }

    fn drop_partial(&mut self) {
        if let Some((_, sequence)) = self.partial.take() {
            self.session.remove_partial(sequence);
        }
    }

    async fn line(&mut self, heard: Heard, cut: bool) {
        let session = self.session.clone();
        let settings = session.settings();
        if self.partial.is_some_and(|(index, _)| index != heard.index) {
            self.drop_partial();
        }
        if self.carried.as_ref().is_some_and(|c| c.next != heard.index) {
            self.publish_carried();
        }

        let started = Instant::now();
        let (result, print) = {
            let _busy = session.board.busy(Work::Transcribing);
            tokio::join!(self.recognize(&heard, &settings), voice_print(&session, &heard))
        };
        self.measure(&heard, started);
        let recognition = match result {
            Ok(recognition) => recognition,
            Err(error) => return self.failed(&heard, error),
        };
        let recognition_ms = started.elapsed().as_millis() as u32;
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
        let foreign = origin.language.as_deref().is_none_or(|l| !same_language(l, &target));
        let translate = foreign && wants_translation(&settings);
        let voice = session.voice().on().cloned().filter(|_| translate);
        let fill = |line: &mut lingua_types::TranscriptSegment| {
            line.start_ms = piece.start_ms;
            line.end_ms = piece.end_ms;
            line.original_text = piece.text.clone();
            line.source_language = origin.language.clone();
            line.target_language = target;
            line.speaker_id = origin.speaker_id.clone();
            line.transcription_status = TranscriptionStatus::Final;
            line.translation_status = if translate { TranslationStatus::Pending } else { TranslationStatus::Skipped };
            line.voice_status = if voice.is_some() { VoiceStatus::Pending } else { VoiceStatus::Off };
            line.words = words;
            line.latency.recognition_ms = Some(origin.recognition_ms);
        };
        let sequence = match self.partial.take() {
            Some((_, sequence)) => session.change(sequence, fill).map(|l| l.sequence),
            None => Some(session.add(fill)),
        };
        let Some(sequence) = sequence else { return };
        {
            let mut book = session.book();
            let name = book.speaker_name(origin.speaker_id.as_deref());
            book.conversation.add(sequence, piece.end_ms, name, &piece.text);
        }
        if translate {
            // The place in the spoken dialogue is taken now, because translations
            // can arrive in another order.
            if let Some(voice) = voice {
                voice.expect(sequence, piece.end_ms);
            }
            translate::spawn(&session, sequence);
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
        let fill = |line: &mut lingua_types::TranscriptSegment| {
            line.start_ms = heard.start_ms;
            line.end_ms = heard.end_ms;
            line.original_text = String::new();
            line.transcription_status = TranscriptionStatus::Failed;
            line.translation_status = TranslationStatus::Skipped;
            line.error = Some(error.message.clone());
        };
        match self.partial.take() {
            Some((_, sequence)) => {
                self.session.change(sequence, fill);
            }
            None => {
                self.session.add(fill);
            }
        }
        self.session.board.problem("A line could not be recognised", &error);
    }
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
