//! Finds out which language is spoken and keeps the answer steady.
//!
//! The language is guessed per line. A short "Oh!" may be read as any language,
//! and one wrong guess ruins both the text and its translation.

use lingua_types::{LanguageGuess, is_dense_script};
use whatlang::{Detector, Lang};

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

/// Recognises the language of a text, for recognisers that do not report one.
///
/// Most scripts belong to one language. Only the shared ones need statistics.
pub fn detect(text: &str) -> Option<LanguageGuess> {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters == 0 {
        return None;
    }
    let share = |test: fn(char) -> bool| text.chars().filter(|c| test(*c)).count() as f32 / letters as f32;
    let certain = |code: &str| Some(LanguageGuess { code: code.into(), confidence: Some(1.0) });
    // Names and brands in Latin letters are common in every language, so a third is enough.
    if share(is_dense_script) > 0.3 {
        return certain(match () {
            _ if share(|c| matches!(c, '\u{3040}'..='\u{30FF}' | '\u{FF66}'..='\u{FF9D}')) > 0.05 => "ja",
            _ if share(|c| matches!(c, '\u{0E00}'..='\u{0E7F}')) > 0.3 => "th",
            _ if share(|c| matches!(c, '\u{0E80}'..='\u{0EFF}')) > 0.3 => "lo",
            _ if share(|c| matches!(c, '\u{1000}'..='\u{109F}')) > 0.3 => "my",
            _ if share(|c| matches!(c, '\u{1780}'..='\u{17FF}')) > 0.3 => "km",
            _ if text.chars().any(|c| CANTONESE.contains(c)) => "yue",
            _ if text.chars().any(|c| TRADITIONAL.contains(c)) => "zh-Hant",
            _ => "zh-Hans",
        });
    }
    if share(|c| matches!(c, '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}')) > 0.3 {
        return certain("ko");
    }
    let info = Detector::with_allowlist(STATISTICAL.iter().map(|(l, _)| *l).collect()).detect(text)?;
    let code = STATISTICAL.iter().find(|(l, _)| *l == info.lang())?.1;
    Some(LanguageGuess { code: code.into(), confidence: Some(info.confidence() as f32) })
}

/// Language of a text that leaves no doubt about it.
pub fn evident(text: &str) -> Option<String> {
    detect(text).filter(|guess| guess.confidence.is_some_and(|c| c >= CERTAIN)).map(|guess| guess.code)
}

/// Frequent characters that simplified Chinese writes differently.
const TRADITIONAL: &str =
    "這們個來時說國會對學過還後沒麼開發經點長見問現實間關無話動樣於種應將兩業電機義從當車頭給讓嗎誰請謝難歡愛聽買賣錢";
/// Characters that are written only in Cantonese.
const CANTONESE: &str = "嘅咗喺嚟哋冇嘢啲咁俾佢";

/// Languages that share their script with others.
const STATISTICAL: &[(Lang, &str)] = &[
    (Lang::Eng, "en"),
    (Lang::Vie, "vi"),
    (Lang::Fra, "fr"),
    (Lang::Deu, "de"),
    (Lang::Spa, "es"),
    (Lang::Por, "pt"),
    (Lang::Ita, "it"),
    (Lang::Ind, "id"),
    (Lang::Nld, "nl"),
    (Lang::Pol, "pl"),
    (Lang::Tur, "tr"),
    (Lang::Ces, "cs"),
    (Lang::Swe, "sv"),
    (Lang::Dan, "da"),
    (Lang::Fin, "fi"),
    (Lang::Nob, "no"),
    (Lang::Hun, "hu"),
    (Lang::Ron, "ro"),
    (Lang::Slk, "sk"),
    (Lang::Hrv, "hr"),
    (Lang::Lit, "lt"),
    (Lang::Lav, "lv"),
    (Lang::Est, "et"),
    (Lang::Slv, "sl"),
    (Lang::Tgl, "tl"),
    (Lang::Rus, "ru"),
    (Lang::Ukr, "uk"),
    (Lang::Bul, "bg"),
    (Lang::Srp, "sr"),
    (Lang::Ara, "ar"),
    (Lang::Pes, "fa"),
    (Lang::Urd, "ur"),
    (Lang::Hin, "hi"),
    (Lang::Ell, "el"),
    (Lang::Heb, "he"),
    (Lang::Ben, "bn"),
    (Lang::Tam, "ta"),
    (Lang::Tel, "te"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_language_of_dialogue() {
        for (text, want) in [
            ("Where have you been? I was looking for you.", "en"),
            ("Anh đã ở đâu vậy? Em tìm anh từ sáng.", "vi"),
            ("お母さん、Googleで調べたよ。", "ja"),
            ("오늘 회의는 몇 시에 시작하나요?", "ko"),
            ("今天天气真好，我们去公园吧。", "zh-Hans"),
            ("你們這個時候還在說話嗎？", "zh-Hant"),
            ("佢哋喺邊度呀？", "yue"),
            ("คุณอยู่ที่ไหน", "th"),
            ("Je ne sais pas ce que tu veux dire.", "fr"),
            ("Das Spiel beginnt um halb neun, also beeil dich!", "de"),
            ("¿Has visto mis llaves? Las dejé en la mesa.", "es"),
            ("Мы опоздали на поезд, придётся ждать до утра.", "ru"),
            ("Ми запізнилися на потяг, доведеться чекати до ранку.", "uk"),
            ("आज मौसम बहुत अच्छा है", "hi"),
            ("أين كنت؟ كنت أبحث عنك", "ar"),
        ] {
            assert_eq!(detect(text).map(|g| g.code).as_deref(), Some(want), "{text}");
        }
        assert_eq!(detect("1, 2, 3!"), None);
    }

    #[test]
    fn a_short_exclamation_is_not_certain() {
        let sure = |text| detect(text).and_then(|g| g.confidence).unwrap_or(0.0);
        assert!(sure("Oh!") < CERTAIN, "{}", sure("Oh!"));
        assert!(sure("Okay, no.") < CERTAIN, "{}", sure("Okay, no."));
    }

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
