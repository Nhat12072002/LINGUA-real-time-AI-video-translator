use super::{FRAME_LEN, SPEECH_RATE, rms};
use lingua_types::LatencyMode;
use std::collections::VecDeque;

/// Timing rules that decide where a line of dialogue ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmenterConfig {
    /// Pause that ends a short line.
    pub pause_ms: u32,
    /// Pause that ends a line once it is `long_ms` old. The needed pause shrinks
    /// from `pause_ms` to this value while the line grows.
    pub short_pause_ms: u32,
    pub long_ms: u32,
    /// From this age on, a dip of the voice between two words ends the line as well, so that nobody
    /// has to wait for a speaker who never pauses. The older the line, the smaller the dip may be.
    pub dip_ms: u32,
    /// Longest line. Without any dip, it is cut at its quietest recent moment.
    pub max_ms: u32,
    /// Speech shorter than this is treated as noise.
    pub min_speech_ms: u32,
    /// Audio kept from before the detector fired, so first consonants survive.
    pub pre_roll_ms: u32,
    /// Time between two previews of an unfinished line.
    pub preview_ms: u32,
    /// Silence after which the line may be complete. Its preview comes at once then, so
    /// that the text is ready when the pause has become long enough.
    pub settle_ms: u32,
}

impl SegmenterConfig {
    pub fn for_mode(mode: LatencyMode) -> Self {
        let common = Self {
            pause_ms: 450,
            short_pause_ms: 190,
            long_ms: 4_500,
            dip_ms: 3_500,
            max_ms: 7_000,
            min_speech_ms: 160,
            pre_roll_ms: 260,
            preview_ms: 900,
            settle_ms: 96,
        };
        match mode {
            LatencyMode::LowLatency => Self {
                pause_ms: 280,
                short_pause_ms: 130,
                long_ms: 3_000,
                dip_ms: 2_000,
                max_ms: 5_000,
                preview_ms: 600,
                ..common
            },
            LatencyMode::Balanced => common,
            LatencyMode::Accuracy => Self {
                pause_ms: 700,
                short_pause_ms: 320,
                long_ms: 11_000,
                dip_ms: 9_000,
                max_ms: 18_000,
                preview_ms: 1_400,
                settle_ms: 192,
                ..common
            },
        }
    }

