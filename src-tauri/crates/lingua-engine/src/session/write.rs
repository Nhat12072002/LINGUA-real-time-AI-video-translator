//! Writes along while somebody speaks.
//!
//! Some recognisers take the sound as it comes and know a word a moment after it was said. Such a
//! recogniser works on a thread of its own.
//!
//! When it writes the lines itself, it stands between the ears and the queue. Its text also shows
//! where a sentence ends, so a line can be finished although the speaker goes on. When it only
//! writes a draft, it stands beside them: the ears finish the lines, another recogniser writes them,
//! and nobody waits for the draft.
//!
//! Such a recogniser also writes words for music and noise. So the sound model listens to the open
//! line, and its answer travels with the words.

use super::Session;
use crate::board::Work;
use crate::queue::{Heard, HeardKind, Written};
use crate::text;
use lingua_audio::dsp::SPEECH_RATE;
use lingua_audio::dsp::segmenter::SegmentEnd;
use lingua_providers::{Impression, Live, Recognition, Token, log_odds};
use lingua_types::{AppError, AppResult, LatencyMode, Word, is_dense_script};
use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const SAMPLES_PER_MS: usize = SPEECH_RATE as usize / 1000;
/// When sound has to wait longer than this, the computer is too slow, and the rest of the line is
/// given up.
const MAX_WAITING: Duration = Duration::from_secs(10);
/// The same for a draft. Nobody can read along with text that comes later.
const MAX_WAITING_DRAFT: Duration = Duration::from_secs(2);
/// While the sound model has heard nobody speak in a line, it listens again after this much more sound.
const LISTEN_AGAIN: usize = 800 * SAMPLES_PER_MS;
/// A line that goes on from the one before is listened to when this much sound has come since the cut. Less
/// tells too little, and the voice detector must have heard some of the line as well.
const LISTEN_FIRST: usize = 400 * SAMPLES_PER_MS;
/// It hears the first ten seconds of a line, so more sound than that changes nothing.
const LISTENS_TO: usize = 10_000 * SAMPLES_PER_MS;

/// Says what a piece of sound is like. `None` when nobody can tell.
type Judge = Box<dyn Fn(Arc<[f32]>) -> Option<Impression> + Send>;

enum Sound {
    /// The next sound of the open line, and when it was heard.
    Speech(Speech, Instant),
    /// The ears have finished a line.
    Line(Heard),
}

pub(super) struct Speech {
    /// Number of the line, as the ears count.
    pub index: u64,
    /// Session time of the first sample.
    pub start_ms: i64,
    /// End of the last word so far.
    pub speech_end_ms: i64,
    pub samples: Vec<f32>,
    pub level: f32,
    pub certainty: f32,
}

/// The thread that writes along. It ends when this is dropped.
pub(super) struct Writer {
    sounds: Sender<Sound>,
    thread: JoinHandle<u64>,
    /// Another recogniser writes the finished lines.
    pub is_draft: bool,
}

impl Writer {
    /// `first` is the number of the first line.
    pub fn spawn(session: &Arc<Session>, live: Live, first: u64) -> AppResult<Self> {
        let (sounds, inbox) = channel();
        let is_draft = live.is_draft;
        let session = session.clone();
        // The sound model works for the async tasks, and this thread waits for its answer.
        let listener = session.clone();
        let judge: Judge = Box::new(move |samples| {
            let judge = listener.judge()?;
            // An error comes up again with the finished line.
            listener.runtime.block_on(judge.judge(samples)).ok()
        });
        let thread = std::thread::Builder::new()
            .name("lingua-write".into())
            .spawn(move || run(&session, Lines::new(live, first).heard_by(judge), &inbox))
            .map_err(|error| AppError::internal(format!("LINGUA could not begin to show live text: {error}")))?;
        Ok(Self { sounds, thread, is_draft })
    }

    pub fn hear(&self, speech: Speech) {
        let _ = self.sounds.send(Sound::Speech(speech, Instant::now()));
    }

    pub fn line(&self, heard: Heard) {
        let _ = self.sounds.send(Sound::Line(heard));
    }

    /// Waits until everything that was heard is written. Returns the number after the last line.
    pub fn finish(self) -> u64 {
        drop(self.sounds);
        self.thread.join().unwrap_or_else(|_| {
            tracing::error!("the thread that writes along ended unexpectedly");
            0
        })
    }
}

