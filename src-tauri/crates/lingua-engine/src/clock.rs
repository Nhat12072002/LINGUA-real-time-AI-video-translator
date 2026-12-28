use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

/// Time since the start of a session, on the clock of the captured audio.
///
/// Missing audio is replaced by silence, and very long gaps are skipped, so this clock keeps up with
/// real time. Between two pieces of audio it continues on its own.
#[derive(Debug)]
pub struct Clock(Mutex<State>);

#[derive(Debug)]
struct State {
    /// Moment that counts as zero. `None` until the first audio arrived.
    zero: Option<Instant>,
    heard_ms: i64,
    heard_at: Instant,
}

impl Default for Clock {
    fn default() -> Self {
        Self(Mutex::new(State { zero: None, heard_ms: 0, heard_at: Instant::now() }))
    }
}

impl Clock {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reports how much audio was processed so far.
    pub fn heard(&self, audio_ms: i64) {
        let mut state = self.state();
        let now = Instant::now();
        state.zero.get_or_insert(now);
        (state.heard_ms, state.heard_at) = (audio_ms, now);
    }

    pub fn now_ms(&self) -> i64 {
        let state = self.state();
        let Some(zero) = state.zero else { return 0 };
        // The second value is ahead when audio waits because the computer is busy.
        let by_audio = state.heard_ms + state.heard_at.elapsed().as_millis() as i64;
        by_audio.max(zero.elapsed().as_millis() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn follows_the_audio_and_continues_without_it() {
        let clock = Clock::default();
        assert_eq!(clock.now_ms(), 0);
        clock.heard(5_000);
        assert!((5_000..5_050).contains(&clock.now_ms()));
        std::thread::sleep(Duration::from_millis(60));
        assert!(clock.now_ms() >= 5_060);
    }

    #[test]
    fn late_audio_does_not_turn_the_clock_back() {
        let clock = Clock::default();
        clock.heard(0);
        std::thread::sleep(Duration::from_millis(80));
        clock.heard(10);
        assert!(clock.now_ms() >= 80);
    }
}
