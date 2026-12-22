//! Keeps automatic language detection steady.
//!
//! Recognisers guess the language per line. A short "Oh!" may be read as any
//! language, and one wrong guess ruins both the text and its translation.

use lingua_types::LanguageGuess;

/// Lines shorter than this say too little about their language.
const SHORT_LINE_MS: i64 = 1_600;
/// A line this long is believed at once.
const LONG_LINE_MS: i64 = 4_000;
const CERTAIN: f32 = 0.85;

#[derive(Debug, Default)]
pub struct LanguageTracker {
    current: Option<String>,
    /// A different language that was heard, waiting for confirmation.
    candidate: Option<String>,
}

impl LanguageTracker {
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Language to request for a line of this length. `None` means detect it.
    pub fn hint(&self, duration_ms: i64) -> Option<String> {
        (duration_ms < SHORT_LINE_MS).then(|| self.current.clone()).flatten()
    }

    /// Takes the guess for one line and returns the language to use for it.
    pub fn observe(&mut self, guess: Option<&LanguageGuess>, duration_ms: i64) -> Option<String> {
        let Some(guess) = guess else { return self.current.clone() };
        let same = |known: &Option<String>| known.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(&guess.code));
        if same(&self.current) {
            self.candidate = None;
            return self.current.clone();
        }
        let certain = guess.confidence.is_some_and(|c| c >= CERTAIN) && duration_ms >= SHORT_LINE_MS;
        if self.current.is_none() || same(&self.candidate) || certain || duration_ms >= LONG_LINE_MS {
            self.current = Some(guess.code.clone());
            self.candidate = None;
        } else {
            self.candidate = Some(guess.code.clone());
            // The text was recognised in that language, so translate it from there.
        }
        Some(guess.code.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guess(code: &str, confidence: Option<f32>) -> LanguageGuess {
        LanguageGuess { code: code.into(), confidence }
    }

    #[test]
    fn short_lines_use_the_known_language() {
        let mut t = LanguageTracker::default();
        assert_eq!(t.hint(500), None);
        t.observe(Some(&guess("en", None)), 2_000);
        assert_eq!(t.hint(500).as_deref(), Some("en"));
        assert_eq!(t.hint(5_000), None, "a long line may reveal a new language");
    }

    #[test]
    fn one_odd_guess_does_not_switch_the_language() {
        let mut t = LanguageTracker::default();
        t.observe(Some(&guess("en", None)), 3_000);
        assert_eq!(t.observe(Some(&guess("cy", Some(0.4))), 2_000).as_deref(), Some("cy"));
        assert_eq!(t.current(), Some("en"));
        t.observe(Some(&guess("en", None)), 2_000);
        t.observe(Some(&guess("cy", None)), 2_000);
        assert_eq!(t.current(), Some("en"), "the first odd guess was forgotten");
    }

    #[test]
    fn a_real_change_is_followed() {
        let switch = |g: LanguageGuess, ms, times| {
            let mut t = LanguageTracker::default();
            t.observe(Some(&guess("en", None)), 3_000);
            (0..times).for_each(|_| {
                t.observe(Some(&g), ms);
            });
            t.current().map(str::to_owned)
        };
        assert_eq!(switch(guess("ko", None), 2_000, 2).as_deref(), Some("ko"));
        assert_eq!(switch(guess("ko", Some(0.97)), 2_000, 1).as_deref(), Some("ko"));
        assert_eq!(switch(guess("ko", None), 6_000, 1).as_deref(), Some("ko"));
    }

    #[test]
    fn a_recogniser_without_detection_keeps_the_last_language() {
        let mut t = LanguageTracker::default();
        assert_eq!(t.observe(None, 2_000), None);
        t.observe(Some(&guess("ja", None)), 2_000);
        assert_eq!(t.observe(None, 2_000).as_deref(), Some("ja"));
    }
}