fn run(session: &Session, mut lines: Lines, sounds: &Receiver<Sound>) -> u64 {
    let is_draft = lines.live.is_draft;
    let max_waiting = if is_draft { MAX_WAITING_DRAFT } else { MAX_WAITING };
    let mut out = vec![];
    let mut busy = None;
    // The rest of a line that came too fast, or that the recogniser could not take.
    let mut skipping = false;
    while let Ok(sound) = sounds.recv() {
        if session.cancel.is_cancelled() {
            break;
        }
        let settings = session.settings();
        let rules = Rules::for_mode(settings.recognition.latency_mode);
        let result = match sound {
            Sound::Speech(speech, heard_at) => {
                if !skipping && heard_at.elapsed() > max_waiting {
                    skipping = true;
                    if is_draft {
                        tracing::info!("the computer is too busy to write along with this line");
                    } else {
                        session.overloaded(1);
                    }
                }
                if skipping {
                    continue;
                }
                busy.get_or_insert_with(|| session.board.busy(Work::Transcribing));
                if lines.open.is_none() {
                    let chosen = session.recognition().language.clone();
                    // A draft must not wait until the language is certain.
                    let known = || session.book().language.current().map(str::to_owned);
                    let language = chosen.or_else(|| is_draft.then(known).flatten());
                    lines.begin(&speech, language.as_deref());
                }
                lines.speech(&speech, &rules, &mut out)
            }
            Sound::Line(heard) => {
                let goes_on = match heard.kind {
                    HeardKind::Preview { .. } => true,
                    HeardKind::Final { end } => end.goes_on(),
                    HeardKind::Discarded => false,
                };
                let result = lines.line(&heard, &rules, &mut out);
                if !goes_on {
                    skipping = false;
                    busy = None;
                }
                result
            }
        };
        for heard in out.drain(..) {
            session.hand_over(heard);
        }
        if let Err(error) = result {
            skipping = true;
            if is_draft {
                tracing::warn!(%error, "nobody writes along with this line");
            } else {
                session.board.problem("A line could not be recognised", &error);
            }
        }
    }
    lines.index
}

/// When a line may end although the speaker goes on. The end of a sentence is always good enough.
struct Rules {
    /// After this time a comma is good enough as well.
    clause_ms: i64,
    /// After this time the end of any word is.
    longest_ms: i64,
}

impl Rules {
    fn for_mode(mode: LatencyMode) -> Self {
        let (clause_ms, longest_ms) = match mode {
            LatencyMode::LowLatency => (3_000, 6_500),
            LatencyMode::Balanced => (5_000, 9_000),
            LatencyMode::Accuracy => (9_000, 15_000),
        };
        Self { clause_ms, longest_ms }
    }

    /// Number of tokens that make up the finished line. At least one word follows them.
    fn end_of_line(&self, tokens: &[Token], age_ms: i64) -> Option<usize> {
        let text: String = tokens.iter().map(|t| t.text.as_str()).collect();
        let clause = || if age_ms >= self.clause_ms { text::last_clause(&text) } else { None };
        if let Some(end) = text::first_sentence(&text).or_else(clause) {
            let mut length = 0;
            let last = tokens.iter().position(|t| {
                length += t.text.len();
                length >= end
            })?;
            return Some(last + 1).filter(|count| *count < tokens.len());
        }
        if age_ms >= self.longest_ms { longest_pause(tokens) } else { None }
    }
}

/// The word in the second half of the line with the longest pause before it.
fn longest_pause(tokens: &[Token]) -> Option<usize> {
    let begins_word = |t: &Token| {
        let first = t.text.chars().next();
        first.is_some_and(|c| c == ' ' || c.is_alphanumeric() && is_dense_script(c))
    };
    let half = (tokens.len() / 2).max(1);
    (half..tokens.len()).filter(|i| begins_word(&tokens[*i])).max_by_key(|i| tokens[*i].at_ms - tokens[*i - 1].at_ms)
}

/// Cuts the text of a recogniser that writes along into lines.
struct Lines {
    live: Live,
    /// Number of the open line, or of the next one.
    index: u64,
    open: Option<Open>,
    /// End of the last sound.
    ended_ms: Option<i64>,
    /// Listens to the open line. Without it, every line counts as speech.
    judge: Option<Judge>,
}

/// What was heard since the speaker paused.
#[derive(Clone)]
struct Open {
    /// Session time of the first sound.
    began_ms: i64,
    /// Start of the line. It is later when the lines before were finished without a pause.
    start_ms: i64,
    /// End of the sound so far.
    now_ms: i64,
    /// End of the last word so far.
    speech_end_ms: i64,
    /// Sound of the line so far. A draft keeps it for the sound model alone, because the ears have it as well.
    samples: Vec<f32>,
    level: f32,
    certainty: f32,
    /// Samples that the sound model had heard when it was asked last, and from how many on it is asked first.
    judged: usize,
    first: usize,
    /// It has clearly heard somebody speak in this line, or cannot tell. Nobody has to ask it again.
    speaks: bool,
    /// The line goes on from one whose words were shown, and the sound model has heard nothing in it that
    /// would leave the line out.
    assumed: bool,
    /// Tokens of the lines before.
    before: usize,
    /// Tokens that were looked at.
    seen: usize,
}

impl Open {
    /// Session time of a token.
    fn moment(&self, token: &Token) -> i64 {
        self.began_ms + token.at_ms
    }

    /// Whether the words so far may be shown.
    fn is_spoken(&self) -> bool {
        self.speaks || self.assumed
    }

    /// Whether it is time for the sound model to listen: at the first word, and then after more sound, until
    /// it has clearly heard somebody speak.
    fn is_due(&self) -> bool {
        let from = if self.judged == 0 { self.first } else { self.judged + LISTEN_AGAIN };
        !self.speaks && self.judged < LISTENS_TO && self.samples.len() >= from
    }

