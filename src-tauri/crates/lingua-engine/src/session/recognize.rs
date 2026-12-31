//! Turns heard audio into lines of text, one after the other.
//!
//! While one line is being recognised, the words of the next ones already appear, when somebody
//! writes them along.

use super::{Recognition as Stage, Session, needs_user, new_id, sketch, translate, wants_translation};
use crate::board::Work;
use crate::detect::detect;
use crate::language;
use crate::queue::{Heard, HeardKind, Written};
use crate::text::{self, Piece};
use lingua_audio::dsp::segmenter::SegmentEnd;
use lingua_providers::{Impression, Recognition, RecognitionRequest, Said, log_odds};
use lingua_types::{
    AppError, ErrorCode, LatencyMode, SegmentLatency, Settings, TranscriptSegment, TranscriptionStatus,
    TranslationStatus, VoiceStatus, Word, same_language,
};
use std::collections::BTreeMap;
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
/// After a longer break the line before says little about the next one.
const LONGEST_BREAK_MS: i64 = 1_500;
/// After a longer silence somebody else may speak.
const LONGEST_BREATH_MS: i64 = 190;
/// Most sound of two lines together. The recogniser listens to both and needs time for each second.
const LONGEST_PAIR_MS: i64 = 12_000;
/// Numbers for the lines of one piece of audio. The words of the next piece can be visible before
/// anybody knows how many lines this one makes, and their order must be right from the start.
const ROOM: i64 = 1_000;

/// Number of the first line of a piece of audio.
fn first_line(index: u64) -> i64 {
    index as i64 * ROOM
}

pub(super) async fn run(session: Arc<Session>) {
    let mut desk = Desk {
        session,
        partials: BTreeMap::new(),
        done: 0,
        latest: None,
        newest_ms: i64::MIN,
        before: None,
        carried: None,
        early: vec![],
        pace: 0.0,
        level: 0.0,
    };
    while let Some(heard) = desk.next().await {
        match heard.kind {
            HeardKind::Preview { .. } if heard.written.is_some() => desk.words(heard),
            HeardKind::Preview { settled } => desk.preview(heard, settled).await,
            HeardKind::Final { end } => desk.line(heard, end).await,
            HeardKind::Discarded => {
                desk.finish(heard.index);
                desk.publish_carried();
            }
        }
    }
    desk.drop_partials(i64::MAX);
    desk.publish_carried();
}

/// The beginning of a sentence whose rest is in the next piece of audio.
struct Carried {
    /// Number of its line, when nothing follows.
    sequence: i64,
    /// Index of the audio that continues the sentence.
    next: u64,
    /// The spoken language that the user had chosen. In another one, the audio does not continue it.
    chosen: Option<String>,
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

/// What was recognised when a pause began. It is valid if nobody said another word.
struct Early {
    heard: Heard,
    /// The spoken language that the user had chosen.
    chosen: Option<String>,
    recognition: Recognition,
    sound: Sound,
    recognition_ms: u32,
}

/// What the sound of a line tells beside its words.
struct Sound {
    /// Whose voice it is.
    print: Option<Vec<f32>>,
    impression: Option<Impression>,
}

impl Sound {
    /// Whether nobody speaks, and the recogniser has only heard words in music or noise.
    fn lacks_speech(&self, text: &str, heard: &Heard) -> bool {
        self.impression.is_some_and(|it| text::is_invented(text, it.speech + log_odds(heard.certainty)))
    }

    /// Whether somebody clearly speaks in a line that is not finished yet, so that its words may be shown.
    /// Without an answer of the sound model, every line counts as speech.
    fn speaks(&self, heard: &Heard) -> bool {
        self.impression.is_none_or(|it| text::is_spoken(it.speech + log_odds(heard.certainty)))
    }
}

/// A line that the next one may go on from.
struct Before {
    said: Said,
    /// The spoken language that the user had chosen.
    chosen: Option<String>,
    start_ms: i64,
    speech_end_ms: i64,
    end_ms: i64,
}

struct Desk {
    session: Arc<Session>,
    /// Lines that show what is being said, each with the work on the translation of its text so far.
    partials: BTreeMap<i64, Option<DropGuard>>,
    /// Everything before this index is finished. Words that come later than that are of no use.
    done: u64,
    /// The newest words that somebody has written along.
    latest: Option<Heard>,
    /// When the newest of the written words was said that were visible so far.
    newest_ms: i64,
    /// The line that was recognised last.
    before: Option<Before>,
    carried: Option<Carried>,
    /// One for each pause in the open line.
    early: Vec<Early>,
    /// Seconds of work per second of audio, averaged.
    pace: f32,
    /// Loudness of the lines so far, averaged.
    level: f32,
}

impl Desk {
    async fn next(&self) -> Option<Heard> {
        tokio::select! {
            _ = self.session.cancel.cancelled() => None,
            heard = self.session.heard.next() => heard,
        }
    }

