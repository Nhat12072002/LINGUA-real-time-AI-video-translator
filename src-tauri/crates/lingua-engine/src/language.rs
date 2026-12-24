//! Finds out which language is spoken and keeps the answer steady.
//!
//! The language is guessed per line. A short "Oh!" may be read as any language,
//! and one wrong guess ruins both the text and its translation. So a guess counts only
//! when somebody is sure of it. Everything else belongs to the language before.

use crate::detect::detect;
use lingua_types::LanguageGuess;

/// Lines shorter than this say too little about their language.
const SHORT_LINE_MS: i64 = 1_600;
/// A line this long is believed at once.
const LONG_LINE_MS: i64 = 4_000;
/// So many long lines in a row without a certain language are no accident.
const LOST: u32 = 3;
/// Characters of doubtful lines that are judged together. That is one long sentence.
const EVIDENCE: usize = 160;

#[derive(Debug, Default)]
pub struct LanguageTracker {
    current: Option<String>,
    /// Only a short line has told the language so far, and the next long one knows better.
    is_first_guess: bool,
    /// A different language that was heard, waiting for confirmation.
    candidate: Option<String>,
    /// The end of the dialogue, as long as its language is in doubt.
    doubtful: String,
    /// The recogniser was not sure about so many long lines in a row.
    unsure: u32,
}

impl LanguageTracker {
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Language to request for a line of this length. `None` means detect it.
    pub fn hint(&self, duration_ms: i64) -> Option<String> {
        (duration_ms < SHORT_LINE_MS).then(|| self.current.clone()).flatten()
    }

    /// The recogniser hears a language that it probably does not know. True for one line in a row of them.
    pub fn is_lost(&self) -> bool {
        self.unsure == LOST
    }

    /// Takes note of one line and returns the language to use for it. `heard` is what the recogniser
    /// says about its language. Without a word from there, the text has to tell.
    pub fn observe(&mut self, heard: Option<&LanguageGuess>, text: &str, duration_ms: i64) -> Option<String> {
        // A short line was requested in the known language. The recogniser only repeats it then.
        let told = self.hint(duration_ms);
        match heard {
            Some(guess) if guess.is_certain() => self.unsure = 0,
            Some(_) if duration_ms >= SHORT_LINE_MS => self.unsure += 1,
            _ => {}
        }
        let heard = certain(heard).filter(|code| told.as_ref() != Some(code)).map(|code| with_script(code, text));
        let Some(code) = heard.or_else(|| self.read(text)) else { return self.current.clone() };
        self.doubtful.clear();
        let is_short = duration_ms < SHORT_LINE_MS;
        let same = |known: &Option<String>| known.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(&code));
        if same(&self.current) {
            self.candidate = None;
            self.is_first_guess &= is_short;
            return self.current.clone();
        }
        let is_new = self.current.is_none() || self.is_first_guess && !is_short;
        // A film can have one line in another language, and the next one is in the old one again.
        if is_new || same(&self.candidate) || duration_ms >= LONG_LINE_MS {
            self.is_first_guess = self.current.is_none() && is_short;
            self.current = Some(code.clone());
            self.candidate = None;
        } else {
            self.candidate = Some(code.clone());
        }
        Some(code)
    }

    /// The language of a text, or of the last lines together when each of them says too little.
    fn read(&mut self, text: &str) -> Option<String> {
        let known = self.current.as_deref();
        if let Some(code) = detect(text, known) {
            return Some(code.to_owned());
        }
        if !text.chars().any(char::is_alphabetic) {
            return None;
        }
        self.doubtful.push(' ');
        self.doubtful.push_str(text);
        if let Some((start, _)) = self.doubtful.char_indices().rev().nth(EVIDENCE) {
            self.doubtful.drain(..start);
        }
        detect(&self.doubtful, known).map(str::to_owned)
    }
}

/// Recognisers do not tell the kinds of Chinese apart, but their signs do.
fn with_script(code: String, text: &str) -> String {
    let is_chinese = |code: &str| code.starts_with("zh") || code == "yue";
    let written = detect(text, None).filter(|written| is_chinese(&code) && is_chinese(written));
    written.map_or(code, str::to_owned)
}