    /// Lets the sound model listen to the line so far, which has these words. Without an answer, the line
    /// counts as speech.
    fn listen(&mut self, judge: &Judge, words: &str) {
        self.judged = self.samples.len();
        let Some(sound) = judge(self.samples.as_slice().into()) else {
            self.speaks = true;
            return;
        };
        let evidence = sound.speech + log_odds(self.certainty);
        self.speaks = text::is_spoken(evidence);
        // Words that follow visible ones stand still when they are taken back, in the middle of a sentence. So
        // it takes as much as it takes to leave out the line.
        self.assumed &= !text::is_invented(words, evidence);
    }

    /// Another line begins with this much of the sound, without a pause. The sound model has not heard it by
    /// itself yet, so it starts as the line before ended.
    fn go_on_with(&mut self, samples: Vec<f32>) {
        self.assumed = self.is_spoken();
        self.first = samples.len() + LISTEN_FIRST;
        (self.samples, self.judged, self.speaks) = (samples, 0, false);
    }
}

impl Lines {
    fn new(live: Live, first: u64) -> Self {
        Self { live, index: first, open: None, ended_ms: None, judge: None }
    }

    fn heard_by(self, judge: Judge) -> Self {
        Self { judge: Some(judge), ..self }
    }

    /// Somebody starts to speak. `sound` is the first one of the line.
    fn begin(&mut self, sound: &Speech, language: Option<&str>) {
        let start_ms = sound.start_ms;
        let silence = self.ended_ms.map(|end_ms| Duration::from_millis((start_ms - end_ms).max(0) as u64));
        self.live.writer.begin(language, silence);
        if self.live.is_draft {
            self.index = sound.index;
        }
        self.open = Some(Open {
            began_ms: start_ms,
            start_ms,
            now_ms: start_ms,
            speech_end_ms: start_ms,
            samples: vec![],
            level: 0.0,
            certainty: 0.0,
            judged: 0,
            first: 1,
            speaks: false,
            assumed: false,
            before: 0,
            seen: 0,
        });
    }

    fn speech(&mut self, sound: &Speech, rules: &Rules, out: &mut Vec<Heard>) -> AppResult<()> {
        let Some(open) = &mut self.open else { return Ok(()) };
        open.now_ms += (sound.samples.len() / SAMPLES_PER_MS) as i64;
        open.speech_end_ms = sound.speech_end_ms;
        open.level = open.level.max(sound.level);
        open.certainty = open.certainty.max(sound.certainty);
        self.ended_ms = Some(open.now_ms);
        open.samples.extend_from_slice(&sound.samples);
        let result = self.live.writer.hear(&sound.samples);
        if result.is_err() {
            self.open = None;
            return result;
        }
        self.look(rules, out);
        Ok(())
    }

    fn line(&mut self, heard: &Heard, rules: &Rules, out: &mut Vec<Heard>) -> AppResult<()> {
        let is_draft = self.live.is_draft;
        match heard.kind {
            // The words show the open line.
            HeardKind::Preview { .. } => {}
            HeardKind::Final { end } if end.goes_on() => {
                // Without a draft, the text knows a better place than the ears.
                if is_draft {
                    self.split(heard, out);
                }
            }
            HeardKind::Final { .. } => {
                let started = Instant::now();
                let result = if self.open.is_some() { self.live.writer.finish() } else { Ok(()) };
                if result.is_ok() {
                    self.look(rules, out);
                }
                if !is_draft {
                    self.close_last(heard, started.elapsed().as_millis() as u32, out);
                }
                self.open = None;
                return result;
            }
            HeardKind::Discarded => {
                self.open = None;
                if !is_draft {
                    out.push(Heard { index: self.index, ..heard.clone() });
                }
            }
        }
        Ok(())
    }

    /// The ears have cut the line that a draft belongs to. The rest is shown as the next line.
    fn split(&mut self, heard: &Heard, out: &mut Vec<Heard>) {
        self.index = heard.index;
        if let Some(open) = &mut self.open {
            let words = open.before..self.live.writer.written().partition_point(|t| open.moment(t) < heard.end_ms);
            // The ears have the sound of the finished line.
            let length = ((heard.end_ms - open.start_ms).max(0) as usize * SAMPLES_PER_MS).min(open.samples.len());
            let rest = open.samples.split_off(length);
            open.samples.clear();
            let finished = Open { now_ms: heard.end_ms, speech_end_ms: heard.speech_end_ms, ..open.clone() };
            open.go_on_with(rest);
            // The ears measure every line by itself, and what they say about the next one comes with its sound.
            (open.level, open.certainty) = (0.0, 0.0);
            open.before = words.end;
            open.start_ms = heard.end_ms;
            self.show(&finished, words, out);
        }
        self.index += 1;
        self.show_open(out);
    }