    fn request(&self, heard: &Heard, stage: &Stage, words: bool, preview: bool) -> RecognitionRequest {
        let duration_ms = heard.end_ms - heard.start_ms;
        let written = self.latest.as_ref().filter(|words| words.index == heard.index);
        let draft = written.and_then(|words| words.written.as_ref()).map(|w| w.recognition.text.clone());
        let before = self.before.as_ref().filter(|_| !preview).filter(|before| self.is_helpful(before, heard, stage));
        let book = self.session.book();
        RecognitionRequest {
            samples: heard.samples.clone(),
            language: stage.language.clone().or_else(|| book.language.hint(duration_ms)),
            prompt: book.conversation.recent_text(HINT_CHARS),
            words,
            preview,
            draft,
            before: before.map(|before| before.said.clone()),
        }
    }

    /// Whether the recogniser should listen to the line before as well. It makes fewer mistakes then, but it
    /// needs more time. A long line helps itself.
    fn is_helpful(&self, before: &Before, heard: &Heard, stage: &Stage) -> bool {
        let is_fast_enough =
            self.pace < MAX_PREVIEW_PACE && self.session.settings().recognition.latency_mode != LatencyMode::LowLatency;
        // Somebody else may speak another language. The recogniser could not find that out with the voice
        // of the first one in its ear.
        let is_same_voice = heard.speech_start_ms - before.speech_end_ms < LONGEST_BREATH_MS;
        let is_same_language = is_same_voice || stage.language.is_some();
        is_fast_enough
            && is_same_language
            && before.chosen == stage.language
            && heard.start_ms - before.end_ms < LONGEST_BREAK_MS
            && heard.end_ms - before.start_ms < LONGEST_PAIR_MS
    }

    /// Does some work, and meanwhile shows the words that somebody writes along.
    async fn meanwhile<T>(&mut self, work: impl Future<Output = T>) -> T {
        let session = self.session.clone();
        let mut work = std::pin::pin!(work);
        loop {
            tokio::select! {
                biased;
                done = &mut work => return done,
                words = session.heard.text() => self.words(words),
            }
        }
    }

    /// Shows what somebody has written along.
    fn words(&mut self, heard: Heard) {
        let settings = self.session.settings();
        let Some(Written { recognition, speaks, .. }) = &heard.written else { return };
        if heard.index < self.done || !settings.recognition.live_preview {
            return;
        }
        let stage = self.session.recognition();
        let is_beginning = |early: &&Early| early.heard.index == heard.index && early.chosen == stage.language;
        let early = self.early.iter().rfind(is_beginning);
        // Words for music or noise stay unseen. That somebody writes along counts all the same. Whoever listened
        // to the line up to a pause may have heard somebody as well, and then the words after the pause follow.
        let is_spoken = *speaks || early.is_some_and(|early| early.sound.speaks(&early.heard));
        // The careful text is better, as far as it goes.
        match early {
            Some(early) if early.heard.speech_end_ms >= heard.speech_end_ms => {}
            Some(early) if is_spoken => {
                let after_ms = early.heard.speech_end_ms - heard.start_ms;
                let news = recognition.words.iter().skip_while(|w| w.start_ms < after_ms).map(|w| w.text.as_str());
                let text = news.fold(early.recognition.text.clone(), |text, word| text::append(&text, word));
                self.show(&heard, &Recognition { text, ..recognition.clone() }, false, &settings);
            }
            None if is_spoken => self.show(&heard, recognition, false, &settings),
            _ => {}
        }
        self.latest = Some(heard);
    }

