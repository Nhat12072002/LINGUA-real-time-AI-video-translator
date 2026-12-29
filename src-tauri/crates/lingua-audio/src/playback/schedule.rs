//! Decides which translated line is spoken next, when, and how fast.
//!
//! Pure logic. Time is passed in, so every rule is unit tested.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScheduleConfig {
    /// Silence between two lines.
    pub pause_ms: u32,
    /// Extra wait after the end of the original line.
    pub delay_ms: u32,
    /// A line that would start later than this after its original is dropped.
    pub max_lag_ms: u32,
    pub catch_up: bool,
}

/// Hearing, translating and speaking take about this long. A voice that starts later has fallen behind.
const RELAXED_LAG_MS: f32 = 1_500.0;
/// Lag at which the voice speaks at full catch-up speed.
const URGENT_LAG_MS: f32 = 5_000.0;
/// Faster than this sounds rushed.
const MAX_CATCH_UP: f32 = 1.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Voice {
    Generating,
    Ready,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    /// Session time at which the original line ended.
    original_end_ms: i64,
    voice: Voice,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Decision {
    Play {
        sequence: i64,
        speed: f32,
    },
    /// Too late to be useful.
    Drop {
        sequence: i64,
    },
}

pub struct Scheduler {
    config: ScheduleConfig,
    waiting: BTreeMap<i64, Entry>,
    /// Highest line that was started or dropped. Earlier lines never follow it.
    passed: i64,
    playing: bool,
    paused: bool,
    /// Session time from which the next line may start.
    free_at_ms: i64,
}

impl Scheduler {
    pub fn new(config: ScheduleConfig) -> Self {
        Self { config, waiting: BTreeMap::new(), passed: i64::MIN, playing: false, paused: false, free_at_ms: i64::MIN }
    }

    pub fn set_config(&mut self, config: ScheduleConfig) {
        self.config = config;
    }

    /// While paused, no line starts. Lines still get too late.
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Announces a line whose voice is being generated. Later lines wait for it.
    /// Returns false when the dialogue has already moved past this line.
    pub fn expect(&mut self, sequence: i64, original_end_ms: i64) -> bool {
        if sequence <= self.passed {
            return false;
        }
        self.waiting.entry(sequence).or_insert(Entry { original_end_ms, voice: Voice::Generating });
        true
    }

    /// The first audio of the line is available.
    pub fn ready(&mut self, sequence: i64) {
        if let Some(e) = self.waiting.get_mut(&sequence) {
            e.voice = Voice::Ready;
        }
    }

    /// The voice of the line is generated again, because the line says something else now.
    pub fn renew(&mut self, sequence: i64) {
        if let Some(e) = self.waiting.get_mut(&sequence) {
            e.voice = Voice::Generating;
        }
    }

    /// The voice could not be generated or was cancelled.
    pub fn remove(&mut self, sequence: i64) {
        self.waiting.remove(&sequence);
    }

    pub fn finished(&mut self, now_ms: i64) {
        self.playing = false;
        self.free_at_ms = now_ms + self.config.pause_ms as i64;
    }

    /// Forgets everything that has not started. Returns the dropped lines.
    pub fn clear(&mut self) -> Vec<i64> {
        std::mem::take(&mut self.waiting).into_keys().collect()
    }

    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Call again after every returned decision until it gives `None`.
    pub fn next(&mut self, now_ms: i64) -> Option<Decision> {
        let (&sequence, &entry) = self.waiting.first_key_value()?;
        let lag = now_ms - entry.original_end_ms;
        // Also applies while another line plays or generation hangs, so nothing piles up.
        if lag > self.config.max_lag_ms as i64 {
            self.waiting.remove(&sequence);
            self.passed = self.passed.max(sequence);
            return Some(Decision::Drop { sequence });
        }
        let early = now_ms < self.free_at_ms || lag < self.config.delay_ms as i64;
        if self.playing || self.paused || early || entry.voice == Voice::Generating {
            return None;
        }
        self.waiting.remove(&sequence);
        self.passed = sequence;
        self.playing = true;
        Some(Decision::Play { sequence, speed: self.speed_for(lag) })
    }

    /// How fast the line that is being spoken should go on. When the next one is ready, it can only wait for
    /// the end of this one, so the voice hurries before that line is late.
    pub fn speed_for_the_rest(&self, now_ms: i64) -> f32 {
        let next = self.waiting.values().next().filter(|line| line.voice == Voice::Ready);
        next.map_or(1.0, |line| self.speed_for(now_ms - line.original_end_ms + RELAXED_LAG_MS as i64))
    }

    /// Speed that lets a voice recover from the given lag.
    pub fn speed_for(&self, lag_ms: i64) -> f32 {
        if !self.config.catch_up {
            return 1.0;
        }
        let lag = lag_ms as f32 - self.config.delay_ms as f32;
        let urgency = ((lag - RELAXED_LAG_MS) / (URGENT_LAG_MS - RELAXED_LAG_MS)).clamp(0.0, 1.0);
        1.0 + (MAX_CATCH_UP - 1.0) * urgency
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheduler() -> Scheduler {
        Scheduler::new(ScheduleConfig { pause_ms: 100, delay_ms: 0, max_lag_ms: 12_000, catch_up: true })
    }

    fn add(s: &mut Scheduler, sequence: i64, end: i64) {
        assert!(s.expect(sequence, end));
        s.ready(sequence);
    }

    fn played(d: Option<Decision>) -> i64 {
        match d {
            Some(Decision::Play { sequence, .. }) => sequence,
            other => panic!("expected a line to play, got {other:?}"),
        }
    }

    #[test]
    fn lines_never_overlap_and_keep_a_pause() {
        let mut s = scheduler();
        add(&mut s, 1, 0);
        add(&mut s, 2, 500);
        assert_eq!(played(s.next(1000)), 1);
        assert_eq!(s.next(1500), None);
        s.finished(2000);
        assert_eq!(s.next(2050), None);
        assert_eq!(played(s.next(2100)), 2);
    }

    #[test]
    fn a_later_line_waits_for_an_earlier_one_that_is_still_generated() {
        let mut s = scheduler();
        s.expect(1, 0);
        add(&mut s, 2, 500);
        assert_eq!(s.next(1000), None);
        s.ready(1);
        assert_eq!(played(s.next(1200)), 1);
        s.finished(1500);
        assert_eq!(played(s.next(1700)), 2);
    }

    #[test]
    fn a_line_that_says_something_else_waits_for_its_new_voice() {
        let mut s = scheduler();
        add(&mut s, 1, 0);
        s.renew(1);
        assert_eq!(s.next(1000), None);
        s.ready(1);
        assert_eq!(played(s.next(1200)), 1);
        s.renew(1);
        assert_eq!(s.waiting(), 0, "a line that is being spoken does not come back");
    }

    #[test]
    fn a_failed_voice_does_not_block_the_dialogue() {
        let mut s = scheduler();
        s.expect(1, 0);
        add(&mut s, 2, 500);
        s.remove(1);
        assert_eq!(played(s.next(1000)), 2);
    }

    #[test]
    fn late_lines_are_dropped_and_never_come_back() {
        let mut s = scheduler();
        s.expect(1, 0); // generation hangs
        add(&mut s, 2, 11_000);
        assert_eq!(s.next(12_001), Some(Decision::Drop { sequence: 1 }));
        assert_eq!(played(s.next(12_001)), 2);
        assert!(!s.expect(1, 0), "a stale line was accepted again");
    }

    #[test]
    fn backlog_is_dropped_even_while_a_line_plays() {
        let mut s = scheduler();
        (1..=3).for_each(|n| add(&mut s, n, 0));
        assert_eq!(played(s.next(100)), 1);
        assert_eq!(s.next(12_500), Some(Decision::Drop { sequence: 2 }));
        assert_eq!(s.next(12_500), Some(Decision::Drop { sequence: 3 }));
        assert_eq!(s.next(12_500), None);
    }

    #[test]
    fn hurries_only_when_behind() {
        let mut s = scheduler();
        assert_eq!(s.speed_for(1_500), 1.0);
        let medium = s.speed_for(3_000);
        assert!(medium > 1.05 && medium < MAX_CATCH_UP);
        assert_eq!(s.speed_for(60_000), MAX_CATCH_UP);
        s.config.catch_up = false;
        assert_eq!(s.speed_for(60_000), 1.0);
    }

    #[test]
    fn a_line_hurries_when_the_next_one_waits_for_it() {
        let mut s = scheduler();
        add(&mut s, 1, 0);
        assert_eq!(played(s.next(500)), 1);
        assert_eq!(s.speed_for_the_rest(9_000), 1.0, "nobody waits");
        s.expect(2, 3_000);
        assert_eq!(s.speed_for_the_rest(4_000), 1.0, "the next voice is not there yet");
        s.ready(2);
        let soon = s.speed_for_the_rest(4_000);
        assert!(soon > 1.05 && soon < MAX_CATCH_UP, "{soon}");
        assert_eq!(s.speed_for_the_rest(7_000), MAX_CATCH_UP);
        s.config.delay_ms = 4_000;
        assert_eq!(s.speed_for_the_rest(7_000), 1.0, "the user wants the next line at this time");
        s.config.catch_up = false;
        assert_eq!(s.speed_for_the_rest(20_000), 1.0);
    }

    #[test]
    fn the_sync_delay_is_respected_and_not_counted_as_lag() {
        let mut s = scheduler();
        s.config.delay_ms = 4_000;
        add(&mut s, 1, 1_000);
        assert_eq!(s.next(4_900), None);
        assert_eq!(s.next(5_000), Some(Decision::Play { sequence: 1, speed: 1.0 }));
    }

    #[test]
    fn nothing_starts_during_a_pause_and_late_lines_are_still_dropped() {
        let mut s = scheduler();
        add(&mut s, 1, 0);
        add(&mut s, 2, 11_000);
        s.pause(true);
        assert_eq!(s.next(1_000), None);
        assert_eq!(s.next(12_500), Some(Decision::Drop { sequence: 1 }));
        s.pause(false);
        assert_eq!(played(s.next(12_500)), 2);
    }

    #[test]
    fn clear_reports_what_was_dropped() {
        let mut s = scheduler();
        (1..=3).for_each(|n| add(&mut s, n, 0));
        assert_eq!(s.clear(), [1, 2, 3]);
        assert_eq!((s.waiting(), s.next(10)), (0, None));
    }
}