    /// Takes note of new words.
    fn look(&mut self, rules: &Rules, out: &mut Vec<Heard>) {
        let written = self.live.writer.written();
        match &mut self.open {
            Some(open) if open.seen < written.len() => {
                open.seen = written.len();
                if self.live.is_draft {
                    // The last words of a line can come after the ears have cut it.
                    open.before = written.partition_point(|t| open.moment(t) < open.start_ms);
                }
            }
            // The sound model listens again when more sound has come, without waiting for another word. Words
            // that have waited for its answer appear then.
            Some(open) if self.judge.is_some() && open.before < written.len() && open.is_due() => {
                let waited = !open.is_spoken();
                self.listen();
                if waited && self.open.as_ref().is_some_and(Open::is_spoken) {
                    self.show_open(out);
                }
                return;
            }
            _ => return,
        }
        while !self.live.is_draft
            && let Some(open) = &self.open
            && let tokens = &self.live.writer.written()[open.before..]
            && let Some(count) = rules.end_of_line(tokens, open.now_ms - open.start_ms)
        {
            // The line ends between its last word and the next one.
            let end_ms = (open.moment(&tokens[count - 1]) + open.moment(&tokens[count])) / 2;
            self.close(count, end_ms, 0, out);
        }
        self.show_open(out);
    }

    /// Lets the sound model listen to the open line when it is time. It listens from the first word on, so a
    /// line without words costs nothing.
    fn listen(&mut self) {
        let written = self.live.writer.written();
        if let (Some(open), Some(judge)) = (&mut self.open, &self.judge)
            && written.len() > open.before
            && open.is_due()
        {
            let words: String = written[open.before..].iter().map(|t| t.text.as_str()).collect();
            open.listen(judge, &words);
        }
    }

    /// Shows the words of the open line, and says whether somebody speaks in it.
    fn show_open(&mut self, out: &mut Vec<Heard>) {
        self.listen();
        if let Some(open) = &self.open {
            self.show(open, open.before..self.live.writer.written().len(), out);
        }
    }

    fn show(&self, open: &Open, tokens: Range<usize>, out: &mut Vec<Heard>) {
        let tokens = &self.live.writer.written()[tokens];
        if !tokens.is_empty() {
            out.push(Heard {
                index: self.index,
                start_ms: open.start_ms,
                speech_start_ms: open.start_ms,
                speech_end_ms: open.speech_end_ms,
                end_ms: open.now_ms,
                samples: Arc::from([]),
                level: open.level,
                certainty: open.certainty,
                kind: HeardKind::Preview { settled: false },
                written: Some(Written {
                    recognition: self.recognition(tokens, open, open.now_ms),
                    took_ms: 0,
                    // Without a sound model, every line counts as speech.
                    speaks: self.judge.is_none() || open.is_spoken(),
                }),
            });
        }
    }

    /// Finishes the last line before a pause.
    fn close_last(&mut self, heard: &Heard, took_ms: u32, out: &mut Vec<Heard>) {
        let left = self.open.as_ref().map_or(0, |open| self.live.writer.written().len() - open.before);
        if left > 0 {
            self.close(left, heard.end_ms, took_ms, out);
        } else {
            // Something of the line may be visible, for example a word that was only noise.
            out.push(Heard { index: self.index, kind: HeardKind::Discarded, samples: Arc::from([]), ..heard.clone() });
        }
    }

    /// Finishes a line of so many tokens. What comes later belongs to the next one.
    fn close(&mut self, count: usize, end_ms: i64, took_ms: u32, out: &mut Vec<Heard>) {
        let Some(mut open) = self.open.take() else { return };
        let end_ms = end_ms.clamp(open.start_ms, open.now_ms);
        let tokens = &self.live.writer.written()[open.before..][..count];
        let recognition = self.recognition(tokens, &open, end_ms);
        let length = ((end_ms - open.start_ms) as usize * SAMPLES_PER_MS).min(open.samples.len());
        let rest = open.samples.split_off(length);
        out.push(Heard {
            index: self.index,
            start_ms: open.start_ms,
            speech_start_ms: open.start_ms,
            speech_end_ms: end_ms,
            end_ms,
            samples: std::mem::take(&mut open.samples).into(),
            level: open.level,
            certainty: open.certainty,
            kind: HeardKind::Final { end: SegmentEnd::Pause },
            // Whoever recognises the line listens to all of it.
            written: Some(Written { recognition, took_ms, speaks: true }),
        });
        self.index += 1;
        open.before += count;
        open.start_ms = end_ms;
        open.go_on_with(rest);
        self.open = Some(open);
    }

    /// Text of a line with the times of its words, which count from the start of the line.
    fn recognition(&self, tokens: &[Token], open: &Open, end_ms: i64) -> Recognition {
        let mut words: Vec<Word> = vec![];
        for token in tokens {
            let at_ms = open.moment(token).clamp(open.start_ms, end_ms) - open.start_ms;
            let text = token.text.trim_start();
            let continues = text.len() == token.text.len() && !text.starts_with(is_dense_script);
            match words.last_mut() {
                Some(word) if continues => word.text.push_str(text),
                last => {
                    if let Some(word) = last {
                        word.end_ms = at_ms;
                    }
                    words.push(Word { text: text.to_owned(), start_ms: at_ms, end_ms: end_ms - open.start_ms });
                }
            }
        }
        words.retain(|w| !w.text.is_empty());
        let text = tokens.iter().map(|t| t.text.as_str()).collect::<String>().trim().to_owned();
        Recognition { text, language: self.live.writer.language(), words }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Dialogue, FakeWriter};
    use std::collections::VecDeque;
    use std::sync::Mutex;