    /// Recognises a line that is still being spoken. A settled one may be complete.
    async fn preview(&mut self, heard: Heard, settled: bool) {
        let session = self.session.clone();
        let settings = session.settings();
        let stage = session.recognition();
        let too_slow = self.pace > if settled { MAX_SETTLED_PACE } else { MAX_PREVIEW_PACE };
        // Somebody who writes along is good enough until the speaker pauses.
        let is_written = self.latest.as_ref().is_some_and(|words| words.index == heard.index);
        let is_useful = settled || settings.recognition.live_preview && !is_written;
        // With a cloud service every preview would be paid like a finished line.
        if !stage.service.info.is_local || too_slow || !is_useful {
            return;
        }
        let words = settled && stage.service.worker.capabilities().word_timestamps;
        let request = self.request(&heard, &stage, words, !settled);
        let cancel = session.cancel.child_token();
        let started = Instant::now();
        let done = self.meanwhile(async {
            let _busy = session.board.busy(Work::Transcribing);
            let sound = listen_to(&session, &heard, settled);
            tokio::select! {
                done = async { tokio::join!(stage.service.worker.transcribe(request, &cancel), sound) } => Some(done),
                _ = session.heard.overtaken(&heard) => {
                    cancel.cancel();
                    None
                }
            }
        });
        let Some((result, sound)) = done.await else { return };
        self.measure(&heard, started);
        // An error will come up again with the finished line.
        let Ok(recognition) = result else { return };
        let newer = self.latest.take_if(|words| words.index == heard.index);
        let is_old = newer.as_ref().is_some_and(|words| !settled || words.speech_end_ms > heard.speech_end_ms);
        if settings.recognition.live_preview && !is_old && sound.speaks(&heard) {
            self.show(&heard, &recognition, settled, &settings);
        }
        if settled {
            self.early.retain(|e| e.heard.index == heard.index);
            let recognition_ms = started.elapsed().as_millis() as u32;
            self.early.push(Early { heard, chosen: stage.language.clone(), recognition, sound, recognition_ms });
        }
        // The speaker may have gone on meanwhile.
        if let Some(words) = newer {
            self.words(words);
        }
    }

    /// Shows the text of a line that is still being spoken.
    fn show(&mut self, heard: &Heard, recognition: &Recognition, settled: bool, settings: &Settings) {
        let session = self.session.clone();
        let text = text::clean(&recognition.text);
        if text.is_empty() {
            return;
        }
        let stage = session.recognition();
        if self.carried.as_ref().is_some_and(|c| c.next == heard.index && c.chosen != stage.language) {
            self.publish_carried();
        }
        let (text, start_ms) = match &self.carried {
            Some(c) if c.next == heard.index => (text::join(&c.text, &text), c.start_ms),
            _ => (text, heard.start_ms),
        };
        let language = stage.language.clone().or_else(|| {
            let known = || session.book().language.current().map(Into::into);
            language::certain(recognition.language.as_ref())
                .or_else(known)
                .or_else(|| detect(&text, None).map(Into::into))
        });
        let translate = needs_translation(language.as_deref(), settings);
        let sequence = first_line(heard.index);
        let partial = self.partials.remove(&sequence);
        let is_visible = partial.is_some();
        let mut guess = partial.flatten();
        let mut has_news = false;
        let fill = |line: &mut TranscriptSegment| {
            line.start_ms = start_ms;
            line.end_ms = heard.end_ms;
            line.source_language = language;
            if line.original_text != text {
                // Somebody who writes along knows when each word was said, and that tells it better.
                has_news = heard.written.is_some() || text::goes_further(&line.original_text, &text);
                line.original_text = text;
                line.translation_status = waiting(line);
                line.latency = SegmentLatency::default();
                // Ends the work on the shorter text before it can take the new one.
                guess = None;
            }
        };
        if is_visible {
            session.reword(&mut session.book(), sequence, fill);
        } else {
            session.add(&mut session.book(), sequence, fill);
        }
        if has_news {
            self.measure_live_text(heard, recognition);
        }
        // The words so far are not the whole line. In the cloud a guess would be paid as well.
        let is_wanted = || {
            let is_free = session.translation().on().is_some_and(|t| t.service.info.is_local);
            let book = session.book();
            let is_sketched = |l| sketch::is_final(&session, &translate::request(&book, l, settings));
            is_free && !book.line(sequence).is_some_and(is_sketched)
        };
        if settled && translate && guess.is_none() && is_wanted() {
            guess = Some(translate::guess(&session, sequence));
        }
        self.partials.insert(sequence, guess);
    }