    /// For a recogniser that writes along. It finds the ends of sentences in the text, so the sound
    /// only has to tell when somebody stops to speak.
    pub fn for_live(mode: LatencyMode) -> Self {
        let config = Self::for_mode(mode);
        let never = 120_000;
        Self {
            short_pause_ms: config.pause_ms,
            dip_ms: never,
            max_ms: 60_000,
            preview_ms: never,
            settle_ms: never,
            ..config
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentEnd {
    Pause,
    /// The voice dipped between two words. The next line follows without a break.
    Dip,
    /// Cut inside nonstop speech, perhaps in the middle of a word. The next line continues the sentence.
    MaxLength,
    /// The session was stopped.
    Flush,
}

impl SegmentEnd {
    /// The speaker went on, so the next line has already begun.
    pub fn goes_on(self) -> bool {
        matches!(self, Self::Dip | Self::MaxLength)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SegmentEvent {
    /// The unfinished line so far. Replaced by later previews and by `Finished`.
    Preview {
        index: u64,
        start_ms: i64,
        speech_start_ms: i64,
        speech_end_ms: i64,
        samples: Vec<f32>,
        /// A pause has begun. If it lasts, `Finished` brings the same words.
        settled: bool,
    },
    Finished {
        index: u64,
        start_ms: i64,
        /// Beginning of the first word. The line itself begins a little earlier.
        speech_start_ms: i64,
        /// End of the last word. Equal to that of a preview with the same words.
        speech_end_ms: i64,
        end_ms: i64,
        samples: Vec<f32>,
        end: SegmentEnd,
    },
    /// A line that had previews, or that continued a cut line, turned out to be noise.
    Discarded { index: u64 },
}

/// Sound of the open line that nobody has seen yet.
#[derive(Debug, PartialEq)]
pub struct Fresh<'a> {
    /// Number of the line.
    pub index: u64,
    /// Time of the first sample.
    pub start_ms: i64,
    /// End of the last word so far. It stays the same as long as nobody speaks.
    pub speech_end_ms: i64,
    pub samples: &'a [f32],
}

/// Length of a dip that may end a line, 160 ms. The silence before a "t" or a "k" inside a word is shorter.
const DIP_FRAMES: usize = 5;

struct Open {
    index: u64,
    /// Frame number of the first frame in `samples`.
    first_frame: u64,
    samples: Vec<f32>,
    /// Loudness per frame, used to find a good place for a forced cut.
    loudness: Vec<f32>,
    /// Whether somebody spoke, per frame.
    speech: Vec<bool>,
    speech_frames: u32,
    silent_frames: u32,
    frames_since_preview: u32,
    /// Samples that [`Segmenter::fresh`] has returned.
    taken: usize,
    /// The receiver knows about this line, so it must hear how the line ends.
    announced: bool,
}

/// Turns 32 ms frames plus a speech flag into lines of dialogue.
pub struct Segmenter {
    config: SegmenterConfig,
    pre_roll: VecDeque<Vec<f32>>,
    open: Option<Open>,
    next_index: u64,
    frame: u64,
    /// Added to every time, used when capture continues after a gap.
    offset_ms: i64,
}

fn frames(ms: u32) -> u32 {
    (ms * SPEECH_RATE / 1000).div_ceil(FRAME_LEN as u32)
}

fn frame_ms(frame: u64) -> i64 {
    (frame * FRAME_LEN as u64 * 1000 / SPEECH_RATE as u64) as i64
}

impl Open {
    /// Number of the frame with which the first word begins.
    fn speech_start(&self) -> u64 {
        self.first_frame + self.speech.iter().position(|speech| *speech).unwrap_or(0) as u64
    }

    /// Number of the frame after the last word in the first `count` frames.
    fn speech_end(&self, count: usize) -> u64 {
        self.first_frame + self.speech[..count].iter().rposition(|speech| *speech).map_or(0, |last| last as u64 + 1)
    }

    /// Whether the voice has just dipped far enough to end a line of this age. How far that is depends on
    /// the line itself: when music plays, no moment is silent.
    fn dips(&self, config: &SegmenterConfig) -> bool {
        let age = self.loudness.len();
        let (from, to) = (frames(config.dip_ms) as usize, frames(config.max_ms) as usize);
        if age < from {
            return false;
        }
        // Without the silence before the first word.
        let begin = self.speech.iter().position(|speech| *speech).unwrap_or(0);
        let mut heard = self.loudness[begin..].to_vec();
        heard.sort_unstable_by(f32::total_cmp);
        let (quiet, loud) = (heard[heard.len() / 20], heard[heard.len() * 3 / 4]);
        let progress = (age - from) as f32 / (to - from) as f32;
        let limit = quiet + (loud - quiet) * (0.02 + 0.48 * progress.powf(1.5));
        let last = self.loudness[age - DIP_FRAMES..].iter().sum::<f32>() / DIP_FRAMES as f32;
        // Sound that is always as loud as now has no dips.
        last <= limit && last < loud * 0.7
    }
}

impl Segmenter {
    pub fn new(config: SegmenterConfig) -> Self {
        Self { config, pre_roll: VecDeque::new(), open: None, next_index: 0, frame: 0, offset_ms: 0 }
    }

    /// Applies to the next line. Call [`Segmenter::flush`] first.
    pub fn set_config(&mut self, config: SegmenterConfig) {
        self.config = config;
    }

    /// Number of the next line.
    pub fn next_index(&self) -> u64 {
        self.next_index
    }

    /// The next line gets this number at least, because somebody else has used the ones before it.
    pub fn count_from(&mut self, index: u64) {
        self.next_index = self.next_index.max(index);
    }

    /// True while somebody speaks, including short pauses.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Session time at the end of the audio seen so far.
    pub fn now_ms(&self) -> i64 {
        self.offset_ms + frame_ms(self.frame)
    }

    /// Accounts for time that passed without audio, for example after a device change.
    /// Any open line is finished first by the caller through [`Segmenter::flush`].
    pub fn skip_to(&mut self, session_ms: i64) {
        self.offset_ms += (session_ms - self.now_ms()).max(0);
        self.pre_roll.clear();
    }

    pub fn push(&mut self, frame: &[f32], speech: bool, events: &mut Vec<SegmentEvent>) {
        debug_assert_eq!(frame.len(), FRAME_LEN);
        self.frame += 1;
        let Some(open) = &mut self.open else {
            if speech {
                self.start(frame);
            } else {
                self.pre_roll.push_back(frame.to_vec());
                while self.pre_roll.len() > frames(self.config.pre_roll_ms) as usize {
                    self.pre_roll.pop_front();
                }
            }
            return;
        };

        open.samples.extend_from_slice(frame);
        // Silence counts as quieter than any speech when a cut is needed.
        open.loudness.push(if speech { rms(frame) } else { rms(frame) * 0.25 });
        open.speech.push(speech);
        open.frames_since_preview += 1;
        if speech {
            open.speech_frames += 1;
            open.silent_frames = 0;
        } else {
            open.silent_frames += 1;
        }

        let age = open.loudness.len() as u32;
        let settled = open.silent_frames == frames(self.config.settle_ms);
        let due = open.silent_frames == 0 && open.frames_since_preview >= frames(self.config.preview_ms);
        if open.silent_frames >= needed_pause(&self.config, age - open.silent_frames) {
            self.finish(SegmentEnd::Pause, events);
        } else if open.dips(&self.config) {
            let middle = open.loudness.len() - DIP_FRAMES / 2;
            let is_silent = open.silent_frames as usize >= DIP_FRAMES / 2;
            self.split(middle, if is_silent { SegmentEnd::Pause } else { SegmentEnd::Dip }, events);
        } else if age >= frames(self.config.max_ms) {
            self.cut(events);
        } else if (settled || due) && open.speech_frames >= frames(self.config.min_speech_ms) {
            open.frames_since_preview = 0;
            open.announced = true;
            events.push(SegmentEvent::Preview {
                index: open.index,
                start_ms: self.offset_ms + frame_ms(open.first_frame),
                speech_start_ms: self.offset_ms + frame_ms(open.speech_start()),
                speech_end_ms: self.offset_ms + frame_ms(open.speech_end(open.speech.len())),
                samples: open.samples.clone(),
                settled,
            });
        }
    }

    /// Sound of the open line that this function did not return before.
    pub fn fresh(&mut self) -> Option<Fresh<'_>> {
        let open = self.open.as_mut()?;
        open.announced = true;
        let from = std::mem::replace(&mut open.taken, open.samples.len());
        Some(Fresh {
            index: open.index,
            start_ms: self.offset_ms + frame_ms(open.first_frame) + (from * 1000 / SPEECH_RATE as usize) as i64,
            speech_end_ms: self.offset_ms + frame_ms(open.speech_end(open.speech.len())),
            samples: &open.samples[from..],
        })
    }

    /// [`Segmenter::fresh`] returns the open line from its beginning again, because somebody new listens.
    pub fn repeat(&mut self) {
        if let Some(open) = &mut self.open {
            open.taken = 0;
        }
    }

    /// Finishes the open line, for example when the session stops.
    pub fn flush(&mut self, events: &mut Vec<SegmentEvent>) {
        if self.open.is_some() {
            self.finish(SegmentEnd::Flush, events);
        }
    }

    /// Throws the open line away, because it is not dialogue.
    pub fn discard(&mut self, events: &mut Vec<SegmentEvent>) {
        if let Some(open) = self.open.take().filter(|open| open.announced) {
            events.push(SegmentEvent::Discarded { index: open.index });
        }
    }

    fn start(&mut self, frame: &[f32]) {
        let mut samples: Vec<f32> = self.pre_roll.iter().flatten().copied().collect();
        let mut loudness: Vec<f32> = self.pre_roll.iter().map(|f| rms(f) * 0.25).collect();
        let first_frame = self.frame - 1 - self.pre_roll.len() as u64;
        let mut speech = vec![false; self.pre_roll.len()];
        self.pre_roll.clear();
        samples.extend_from_slice(frame);
        loudness.push(rms(frame));
        speech.push(true);
        self.open = Some(Open {
            index: self.next_index,
            first_frame,
            samples,
            loudness,
            speech,
            speech_frames: 1,
            silent_frames: 0,
            frames_since_preview: 0,
            taken: 0,
            announced: false,
        });
        self.next_index += 1;
    }

    fn finish(&mut self, end: SegmentEnd, events: &mut Vec<SegmentEvent>) {
        let Some(mut open) = self.open.take() else { return };
        let speech_start_ms = self.offset_ms + frame_ms(open.speech_start());
        let speech_end_ms = self.offset_ms + frame_ms(open.speech_end(open.speech.len()));
        // Keep a short tail. Recognisers like it, and the rest seeds the next line.
        let keep = frames(120).min(open.silent_frames);
        let surplus = (open.silent_frames - keep) as usize * FRAME_LEN;
        let tail = open.samples.split_off(open.samples.len() - surplus);
        let max_pre_roll = frames(self.config.pre_roll_ms) as usize;
        let tail_frames: Vec<_> = tail.as_chunks::<FRAME_LEN>().0.iter().map(|f| f.to_vec()).collect();
        self.pre_roll.extend(tail_frames.into_iter().rev().take(max_pre_roll).rev());

        if open.speech_frames < frames(self.config.min_speech_ms) {
            if open.announced {
                events.push(SegmentEvent::Discarded { index: open.index });
            }
            return;
        }
        let start_ms = self.offset_ms + frame_ms(open.first_frame);
        let end_ms = start_ms + (open.samples.len() * 1000 / SPEECH_RATE as usize) as i64;
        events.push(SegmentEvent::Finished {
            index: open.index,
            start_ms,
            speech_start_ms,
            speech_end_ms,
            end_ms,
            samples: open.samples,
            end,
        });
    }

    /// Splits nonstop speech at the quietest moment of its last third.
    fn cut(&mut self, events: &mut Vec<SegmentEvent>) {
        let Some(open) = &self.open else { return };
        let n = open.loudness.len();
        let from = n * 2 / 3;
        let smooth = |i: usize| {
            let window = &open.loudness[i.saturating_sub(1)..(i + 2).min(n)];
            window.iter().sum::<f32>() / window.len() as f32
        };
        let at = (from..n - 1).min_by(|a, b| smooth(*a).total_cmp(&smooth(*b))).unwrap_or(from) + 1;
        self.split(at, SegmentEnd::MaxLength, events);
    }

    /// Finishes the open line after `at` frames. The others, at least one, open the next line. After a
    /// pause they are silent and wait for its first word.
    fn split(&mut self, at: usize, end: SegmentEnd, events: &mut Vec<SegmentEvent>) {
        let Some(mut open) = self.open.take() else { return };
        let speech_start_ms = self.offset_ms + frame_ms(open.speech_start());
        let speech_end_ms = self.offset_ms + frame_ms(open.speech_end(at));
        let rest_samples = open.samples.split_off(at * FRAME_LEN);
        let rest_loudness = open.loudness.split_off(at);
        let rest_speech = open.speech.split_off(at);
        let start_ms = self.offset_ms + frame_ms(open.first_frame);
        events.push(SegmentEvent::Finished {
            index: open.index,
            start_ms,
            speech_start_ms,
            speech_end_ms,
            end_ms: start_ms + (open.samples.len() * 1000 / SPEECH_RATE as usize) as i64,
            samples: open.samples,
            end,
        });
        if end == SegmentEnd::Pause {
            self.pre_roll.extend(rest_samples.as_chunks::<FRAME_LEN>().0.iter().map(|frame| frame.to_vec()));
            return;
        }
        let count = rest_loudness.len() as u32;
        self.open = Some(Open {
            index: self.next_index,
            first_frame: open.first_frame + at as u64,
            samples: rest_samples,
            loudness: rest_loudness,
            speech: rest_speech,
            // The remainder is part of running speech, so it must not be thrown away as noise.
            speech_frames: count.saturating_sub(open.silent_frames).max(1),
            silent_frames: open.silent_frames.min(count),
            frames_since_preview: 0,
            taken: open.taken.saturating_sub(at * FRAME_LEN),
            announced: true,
        });
        self.next_index += 1;
    }
}

fn needed_pause(config: &SegmenterConfig, age: u32) -> u32 {
    let progress = (age as f32 / frames(config.long_ms) as f32).min(1.0);
    let ms = config.pause_ms as f32 + (config.short_pause_ms as f32 - config.pause_ms as f32) * progress;
    frames(ms as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each entry is (speech, milliseconds, loudness).
    fn run(mode: LatencyMode, script: &[(bool, u32, f32)]) -> Vec<SegmentEvent> {
        let mut s = Segmenter::new(SegmenterConfig::for_mode(mode));
        let mut events = vec![];
        for (speech, ms, level) in script {
            for _ in 0..frames(*ms) {
                s.push(&[*level; FRAME_LEN], *speech, &mut events);
            }
        }
        s.flush(&mut events);
        events
    }

    /// A voice goes up and down all the time. A quiet moment of 32 ms ends each 256 ms.
    fn voice(ms: u32) -> impl Iterator<Item = (bool, u32, f32)> {
        (0..ms / 256).flat_map(|_| [(true, 224, 0.2), (true, 32, 0.05)])
    }

    fn finished(events: &[SegmentEvent]) -> Vec<(i64, i64, SegmentEnd)> {
        events
            .iter()
            .filter_map(|e| match e {
                SegmentEvent::Finished { start_ms, end_ms, end, samples, .. } => {
                    assert_eq!(samples.len() as i64 * 1000 / SPEECH_RATE as i64, end_ms - start_ms);
                    Some((*start_ms, *end_ms, *end))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn silence_produces_nothing() {
        assert!(run(LatencyMode::Balanced, &[(false, 30_000, 0.0)]).is_empty());
    }

    #[test]
    fn a_pause_separates_two_lines_with_correct_times() {
        let lines = finished(&run(
            LatencyMode::Balanced,
            &[(false, 1000, 0.0), (true, 2000, 0.1), (false, 1000, 0.0), (true, 1500, 0.1), (false, 1000, 0.0)],
        ));
        assert_eq!(lines.len(), 2);
        // Starts one pre-roll before the speech, ends shortly after it.
        assert!((700..=1000).contains(&lines[0].0), "{lines:?}");
        assert!((3000..=3250).contains(&lines[0].1), "{lines:?}");
        assert!((3700..=4100).contains(&lines[1].0), "{lines:?}");
        assert!(lines[1].0 >= lines[0].1, "lines overlap: {lines:?}");
    }

    #[test]
    fn a_short_breath_does_not_split_a_short_line() {
        let lines = finished(&run(
            LatencyMode::Balanced,
            &[(true, 1200, 0.1), (false, 200, 0.0), (true, 1200, 0.1), (false, 900, 0.0)],
        ));
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn noise_bursts_are_ignored() {
        assert!(finished(&run(LatencyMode::Balanced, &[(true, 60, 0.3), (false, 900, 0.0)])).is_empty());
    }

    #[test]
    fn nonstop_speech_is_cut_at_its_quietest_moment_without_losing_audio() {
        let events = run(LatencyMode::Balanced, &[(true, 6000, 0.2), (true, 64, 0.15), (true, 12_000, 0.2)]);
        let lines = finished(&events);
        assert!(lines.len() >= 2);
        assert_eq!(lines[0].2, SegmentEnd::MaxLength);
        assert!((5950..=6150).contains(&lines[0].1), "cut at {}", lines[0].1);
        for pair in lines.windows(2) {
            assert_eq!(pair[0].1, pair[1].0, "gap or overlap between cuts");
        }
        assert!(lines.iter().all(|l| l.1 - l.0 <= 7_100));
    }

    #[test]
    fn a_dip_between_two_words_ends_a_line_of_some_age() {
        let dip = (true, 160, 0.01);
        let words = |ms| (true, ms, 0.2);
        let events =
            run(LatencyMode::Balanced, &[words(1_760), dip, words(1_760), dip, words(2_016), (false, 1_000, 0.0)]);
        let lines = finished(&events);
        // The line is too young for the first dip. The cut lies in the middle of the second one.
        assert_eq!(lines[0], (0, 3_776, SegmentEnd::Dip));
        assert_eq!((lines[1].0, lines[1].2), (3_776, SegmentEnd::Pause), "nothing is lost, and the speaker pauses");
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn a_line_waits_less_for_a_deep_dip_the_older_it_is() {
        let end_of_line = |ms| {
            // Quieter than the voice, but not silent.
            let script: Vec<_> = voice(ms).chain([(true, 160, 0.08)]).chain(voice(12_032)).collect();
            finished(&run(LatencyMode::Balanced, &script))[0]
        };
        assert_eq!(end_of_line(6_144), (0, 6_176, SegmentEnd::Dip));
        assert_eq!(end_of_line(3_584).2, SegmentEnd::MaxLength);
    }

    #[test]
    fn a_short_gap_inside_a_word_is_no_dip() {
        let word = [(true, 128, 0.2), (true, 96, 0.0), (true, 128, 0.2)];
        let events = run(LatencyMode::Balanced, &voice(4_096).chain(word).collect::<Vec<_>>());
        assert_eq!(finished(&events), [(0, 4_448, SegmentEnd::Flush)]);
    }

    #[test]
    fn a_cut_line_always_hears_whether_it_continues() {
        // The quietest moment is right before the end, so nearly nothing is left after the cut.
        let events = run(LatencyMode::Balanced, &[(true, 6_900, 0.2), (true, 40, 0.01), (false, 1_000, 0.0)]);
        assert_eq!(finished(&events).len(), 1);
        assert!(matches!(events.last(), Some(SegmentEvent::Discarded { index: 1 })));
    }

    #[test]
    fn previews_grow_and_share_the_index_of_the_final_line() {
        let events = run(LatencyMode::LowLatency, &[(true, 1700, 0.1), (false, 600, 0.0)]);
        let mut last = 0;
        let mut previews = 0;
        for e in &events {
            if let SegmentEvent::Preview { index, samples, .. } = e {
                assert_eq!(*index, 0);
                assert!(samples.len() > last);
                (last, previews) = (samples.len(), previews + 1);
            }
        }
        assert!(previews >= 3, "{previews} previews");
        assert!(matches!(events.last(), Some(SegmentEvent::Finished { index: 0, .. })));
    }

    /// Number of the line, moment of the last word, and whether the line may be complete.
    fn ends_of_speech(events: &[SegmentEvent]) -> Vec<(u64, i64, bool)> {
        let ends = events.iter().filter_map(|e| match e {
            SegmentEvent::Preview { index, speech_end_ms, settled, .. } => Some((*index, *speech_end_ms, *settled)),
            SegmentEvent::Finished { index, speech_end_ms, .. } => Some((*index, *speech_end_ms, true)),
            SegmentEvent::Discarded { .. } => None,
        });
        ends.collect()
    }

    #[test]
    fn a_pause_is_announced_before_it_ends_the_line() {
        let events = run(LatencyMode::Balanced, &[(true, 640, 0.1), (false, 1000, 0.0)]);
        assert_eq!(ends_of_speech(&events), [(0, 640, true), (0, 640, true)]);
        let [SegmentEvent::Preview { samples, .. }, SegmentEvent::Finished { samples: all, .. }] = &events[..] else {
            panic!("{events:?}")
        };
        assert!(samples.len() <= all.len() && all.len() - samples.len() <= FRAME_LEN * 2);
    }

    #[test]
    fn more_words_after_a_pause_move_the_end_of_speech() {
        let script = [(true, 640, 0.1), (false, 128, 0.0), (true, 320, 0.1), (false, 1000, 0.0)];
        let events = run(LatencyMode::Balanced, &script);
        assert_eq!(ends_of_speech(&events), [(0, 640, true), (0, 1088, true), (0, 1088, true)]);
    }

    #[test]
    fn a_line_that_ends_at_a_dip_ends_with_the_same_word_as_its_last_preview() {
        let words: Vec<_> = voice(3_840).chain([(true, 224, 0.2), (false, 160, 0.0)]).chain(voice(1_024)).collect();
        let events = run(LatencyMode::Balanced, &words);
        let lines = finished(&events);
        assert_eq!((lines[0].1, lines[0].2), (lines[1].0, SegmentEnd::Pause), "the silence is not lost");
        let ends = ends_of_speech(&events);
        let last = ends.iter().rposition(|end| end.0 == 0).unwrap();
        assert_eq!(ends[last - 1..=last], [(0, 4_064, true), (0, 4_064, true)], "{ends:?}");
    }

    #[test]
    fn nothing_follows_a_line_of_some_age_when_the_speaker_pauses() {
        let mut s = Segmenter::new(SegmenterConfig::for_mode(LatencyMode::Balanced));
        let mut events = vec![];
        let mut hear = |speech: bool, ms: u32, level: f32| {
            (0..frames(ms)).for_each(|_| s.push(&[level; FRAME_LEN], speech, &mut events));
            s.is_open()
        };
        voice(4_096).for_each(|(speech, ms, level)| assert!(hear(speech, ms, level)));
        // Long before the pause that a young line needs.
        assert!(!hear(false, 160, 0.0));
        assert!(!hear(false, 640, 0.0));
        assert!(hear(true, 640, 0.2));
        s.flush(&mut events);
        assert_eq!(finished(&events).len(), 2);
        assert!(!events.iter().any(|event| matches!(event, SegmentEvent::Discarded { .. })), "{events:?}");
        let starts_of_speech = events.iter().filter_map(|event| match event {
            SegmentEvent::Finished { speech_start_ms, .. } => Some(*speech_start_ms),
            _ => None,
        });
        assert_eq!(starts_of_speech.collect::<Vec<_>>(), [0, 4_096 + 800]);
    }

    #[test]
    fn fresh_sound_is_returned_once_and_without_gaps() {
        let mut s = Segmenter::new(SegmenterConfig::for_mode(LatencyMode::Balanced));
        let (mut events, mut taken) = (vec![], vec![]);
        for i in 0..frames(9_000) {
            // Every frame has a value of its own. The third one is the first with speech.
            s.push(&[i as f32; FRAME_LEN], i > 2, &mut events);
            if let Some(fresh) = s.fresh() {
                assert_eq!(fresh.speech_end_ms, frame_ms(i as u64 + 1), "somebody speaks all the time");
                taken.push((fresh.index, fresh.start_ms, fresh.samples[0], fresh.samples.len()));
            }
        }
        assert_eq!(taken[0], (0, 0, 0.0, 4 * FRAME_LEN), "the sound before the first word belongs to the line");
        assert!(taken[1..].iter().enumerate().all(|(i, t)| (t.1, t.2) == (frame_ms(i as u64 + 4), i as f32 + 4.0)));
        assert_eq!(taken.last().unwrap().0, 1, "the line is cut because it is too long");
        assert_eq!(finished(&events).len(), 1);
    }

    #[test]
    fn somebody_new_hears_the_open_line_from_its_beginning() {
        let mut s = Segmenter::new(SegmenterConfig::for_mode(LatencyMode::Balanced));
        let mut hear = |level: f32| {
            s.push(&[level; FRAME_LEN], true, &mut vec![]);
            s.repeat();
            s.fresh().map(|fresh| (fresh.start_ms, fresh.samples.len()))
        };
        assert_eq!(hear(0.1), Some((0, FRAME_LEN)));
        assert_eq!(hear(0.1), Some((0, 2 * FRAME_LEN)));
    }

    #[test]
    fn fresh_sound_and_the_preview_of_a_pause_agree_about_the_last_word() {
        let mut s = Segmenter::new(SegmenterConfig::for_mode(LatencyMode::Balanced));
        let (mut events, mut ends) = (vec![], vec![]);
        for i in 0..frames(960) {
            s.push(&[0.1; FRAME_LEN], i < frames(640), &mut events);
            ends.extend(s.fresh().map(|fresh| fresh.speech_end_ms));
        }
        assert_eq!(ends_of_speech(&events), [(0, 640, true)]);
        assert_eq!(ends.iter().filter(|end| **end == 640).count() as u32, frames(960) - frames(640) + 1);
    }

    #[test]
    fn numbers_are_never_used_twice() {
        let mut s = Segmenter::new(SegmenterConfig::for_mode(LatencyMode::Balanced));
        let speak = |s: &mut Segmenter| {
            let mut events = vec![];
            (0..frames(320)).for_each(|_| s.push(&[0.1; FRAME_LEN], true, &mut events));
            s.flush(&mut events);
            ends_of_speech(&events)[0].0
        };
        assert_eq!((speak(&mut s), s.next_index()), (0, 1));
        s.count_from(5);
        assert_eq!((speak(&mut s), s.next_index()), (5, 6));
        s.count_from(3);
        assert_eq!(speak(&mut s), 6, "the count never goes back");
    }

    #[test]
    fn a_line_with_fresh_sound_always_hears_how_it_ends() {
        let mut s = Segmenter::new(SegmenterConfig::for_live(LatencyMode::Balanced));
        let mut events = vec![];
        for i in 0..frames(1_000) {
            s.push(&[0.3; FRAME_LEN], i < 2, &mut events);
            s.fresh();
        }
        assert_eq!(events, [SegmentEvent::Discarded { index: 0 }]);
    }

    #[test]
    fn a_line_can_be_thrown_away() {
        let mut s = Segmenter::new(SegmenterConfig::for_mode(LatencyMode::Balanced));
        // Only the second line is long enough for a preview.
        for (ms, expected) in [(640, vec![]), (1_600, vec![SegmentEvent::Discarded { index: 1 }])] {
            let mut events = vec![];
            (0..frames(ms)).for_each(|_| s.push(&[0.1; FRAME_LEN], true, &mut events));
            events.clear();
            s.discard(&mut events);
            s.flush(&mut events);
            assert_eq!(events, expected);
        }
    }

    #[test]
    fn faster_modes_finish_earlier() {
        let wait = |mode| needed_pause(&SegmenterConfig::for_mode(mode), 30);
        assert!(wait(LatencyMode::LowLatency) < wait(LatencyMode::Balanced));
        assert!(wait(LatencyMode::Balanced) < wait(LatencyMode::Accuracy));
    }

    #[test]
    fn a_gap_in_capture_moves_the_clock() {
        let mut s = Segmenter::new(SegmenterConfig::for_mode(LatencyMode::Balanced));
        let mut events = vec![];
        (0..frames(1000)).for_each(|_| s.push(&[0.0; FRAME_LEN], false, &mut events));
        s.skip_to(60_000);
        assert_eq!(s.now_ms(), 60_000);
        s.skip_to(10); // time never runs backwards
        assert_eq!(s.now_ms(), 60_000);
        (0..frames(1000)).for_each(|_| s.push(&[0.1; FRAME_LEN], true, &mut events));
        s.flush(&mut events);
        assert!(finished(&events)[0].0 >= 60_000);
    }
}