    const FRAME: usize = 512;

    /// A sound model with these answers about speech, and the milliseconds of sound that it was asked about.
    fn sound_model(answers: &[f32]) -> (Judge, Arc<Mutex<Vec<usize>>>) {
        let asked = Arc::new(Mutex::new(vec![]));
        let (answers, heard) = (Mutex::new(VecDeque::from(answers.to_vec())), asked.clone());
        let judge: Judge = Box::new(move |samples| {
            heard.lock().unwrap().push(samples.len() / SAMPLES_PER_MS);
            answers.lock().unwrap().pop_front().map(|speech| Impression { speech, man: 0.0 })
        });
        (judge, asked)
    }

    /// Whether its words may be shown, for every text that was written.
    fn shown(out: &[Heard]) -> Vec<bool> {
        out.iter().filter_map(|h| h.written.as_ref().map(|w| w.speaks)).collect()
    }

    struct Desk {
        lines: Lines,
        rules: Rules,
        now_ms: i64,
        /// How sure the voice detector is of the sound.
        certainty: f32,
        out: Vec<Heard>,
    }

    impl Desk {
        fn new(dialogue: Dialogue, is_draft: bool) -> Self {
            let live = Live { writer: Box::new(FakeWriter::new(dialogue)), is_draft };
            let rules = Rules::for_mode(LatencyMode::Balanced);
            Self { lines: Lines::new(live, 0), rules, now_ms: 1_000, certainty: 0.9, out: vec![] }
        }

        fn speak(&mut self, index: u64, ms: i64) {
            for _ in 0..ms / 32 {
                let speech = Speech { certainty: self.certainty, ..speech(index, self.now_ms, FRAME) };
                if self.lines.open.is_none() {
                    self.lines.begin(&speech, Some("en"));
                }
                self.lines.speech(&speech, &self.rules, &mut self.out).unwrap();
                self.now_ms += 32;
            }
        }

        fn line(&mut self, index: u64, kind: HeardKind, end_ms: i64) {
            let heard = Heard {
                index,
                start_ms: 0,
                speech_start_ms: 0,
                speech_end_ms: end_ms,
                end_ms,
                samples: Arc::from([]),
                level: 0.1,
                certainty: 0.9,
                kind,
                written: None,
            };
            self.lines.line(&heard, &self.rules, &mut self.out).unwrap();
        }

        fn pause(&mut self) {
            self.line(0, HeardKind::Final { end: SegmentEnd::Pause }, self.now_ms);
        }

        /// Number of the line, and its text.
        fn texts(&self, finished: bool) -> Vec<(u64, String)> {
            let kind = |h: &&Heard| matches!(h.kind, HeardKind::Final { .. }) == finished;
            let text = |h: &Heard| h.written.as_ref().map(|w| w.recognition.text.clone()).unwrap_or_default();
            self.out.iter().filter(kind).map(|h| (h.index, text(h))).collect()
        }

        fn finished(&self) -> Vec<&Heard> {
            self.out.iter().filter(|h| matches!(h.kind, HeardKind::Final { .. })).collect()
        }
    }

    fn line(index: u64, text: &str) -> (u64, String) {
        (index, text.to_owned())
    }

    fn speech(index: u64, start_ms: i64, samples: usize) -> Speech {
        let speech_end_ms = start_ms + (samples / SAMPLES_PER_MS) as i64;
        Speech { index, start_ms, speech_end_ms, samples: vec![0.1; samples], level: 0.1, certainty: 0.9 }
    }

    #[test]
    fn words_are_shown_while_they_are_spoken() {
        let mut desk = Desk::new(vec![vec![(200, " Where"), (500, " are"), (900, " you?")]], false);
        desk.speak(0, 1_088);
        assert_eq!(desk.texts(false), [line(0, "Where"), line(0, "Where are")]);
        assert!(desk.finished().is_empty());
        desk.pause();
        let finished = desk.finished();
        let heard = finished[0];
        assert_eq!((heard.start_ms, heard.end_ms, heard.samples.len()), (1_000, 2_088, 1_088 * 16));
        let recognition = &heard.written.as_ref().unwrap().recognition;
        assert_eq!(recognition.text, "Where are you?");
        let words: Vec<_> = recognition.words.iter().map(|w| (w.text.as_str(), w.start_ms, w.end_ms)).collect();
        assert_eq!(words, [("Where", 200, 500), ("are", 500, 900), ("you?", 900, 1_088)]);
        // The next line is a new one.
        desk.speak(1, 640);
        desk.pause();
        assert_eq!(desk.out.last().unwrap().kind, HeardKind::Discarded, "nobody said a word");
    }