    /// Measures how late the newest word of a text has appeared.
    fn measure_live_text(&mut self, heard: &Heard, recognition: &Recognition) {
        let is_word = |w: &&Word| w.text.contains(char::is_alphanumeric);
        let newest = recognition.words.iter().rfind(is_word);
        let said_ms = newest.map_or(heard.end_ms, |w| heard.start_ms + w.start_ms);
        if heard.written.is_some() {
            // After a cut, words appear again that were visible in the line before.
            if said_ms <= self.newest_ms {
                return;
            }
            self.newest_ms = said_ms;
        }
        // The last words can come after the end of a line. They belong to the finished text, which is
        // measured by itself.
        if !self.session.heard.has_ended(heard.index) {
            let delay_ms = (self.session.clock.now_ms() - said_ms).max(0) as u32;
            self.session.stats().live_text.record(delay_ms);
        }
    }

    fn measure(&mut self, heard: &Heard, started: Instant) {
        let audio = (heard.end_ms - heard.start_ms).max(1_000) as f32 / 1000.0;
        let pace = started.elapsed().as_secs_f32() / audio;
        self.pace = if self.pace == 0.0 { pace } else { self.pace * 0.7 + pace * 0.3 };
    }

    /// Takes away the unfinished lines before this number.
    fn drop_partials(&mut self, before: i64) {
        let later = self.partials.split_off(&before);
        for sequence in std::mem::replace(&mut self.partials, later).into_keys() {
            self.session.remove_partial(sequence);
        }
    }

    /// Nothing more will be written about this piece of audio, nor about those before it.
    fn finish(&mut self, index: u64) {
        self.done = index + 1;
        self.early.clear();
        self.drop_partials(first_line(self.done));
    }

    async fn line(&mut self, mut heard: Heard, end: SegmentEnd) {
        let session = self.session.clone();
        let settings = session.settings();
        let stage = session.recognition();
        self.drop_partials(first_line(heard.index));
        if self.carried.as_ref().is_some_and(|c| c.next != heard.index || c.chosen != stage.language) {
            self.publish_carried();
        }

        let is_answer = |e: &Early| e.heard.has_words_of(&heard) && e.chosen == stage.language;
        let early = self.early.iter().position(is_answer).map(|at| self.early.remove(at));
        let samples = early.as_ref().map_or(&heard.samples, |early| &early.heard.samples).clone();
        let (recognition, sound, recognition_ms) = match (heard.written.take(), early) {
            (Some(written), _) => {
                (written.recognition, self.meanwhile(listen_to(&session, &heard, true)).await, written.took_ms)
            }
            (None, Some(early)) => (early.recognition, early.sound, early.recognition_ms),
            (None, None) => {
                let started = Instant::now();
                // Word times are free on this computer and slow in the cloud. Those that come unasked are
                // used as well.
                let words = stage.service.worker.capabilities().word_timestamps
                    && (stage.service.info.is_local || settings.recognition.latency_mode == LatencyMode::Accuracy);
                let request = self.request(&heard, &stage, words, false);
                let work = async {
                    let _busy = session.board.busy(Work::Transcribing);
                    let sound = listen_to(&session, &heard, true);
                    tokio::join!(recognize(&session, &stage, heard.end_ms, request), sound)
                };
                let (result, sound) = self.meanwhile(work).await;
                self.measure(&heard, started);
                match result {
                    Ok(recognition) => (recognition, sound, started.elapsed().as_millis() as u32),
                    Err(error) => return self.failed(&heard, error),
                }
            }
        };
        session.stats().recognition.record(recognition_ms);

        let duration_ms = heard.end_ms - heard.start_ms;
        let text = text::clean(&recognition.text);
        if text.is_empty()
            || text::is_implausible(&text, duration_ms, heard.level, self.level)
            || sound.lacks_speech(&text, &heard)
        {
            self.finish(heard.index);
            return self.publish_carried();
        }
        self.level = if self.level == 0.0 { heard.level } else { self.level * 0.8 + heard.level * 0.2 };
        let origin = Origin {
            language: self.language(&stage, &recognition, &text, duration_ms),
            speaker_id: sound.print.and_then(|p| self.speaker(&p, sound.impression, &heard)),
            recognition_ms,
        };
        let said = Said { samples, text: recognition.text.clone() };
        let (text, start_ms, words) = match self.carried.take() {
            Some(c) => (text::join(&c.text, &text), c.start_ms, vec![]),
            None => (text, heard.start_ms, placed(recognition.words, &heard)),
        };
        // Recognisers put a full stop at the end of nearly every text. Before a gap it is a real one.
        let is_whole = text::is_complete(&text) && heard.speech_end_ms < heard.end_ms;
        let is_cut = end == SegmentEnd::MaxLength && !is_whole;
        let (complete, unfinished) = if is_cut { text::split_unfinished(&text) } else { (text.as_str(), "") };
        let end_ms = text::moment_after(complete, &text, start_ms, heard.end_ms);
        let pieces = text::split_long(complete, start_ms, end_ms);
        let mut sequence = first_line(heard.index);
        for (piece, words) in text::with_words(pieces, words) {
            self.publish(sequence, piece, words, &origin);
            sequence += 1;
        }
        self.finish(heard.index);
        self.before = Some(Before {
            said,
            chosen: stage.language.clone(),
            start_ms: heard.start_ms,
            speech_end_ms: heard.speech_end_ms,
            end_ms: heard.end_ms,
        });
        if !unfinished.is_empty() {
            self.carried = Some(Carried {
                sequence,
                next: heard.index + 1,
                chosen: stage.language.clone(),
                text: unfinished.to_owned(),
                start_ms: end_ms,
                end_ms: heard.end_ms,
                origin,
            });
            // The rest of the sentence may be visible already. Now it gets its beginning.
            if let Some(words) = self.latest.take_if(|words| words.index == heard.index + 1) {
                self.words(words);
            }
        }
    }

