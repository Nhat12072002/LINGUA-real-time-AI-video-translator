//! Recognises the language of a line from its text, for recognisers that do not report one.
//!
//! Most scripts belong to one language. In a long sentence, statistics about letters tell the languages of a
//! shared script apart. In the short lines of a dialogue they are mostly wrong, and common words know better.

use lingua_types::is_dense_script;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use whatlang::{Detector, Lang};

/// The languages that a common word belongs to. Each line of the file is one language with the words that
/// are frequent in everyday sentences.
static WORDS: LazyLock<HashMap<&str, Vec<&str>>> = LazyLock::new(|| {
    let mut words: HashMap<&str, Vec<&str>> = HashMap::new();
    for line in include_str!("words.txt").lines() {
        let Some((code, list)) = line.split_once(' ') else { continue };
        list.split(' ').for_each(|word| words.entry(word).or_default().push(code));
    }
    words
});

/// The statistics are right about whole sentences when they are this sure. About "How are you?" they say
/// that it is Romanian, with 0.1.
const CERTAIN: f64 = 0.85;

/// The language of a text that leaves no doubt about it. `known` is the language of the dialogue so far:
/// it takes less to see that a line is still in it, or is not, than to tell all languages apart.
pub fn detect(text: &str, known: Option<&str>) -> Option<&'static str> {
    by_script(text).or_else(|| by_words(text, known)).or_else(|| by_letters(text))
}

/// A script that only one language uses.
fn by_script(text: &str) -> Option<&'static str> {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let share = |test: fn(char) -> bool| text.chars().filter(|c| test(*c)).count() as f32 / letters as f32;
    // Names and brands in Latin letters are common in every language, so a third is enough.
    if letters == 0 || share(is_dense_script) <= 0.3 {
        let korean = |c| matches!(c, '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}');
        return (letters > 0 && share(korean) > 0.3).then_some("ko");
    }
    Some(match () {
        _ if share(|c| matches!(c, '\u{3040}'..='\u{30FF}' | '\u{FF66}'..='\u{FF9D}')) > 0.05 => "ja",
        _ if share(|c| matches!(c, '\u{0E00}'..='\u{0E7F}')) > 0.3 => "th",
        _ if share(|c| matches!(c, '\u{0E80}'..='\u{0EFF}')) > 0.3 => "lo",
        _ if share(|c| matches!(c, '\u{1000}'..='\u{109F}')) > 0.3 => "my",
        _ if share(|c| matches!(c, '\u{1780}'..='\u{17FF}')) > 0.3 => "km",
        _ if text.chars().any(|c| CANTONESE.contains(c)) => "yue",
        _ if text.chars().any(|c| TRADITIONAL.contains(c)) => "zh-Hant",
        _ => "zh-Hans",
    })
}

/// The language with the most common words. One word says nothing, because languages share many of them.
fn by_words(text: &str, known: Option<&str>) -> Option<&'static str> {
    let text = text.to_lowercase();
    let words: HashSet<&str> = text.split(|c: char| !c.is_alphabetic()).collect();
    let mut votes: HashMap<&'static str, usize> = HashMap::new();
    for code in words.iter().filter_map(|word| WORDS.get(word)).flatten() {
        *votes.entry(code).or_default() += 1;
    }
    let (best, most) = votes.iter().max_by_key(|(_, count)| **count).map(|(code, count)| (*code, *count))?;
    let next = votes.iter().filter(|(code, _)| **code != best).map(|(_, count)| *count).max().unwrap_or(0);
    let known = known.and_then(|known| votes.get_key_value(known));
    let is_clear = match known {
        Some((_, own)) => most > next && most > 2 * own,
        None => most >= 2 * next,
    };
    if is_clear && most >= 2 { Some(best) } else { known.map(|(code, _)| *code) }
}

fn by_letters(text: &str) -> Option<&'static str> {
    let info = Detector::with_allowlist(STATISTICAL.iter().map(|(lang, _)| *lang).collect()).detect(text)?;
    let (_, code) = STATISTICAL.iter().find(|(lang, _)| *lang == info.lang())?;
    (info.confidence() >= CERTAIN).then_some(*code)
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
    use lingua_types::find_language;

    #[test]
    fn whole_sentences_tell_their_language() {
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
            ("Що ти тут робиш? Я тебе шукав.", "uk"),
            ("आज मौसम बहुत अच्छा है", "hi"),
            ("أين كنت؟ كنت أبحث عنك", "ar"),
        ] {
            assert_eq!(detect(text, None), Some(want), "{text}");
            assert_eq!(detect(text, Some("it")), Some(want), "{text}");
        }
        assert_eq!(detect("1, 2, 3!", Some("en")), None);
    }

    #[test]
    fn a_short_line_is_never_taken_for_another_language() {
        let sure = [
            "How are you?",
            "Thank you.",
            "I don't know.",
            "Can you hear me?",
            "I need your help.",
            "Are you kidding me?",
            "What are you doing here?",
        ];
        for text in sure {
            assert_eq!(detect(text, None), Some("en"), "{text}");
            assert_eq!(detect(text, Some("vi")), Some("en"), "{text}");
        }
        for text in ["Oh!", "Okay, no.", "Hello.", "Yes.", "Yeah.", "Okay.", "Good morning.", "Excuse me."] {
            assert!(matches!(detect(text, None), None | Some("en")), "{text}");
            assert!(matches!(detect(text, Some("en")), None | Some("en")), "{text}");
        }
    }

    #[test]
    fn a_name_or_a_borrowed_word_does_not_change_the_language() {
        for (text, known) in [
            ("Anh gọi Michael Jordan là the best.", "vi"),
            ("Das ist ein Update von Windows.", "de"),
            ("We went to Rio de Janeiro.", "en"),
            ("On regarde Game of Thrones ce soir ?", "fr"),
        ] {
            assert_eq!(detect(text, Some(known)), Some(known), "{text}");
        }
    }

    #[test]
    fn every_list_of_words_belongs_to_a_language() {
        for line in include_str!("words.txt").lines() {
            let (code, words) = line.split_once(' ').unwrap();
            assert!(find_language(code).is_some(), "{code}");
            assert!(words.split(' ').count() > 30, "{code}");
            assert!(words.split(' ').all(|w| w.chars().all(char::is_alphabetic) && w.to_lowercase() == w), "{code}");
        }
    }
}