    #[test]
    fn a_sentence_is_finished_although_the_speaker_goes_on() {
        let words = [" Where have", " you been", "?", " I", " waited", " all day."];
        let mut desk = Desk::new(vec![(200..).step_by(400).zip(words).collect()], false);
        desk.speak(0, 2_016);
        assert_eq!(desk.texts(true), [line(0, "Where have you been?")]);
        assert_eq!(desk.texts(false).last(), Some(&line(1, "I")));
        desk.speak(0, 384);
        desk.pause();
        assert_eq!(desk.texts(true), [line(0, "Where have you been?"), line(1, "I waited all day.")]);
        let lines = desk.finished();
        // The cut is between the last token of the sentence and the first of the next one.
        assert_eq!((lines[0].start_ms, lines[0].end_ms, lines[1].start_ms), (1_000, 2_200, 2_200));
        assert_eq!(lines[1].written.as_ref().unwrap().recognition.words[0].start_ms, 200);
        let samples: usize = lines.iter().map(|l| l.samples.len()).sum();
        assert_eq!(samples, 2_400 * 16, "sound was lost or doubled");
    }

    #[test]
    fn a_long_sentence_ends_at_a_comma() {
        let mut words: Vec<(i64, &str)> = (0..16).map(|i| (i * 400, " word")).collect();
        words[3].1 = " first,";
        words[9].1 = " second,";
        let mut desk = Desk::new(vec![words], false);
        desk.speak(0, 4_900);
        assert_eq!(desk.texts(true), []);
        desk.speak(0, 320);
        assert_eq!(desk.texts(true), [line(0, "word word word first, word word word word word second,")]);
    }