    /// Language of the line. Automatic detection is smoothed over several lines.
    fn language(&self, stage: &Stage, recognition: &Recognition, text: &str, duration_ms: i64) -> Option<String> {
        if let Some(fixed) = &stage.language {
            return Some(fixed.clone());
        }
        let (language, current, is_lost) = {
            let mut book = self.session.book();
            let language = book.language.observe(recognition.language.as_ref(), text, duration_ms);
            (language, book.language.current().map(str::to_owned), book.language.is_lost())
        };
        self.session.board.update(|s| s.detected_language = current);
        if is_lost {
            let message = "The speech recognition is not sure which language it hears.";
            let error = AppError::new(ErrorCode::UnsupportedLanguage, message).with_hint(
                "Choose the spoken language yourself. If it is not in the list, use another recognition model.",
            );
            self.session.board.problem("Which language is spoken?", &error);
        }
        language
    }

    /// Finds out who said the line, and gives a new person a voice.
    fn speaker(&self, print: &[f32], impression: Option<Impression>, heard: &Heard) -> Option<String> {
        let session = &self.session;
        let man = impression.map(|it| it.man);
        let mut book = session.book();
        let found = book.speakers.assign(print, man, heard.end_ms - heard.start_ms, new_id);
        let mut id = found.speaker_id;
        let merged = book.speakers.merge_similar();
        let cast = session.voice().on().is_some_and(|voice| voice.cast(&mut book.speakers, &session.settings()));
        let is_news = found.changed || merged.is_some() || cast;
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
        // After the lines of a joined speaker have moved: whoever is missing in the list and still has lines was
        // forgotten, not joined, and a page that shows the session keeps that speaker.
        if is_news {
            session.publish_speakers(&book);
        }
        id
    }