/// The language of a guess that the recogniser is sure of.
pub fn certain(guess: Option<&LanguageGuess>) -> Option<String> {
    guess.filter(|guess| guess.is_certain()).map(|guess| guess.code.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guess(code: &str, confidence: Option<f32>) -> LanguageGuess {
        LanguageGuess { code: code.into(), confidence }
    }

    /// A tracker that has heard a whole sentence in this language.
    fn knows(code: &str) -> LanguageTracker {
        let mut t = LanguageTracker::default();
        assert_eq!(t.observe(Some(&guess(code, None)), "", 3_000).as_deref(), Some(code));
        t
    }

    #[test]
    fn short_lines_use_the_known_language() {
        assert_eq!(LanguageTracker::default().hint(500), None);
        let t = knows("en");
        assert_eq!(t.hint(500).as_deref(), Some("en"));
        assert_eq!(t.hint(5_000), None, "a long line may reveal a new language");
    }

    #[test]
    fn a_doubtful_guess_changes_nothing() {
        let mut t = LanguageTracker::default();
        assert_eq!(t.observe(Some(&guess("da", Some(0.2))), "Hello.", 1_000), None);
        assert_eq!((t.current(), t.hint(1_000)), (None, None), "nobody knows yet");

        let mut t = knows("en");
        for text in ["Oh!", "Okay.", "Good morning.", "Excuse me.", "Sokolov!"] {
            for duration_ms in [1_000, 2_000, 5_000] {
                assert_eq!(t.observe(None, text, duration_ms).as_deref(), Some("en"), "{text}");
            }
        }
        assert_eq!(t.current(), Some("en"));
    }

    #[test]
    fn several_short_lines_tell_together() {
        let mut t = LanguageTracker::default();
        assert_eq!(t.observe(None, "Sorry.", 1_000), None);
        assert_eq!(t.observe(None, "Hey, Mike!", 1_000).as_deref(), Some("en"));
        assert!(t.doubtful.is_empty());
        // The buffer does not grow for ever, and it is cut between characters.
        for _ in 0..99 {
            t.observe(None, "Ừ.", 1_000);
        }
        assert!(t.doubtful.chars().count() <= EVIDENCE + 1, "{}", t.doubtful);
    }

    #[test]
    fn one_line_in_another_language_does_not_switch() {
        let mut t = knows("en");
        assert_eq!(t.observe(Some(&guess("cy", None)), "", 2_000).as_deref(), Some("cy"), "the line itself is Welsh");
        assert_eq!(t.current(), Some("en"));
        t.observe(Some(&guess("en", None)), "", 2_000);
        t.observe(Some(&guess("cy", None)), "", 2_000);
        assert_eq!(t.current(), Some("en"), "the first odd line was forgotten");
    }

    #[test]
    fn a_real_change_is_followed() {
        let switch = |g: LanguageGuess, ms, times| {
            let mut t = knows("en");
            (0..times).for_each(|_| {
                t.observe(Some(&g), "", ms);
            });
            t.current().map(str::to_owned)
        };
        assert_eq!(switch(guess("ko", None), 2_000, 2).as_deref(), Some("ko"));
        assert_eq!(switch(guess("ko", Some(0.97)), 6_000, 1).as_deref(), Some("ko"));
        assert_eq!(switch(guess("ko", Some(0.4)), 6_000, 9).as_deref(), Some("en"));
    }

    #[test]
    fn a_long_line_corrects_the_first_guess() {
        let sure = |code| guess(code, Some(0.95));
        let mut t = LanguageTracker::default();
        // "Enough." Somebody has said something in Polish that sounds like this.
        assert_eq!(t.observe(Some(&sure("en")), "Enough.", 1_000).as_deref(), Some("en"));
        assert_eq!(t.observe(Some(&sure("pl")), "", 2_500).as_deref(), Some("pl"));
        assert_eq!(t.current(), Some("pl"));
        t.observe(Some(&sure("en")), "", 2_500);
        assert_eq!(t.current(), Some("pl"), "from now on it takes more than one line");

        let mut t = LanguageTracker::default();
        for (code, duration_ms) in [("en", 1_000), ("en", 2_000), ("pl", 2_000)] {
            t.observe(Some(&sure(code)), "", duration_ms);
        }
        assert_eq!(t.current(), Some("en"), "the first guess was confirmed");
    }

    #[test]
    fn a_language_that_the_recogniser_does_not_know_is_noticed() {
        // The recogniser knows no Thai and hears something between Vietnamese, Chinese and Japanese.
        let mut t = LanguageTracker::default();
        let mut lost = |guesses: &[(f32, i64)]| {
            let hear = |(confidence, duration_ms): &(f32, i64)| {
                t.observe(Some(&guess("vi", Some(*confidence))), "", *duration_ms);
                t.is_lost()
            };
            guesses.iter().map(hear).collect::<Vec<_>>()
        };
        assert_eq!(lost(&[(0.3, 3_000), (0.5, 2_000), (0.4, 4_000), (0.2, 3_000)]), [false, false, true, false]);
        assert_eq!(lost(&[(0.99, 3_000), (0.3, 3_000), (0.3, 900), (0.3, 900), (0.3, 3_000)]), [false; 5]);
    }

    #[test]
    fn the_signs_tell_the_kind_of_chinese() {
        let chinese = guess("zh-Hans", Some(0.99));
        for (text, want) in [
            ("今天天气真好，我们去公园吧。", "zh-Hans"),
            ("你們這個時候還在說話嗎？", "zh-Hant"),
            ("佢哋喺邊度呀？", "yue"),
            ("OK", "zh-Hans"),
        ] {
            let mut t = LanguageTracker::default();
            assert_eq!(t.observe(Some(&chinese), text, 2_000).as_deref(), Some(want), "{text}");
        }
    }

    #[test]
    fn a_recogniser_that_repeats_the_question_tells_nothing() {
        let mut t = knows("en");
        // The short lines are requested in English, and so the recogniser reports English.
        for text in ["Je ne sais pas, je crois que oui.", "Et vous, qu'est-ce que vous en pensez?"] {
            t.observe(Some(&guess("en", None)), text, 1_500);
        }
        assert_eq!(t.current(), Some("fr"));
    }

    #[test]
    fn a_line_without_a_word_keeps_the_last_language() {
        let mut t = LanguageTracker::default();
        assert_eq!(t.observe(None, "1, 2, 3!", 2_000), None);
        let mut t = knows("ja");
        assert_eq!(t.observe(None, "", 2_000).as_deref(), Some("ja"));
    }
}