    #[test]
    fn a_sentence_without_end_is_cut_at_the_longest_pause() {
        let gap = |i: i64| if i >= 18 { 300 } else { 0 };
        let mut desk = Desk::new(vec![(0..40).map(|i| (i * 400 + gap(i), " word")).collect()], false);
        desk.speak(0, 9_100);
        let texts = desk.texts(true);
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].1.split(' ').count(), 18);
    }

    #[test]
    fn the_ears_may_cut_but_the_text_goes_on() {
        let mut desk = Desk::new(vec![vec![(200, " Nobody"), (600, " knows")]], false);
        desk.speak(0, 640);
        desk.line(0, HeardKind::Final { end: SegmentEnd::MaxLength }, 1_400);
        desk.speak(1, 640);
        desk.pause();
        assert_eq!(desk.texts(true), [line(0, "Nobody knows")]);
    }

    #[test]
    fn noise_leaves_nothing_behind() {
        let mut desk = Desk::new(vec![vec![(0, " Hm")], vec![(0, " Yes.")]], false);
        desk.speak(0, 640);
        desk.line(0, HeardKind::Discarded, 0);
        assert_eq!(desk.out.last().unwrap().kind, HeardKind::Discarded);
        desk.speak(1, 640);
        desk.pause();
        assert_eq!(desk.texts(true), [line(0, "Yes.")]);
    }

    #[test]
    fn a_draft_leaves_the_lines_to_the_ears() {
        let words = vec![(200, " Where have you been?"), (900, " I"), (1_200, " waited.")];
        let mut desk = Desk::new(vec![words, vec![(100, " Yes")]], true);
        desk.speak(4, 1_536);
        assert_eq!(desk.texts(false).last(), Some(&line(4, "Where have you been? I waited.")));
        // The ears cut before the second sentence.
        desk.line(4, HeardKind::Final { end: SegmentEnd::MaxLength }, 1_800);
        let shown = desk.texts(false);
        assert_eq!(shown[shown.len() - 2..], [line(4, "Where have you been?"), line(5, "I waited.")]);
        desk.line(5, HeardKind::Final { end: SegmentEnd::Pause }, 2_536);
        desk.speak(6, 640);
        assert_eq!(desk.texts(false).last(), Some(&line(6, "Yes")));
        desk.line(6, HeardKind::Discarded, 0);
        assert!(desk.lines.open.is_none());
        let kinds = desk.out.iter().map(|h| h.kind).collect::<Vec<_>>();
        assert!(kinds.iter().all(|k| *k == HeardKind::Preview { settled: false }), "somebody else finishes the lines");
    }

    #[test]
    fn late_words_stay_out_of_the_next_line() {
        // The word "been?" is written after the ears have finished its line.
        let mut desk = Desk::new(vec![vec![(200, " Where have you"), (900, " been?"), (1_100, " I waited.")]], true);
        desk.speak(0, 1_088);
        desk.line(0, HeardKind::Final { end: SegmentEnd::MaxLength }, 2_000);
        assert_eq!(desk.texts(false), [line(0, "Where have you"), line(0, "Where have you")]);
        desk.speak(1, 512);
        assert_eq!(desk.texts(false).last(), Some(&line(1, "I waited.")));
        assert_eq!(desk.out.last().unwrap().start_ms, 2_000);
    }

    #[test]
    fn the_last_words_of_a_draft_come_with_its_line() {
        let mut desk = Desk::new(vec![vec![(200, " Where are"), (700, " you?")], vec![(200, " Here.")]], true);
        desk.speak(0, 768);
        assert_eq!(desk.texts(false), [line(0, "Where are")]);
        desk.line(0, HeardKind::Final { end: SegmentEnd::Pause }, 1_768);
        assert_eq!(desk.texts(false).last(), Some(&line(0, "Where are you?")));
        desk.speak(1, 640);
        assert_eq!(desk.texts(false).last(), Some(&line(1, "Here.")));
    }

    #[test]
    fn the_sound_model_listens_until_somebody_speaks() {
        let words = vec![(100, " Oh"), (400, " yeah"), (1_300, " come"), (1_700, " on")];
        let mut desk = Desk::new(vec![words], true);
        // With what the voice detector adds, the first answer is just below the limit, and the second above it.
        let (model, asked) = sound_model(&[-1.5, -1.0]);
        desk.lines.judge = Some(model);
        desk.speak(0, 2_304);
        // It listens again after 800 ms of sound, without waiting for a word, and the words that waited appear.
        // Once it has heard somebody, nobody asks it again.
        assert_eq!(*asked.lock().unwrap(), [416, 1_216]);
        let texts = ["Oh", "Oh yeah", "Oh yeah", "Oh yeah come", "Oh yeah come on"];
        assert_eq!(desk.texts(false), texts.map(|text| line(0, text)));
        assert_eq!(shown(&desk.out), [false, false, true, true, true]);
    }

    #[test]
    fn a_long_line_is_not_listened_to_for_ever() {
        let mut desk = Desk::new(vec![(0..13).map(|i| (100 + i * 1_000, " la")).collect()], true);
        let (model, asked) = sound_model(&[-6.0; 20]);
        desk.lines.judge = Some(model);
        desk.speak(0, 13_024);
        // It hears the first ten seconds of a line, so the last question is the first one after them.
        let asked = asked.lock().unwrap();
        assert_eq!((asked.len(), asked.last()), (13, Some(&10_016)));
        assert!(shown(&desk.out).iter().all(|shown| !shown));
    }

    #[test]
    fn a_line_without_words_is_not_listened_to() {
        let mut desk = Desk::new(vec![vec![(5_000, " Oh")]], true);
        let (model, asked) = sound_model(&[5.0]);
        desk.lines.judge = Some(model);
        desk.speak(0, 2_016);
        assert!(asked.lock().unwrap().is_empty() && desk.out.is_empty());
    }

    #[test]
    fn a_line_that_goes_on_is_listened_to_by_itself() {
        let words = vec![(100, " Where have you been?"), (900, " And"), (1_300, " why"), (1_900, " not?")];
        let mut desk = Desk::new(vec![words], false);
        let (model, asked) = sound_model(&[5.0, -6.0]);
        desk.lines.judge = Some(model);
        desk.speak(0, 1_600);
        assert_eq!(desk.texts(true), [line(0, "Where have you been?")]);
        // The second line begins after 500 ms. Its words are shown as those of the line before were.
        assert_eq!(desk.texts(false), [line(0, "Where have you been?"), line(1, "And"), line(1, "And why")]);
        assert_eq!((shown(&desk.out), asked.lock().unwrap().clone()), (vec![true; 4], vec![416]));
        // When 400 ms of sound have come since the cut, the sound model listens to the second line alone, and
        // does not wait for a word. It clearly hears nobody, so the words that follow stay unseen.
        desk.speak(0, 640);
        assert_eq!(desk.texts(false).last(), Some(&line(1, "And why not?")));
        assert_eq!((shown(&desk.out).last(), asked.lock().unwrap().clone()), (Some(&false), vec![416, 1_132]));
    }

    #[test]
    fn words_after_visible_ones_stay_while_the_sound_model_is_in_doubt() {
        let words = vec![(200, " Where have you been?"), (900, " And"), (1_200, " why"), (2_000, " not?")];
        let mut desk = Desk::new(vec![words], true);
        // After the cut it does not clearly hear somebody, but nothing that would leave the line out either.
        let (model, asked) = sound_model(&[5.0, -3.0, -3.0]);
        desk.lines.judge = Some(model);
        desk.speak(4, 1_536);
        desk.line(4, HeardKind::Final { end: SegmentEnd::MaxLength }, 1_800);
        desk.speak(5, 1_280);
        // Words that stand still in the middle of a sentence disturb more than a few words of a song.
        assert_eq!(desk.texts(false).last(), Some(&line(5, "And why not?")));
        assert!(shown(&desk.out).iter().all(|shown| *shown));
        // It goes on listening until it is sure.
        assert_eq!(*asked.lock().unwrap(), [512, 1_152, 1_952]);
    }

    #[test]
    fn a_line_that_goes_on_from_unseen_words_starts_unseen() {
        let mut desk = Desk::new(vec![vec![(200, " la"), (900, " la"), (1_200, " la")]], true);
        let (model, asked) = sound_model(&[-6.0, -6.0, 5.0]);
        desk.lines.judge = Some(model);
        desk.speak(4, 1_536);
        desk.line(4, HeardKind::Final { end: SegmentEnd::MaxLength }, 1_800);
        // Nobody spoke in the line before, so the words after the cut wait as well,
        assert_eq!(desk.texts(false).last(), Some(&line(5, "la la")));
        assert!(shown(&desk.out).iter().all(|shown| !shown));
        // until the sound model has listened to their line alone and has heard somebody.
        desk.speak(5, 448);
        assert_eq!(desk.texts(false).last(), Some(&line(5, "la la")));
        assert_eq!((shown(&desk.out).last(), asked.lock().unwrap().clone()), (Some(&true), vec![512, 1_312, 1_152]));
    }

    #[test]
    fn a_line_is_judged_by_its_own_certainty() {
        let words = vec![(200, " Where have you been?"), (900, " la"), (1_200, " la"), (2_000, " la")];
        let mut desk = Desk::new(vec![words], true);
        let (model, asked) = sound_model(&[-3.0, -3.0]);
        desk.lines.judge = Some(model);
        // The voice detector is sure of the speech, and that makes up for the doubts of the sound model.
        desk.certainty = 0.999;
        desk.speak(4, 1_536);
        // The ears cut a draft, and what follows is a line of its own.
        desk.line(4, HeardKind::Final { end: SegmentEnd::MaxLength }, 1_800);
        assert_eq!(desk.texts(false)[3..], [line(4, "Where have you been?"), line(5, "la la")]);
        assert_eq!((shown(&desk.out), asked.lock().unwrap().clone()), (vec![true; 5], vec![512]));
        // It is less sure of the music that follows, and what it thought of the line before does not count. With
        // that, the line would be left out if it ended here, so its next words stay unseen.
        desk.certainty = 0.6;
        desk.speak(5, 800);
        assert_eq!(desk.texts(false).last(), Some(&line(5, "la la la")));
        assert_eq!((shown(&desk.out).last(), asked.lock().unwrap().clone()), (Some(&false), vec![512, 1_152]));
    }

    #[test]
    fn without_an_answer_every_line_counts_as_speech() {
        let mut desk = Desk::new(vec![vec![(100, " Oh"), (1_300, " yeah")]], true);
        // The sound model fails.
        let (model, asked) = sound_model(&[]);
        desk.lines.judge = Some(model);
        desk.speak(0, 1_696);
        assert_eq!(shown(&desk.out), [true, true]);
        assert_eq!(asked.lock().unwrap().len(), 1, "it cannot tell, so nobody asks again");
        // There is no sound model at all.
        let mut desk = Desk::new(vec![vec![(100, " Oh")]], true);
        desk.speak(0, 640);
        assert_eq!(shown(&desk.out), [true]);
    }

    #[test]
    fn a_writer_learns_how_long_nobody_spoke() {
        let writer = FakeWriter::new(vec![]);
        let silences = writer.silences.clone();
        let mut lines = Lines::new(Live { writer: Box::new(writer), is_draft: true }, 0);
        let (rules, mut out) = (Rules::for_mode(LatencyMode::Balanced), vec![]);
        // The second line starts with sound that the first one had already.
        for (index, start_ms) in [(0, 1_000), (1, 1_020), (2, 3_052)] {
            let speech = speech(index, start_ms, FRAME);
            lines.begin(&speech, None);
            lines.speech(&speech, &rules, &mut out).unwrap();
        }
        assert_eq!(*silences.lock().unwrap(), [None, Some(Duration::ZERO), Some(Duration::from_secs(2))]);
    }

    #[test]
    fn a_failure_ends_the_line() {
        let mut writer = FakeWriter::new(vec![vec![(0, " Oh")], vec![]]);
        writer.fails_after = 1;
        let mut lines = Lines::new(Live { writer: Box::new(writer), is_draft: false }, 0);
        let (rules, mut out) = (Rules::for_mode(LatencyMode::Balanced), vec![]);
        let speech = speech(0, 0, FRAME * 12);
        lines.begin(&speech, None);
        lines.speech(&speech, &rules, &mut out).unwrap();
        assert!(lines.speech(&speech, &rules, &mut out).is_err());
        assert!(lines.open.is_none());
    }

    #[test]
    fn faster_modes_wait_less_for_a_good_place() {
        let rules = [LatencyMode::LowLatency, LatencyMode::Balanced, LatencyMode::Accuracy].map(Rules::for_mode);
        assert!(rules.is_sorted_by_key(|r| (r.clause_ms, r.longest_ms)));
        assert!(rules.iter().all(|r| r.clause_ms < r.longest_ms));
    }

    #[test]
    fn dense_scripts_are_cut_between_characters() {
        let tokens = ["私", "は", "、", "東", "京"].iter().zip([0, 100, 900, 1_000, 1_600]);
        let tokens: Vec<_> = tokens.map(|(text, at_ms)| Token { text: (*text).into(), at_ms }).collect();
        assert_eq!(longest_pause(&tokens), Some(4), "never before a comma");
        assert_eq!(longest_pause(&tokens[..1]), None);
    }
}