    /// Makes a finished line and sends it on to the translation.
    fn publish(&mut self, sequence: i64, piece: Piece, words: Vec<Word>, origin: &Origin) {
        let session = self.session.clone();
        let settings = session.settings();
        let target = settings.translation.target_language.clone();
        let translate = needs_translation(origin.language.as_deref(), &settings);
        let voice = session.voice().on().cloned().filter(|_| translate);
        let partial = self.partials.remove(&sequence);
        let is_visible = partial.is_some();
        let mut guess = partial.flatten();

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
            let line = if is_visible {
                session.reword(&mut book, sequence, fill)
            } else {
                Some(session.add(&mut book, sequence, fill))
            };
            let Some(line) = line else { return };
            if let Some(voice) = &voice {
                voice.expect(line.sequence, piece.end_ms);
            }
            let name = book.speaker_name(origin.speaker_id.as_deref());
            book.conversation.add(line.sequence, piece.end_ms, name, &piece.text);
            line
        };
        let is_sketched = guess.is_none();
        if let Some(guess) = guess {
            guess.disarm();
        }
        if translate && !guessed {
            translate::spawn(&session, line.sequence, true);
        } else if guessed && line.translation_status == TranslationStatus::Done {
            session.stats().subtitle_delay.record(line.latency.subtitle_delay_ms.unwrap_or_default());
            // The chosen translator has recorded its work itself. Of the quick one, only the last draft counts.
            if let Some(translation_ms) = line.latency.translation_ms.filter(|_| is_sketched) {
                session.stats().translation.record(translation_ms);
            }
            translate::complete(&session, &line);
        }
    }

    fn publish_carried(&mut self) {
        if let Some(c) = self.carried.take() {
            let piece = Piece { text: c.text, start_ms: c.start_ms, end_ms: c.end_ms };
            self.publish(c.sequence, piece, vec![], &c.origin);
        }
    }

    /// The line could not be recognised.
    fn failed(&mut self, heard: &Heard, error: AppError) {
        self.publish_carried();
        if error.is_cancelled() {
            return self.finish(heard.index);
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
        let sequence = first_line(heard.index);
        if self.partials.remove(&sequence).is_some() {
            self.session.change(sequence, fill);
        } else {
            self.session.add(&mut self.session.book(), sequence, fill);
        }
        self.finish(heard.index);
        self.session.board.problem("A line could not be recognised", &error);
    }
}

async fn recognize(
    session: &Session,
    stage: &Stage,
    end_ms: i64,
    request: RecognitionRequest,
) -> Result<Recognition, AppError> {
    session
        .patiently(&stage.breaker, stage.service.info.is_local, end_ms, || {
            let (worker, request, cancel) = (stage.service.worker.clone(), request.clone(), session.cancel.clone());
            async move { worker.transcribe(request, &cancel).await }
        })
        .await
}

/// Status of a line that got new words. The translation of the old ones stays visible for now.
pub(super) fn waiting(line: &TranscriptSegment) -> TranslationStatus {
    if line.translated_text.is_some() { TranslationStatus::Draft } else { TranslationStatus::Pending }
}

pub(super) fn needs_translation(language: Option<&str>, settings: &Settings) -> bool {
    let is_foreign = language.is_none_or(|l| !same_language(l, &settings.translation.target_language));
    is_foreign && wants_translation(settings)
}

/// Listens to a line without understanding its words. While somebody still speaks it, nobody needs to know
/// who that is.
async fn listen_to(session: &Session, heard: &Heard, is_whole: bool) -> Sound {
    let print = async { if is_whole { voice_print(session, heard).await } else { None } };
    let (print, impression) = tokio::join!(print, impression(session, heard));
    Sound { print, impression }
}

async fn impression(session: &Session, heard: &Heard) -> Option<Impression> {
    let judged = session.judge()?.judge(heard.samples.clone()).await;
    // Without a judgement every line counts as speech.
    judged.inspect_err(|error| tracing::warn!(%error, "nobody has judged the sound of a line")).ok()
}

async fn voice_print(session: &Session, heard: &Heard) -> Option<Vec<f32>> {
    let identifier = session.identifier()?;
    identifier.voice_print(heard.samples.clone()).await.unwrap_or_else(|error| {
        // The line simply has no speaker then.
        session.board.problem("Speakers cannot be told apart", &error);
        None
    })
}

/// Moves word times from the start of the audio to the start of the session.
fn placed(words: Vec<Word>, heard: &Heard) -> Vec<Word> {
    let place = |ms: i64| (heard.start_ms + ms).clamp(heard.start_ms, heard.end_ms);
    words.into_iter().map(|w| Word { start_ms: place(w.start_ms), end_ms: place(w.end_ms), ..w }).collect()
}
