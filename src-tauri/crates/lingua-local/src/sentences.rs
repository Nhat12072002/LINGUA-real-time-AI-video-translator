//! Finds the sentences of a text, in every script.

/// Languages with a full stop after ordinal numbers: "am 3. März", "1. Dünya Savaşı".
const POINT_AFTER_ORDINALS: &[&str] =
    &["cs", "da", "de", "et", "fi", "hr", "hu", "lv", "no", "pl", "sk", "sl", "sr", "tr"];

/// The sentences with their signs. A sentence of nothing but spaces is left out.
pub fn split<'a>(text: &'a str, language: &str) -> Vec<&'a str> {
    let mut found = vec![];
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        // Signs that always end a sentence, and signs that also stand inside of one.
        let sure = matches!(c, '\n' | '。' | '！' | '？' | '।');
        if !(sure || matches!(c, '.' | '!' | '?' | '…' | '؟' | '۔')) {
            continue;
        }
        // Repeated signs and closing quotes belong to the sentence: `"What?!"`.
        let mut end = at + c.len_utf8();
        while let Some((next, n)) = chars.peek().copied() {
            if !matches!(
                n,
                '.' | '!' | '?' | '…' | '。' | '！' | '？' | '"' | '”' | '’' | '\'' | '»' | '」' | '』' | ')'
            ) {
                break;
            }
            end = next + n.len_utf8();
            chars.next();
        }
        let after = &text[end..];
        let goes_on = || goes_on(&text[start..at], c, after, language);
        if sure || after.is_empty() || (after.starts_with(char::is_whitespace) && !goes_on()) {
            found.push(text[start..end].trim());
            start = end;
        }
    }
    found.push(text[start..].trim());
    found.retain(|s| !s.is_empty());
    found
}

/// True for "Mr. Smith", "J. K. Rowling", "am 3. März", "Wait... what" and `"What?" he said`.
fn goes_on(before: &str, sign: char, after: &str, language: &str) -> bool {
    const SHORT: &[&str] = &[
        "mr", "mrs", "ms", "mme", "dr", "st", "lt", "prof", "vs", "jr", "sr", "sra", "srta", "ts", "ths", "gs", "pgs",
        "tp", "ee", "uu",
    ];
    if after.trim_start().starts_with(char::is_lowercase) {
        return true;
    }
    let word = before.rsplit(|c: char| c.is_whitespace() || matches!(c, '"' | '“' | '‘' | '(' | '.')).next();
    let word = word.unwrap_or_default();
    // The number of a year has more digits.
    let is_ordinal = (1..=2).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_digit());
    let mut letters = word.chars();
    // A Latin, Greek or Russian letter. "I", the Russian "Я" and letters with signs like "Ừ" are words.
    let is_initial = matches!(
        (letters.next(), letters.next()),
        (Some('A'..='H' | 'J'..='Z' | '\u{0391}'..='\u{03A9}' | '\u{0410}'..='\u{042E}'), None)
    );
    sign == '.'
        && (is_initial
            || is_ordinal && POINT_AFTER_ORDINALS.contains(&language)
            || SHORT.contains(&word.to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    /// Only numbers depend on the language.
    fn split(text: &str) -> Vec<&str> {
        super::split(text, "vi")
    }

    #[test]
    fn sentences_are_found_in_every_script() {
        assert_eq!(split("Đi đâu đấy? Về nhà ngay! Muộn rồi."), ["Đi đâu đấy?", "Về nhà ngay!", "Muộn rồi."]);
        assert_eq!(split("何してるの？早く来て。はい"), ["何してるの？", "早く来て。", "はい"]);
        assert_eq!(split("움직이지 마! 총 내려놔!"), ["움직이지 마!", "총 내려놔!"]);
        assert_eq!(split("तुम कहाँ हो। जल्दी आओ।"), ["तुम कहाँ हो।", "जल्दी आओ।"]);
        assert_eq!(
            split("“Go!” She left. In 1999. 20 years later."),
            ["“Go!”", "She left.", "In 1999.", "20 years later."]
        );
        assert_eq!(split("One\nTwo"), ["One", "Two"]);
        assert!(split(" \n ").is_empty());
    }

    #[test]
    fn signs_inside_a_sentence_do_not_end_it() {
        for whole in [
            "Dr. Smith met J. K. Rowling.",
            "Wait... what is it?",
            "\"What?!\" he said.",
            "It is 3.5 times better, i.e. a lot.",
            "TS. Nguyễn Văn An đến TP. Hồ Chí Minh.",
            "Srta. López lives in the EE. UU.",
            "Это А. С. Пушкин.",
        ] {
            assert_eq!(split(whole), [whole]);
        }
    }

    #[test]
    fn a_point_after_a_number_ends_a_sentence_only_in_some_languages() {
        for (whole, language) in
            [("Der 2. Weltkrieg begann am 1. September 1939.", "de"), ("1. Dünya Savaşı 1914'te başladı.", "tr")]
        {
            assert_eq!(super::split(whole, language), [whole]);
        }
        assert_eq!(super::split("Das war 1999. Dann kam Anna.", "de").len(), 2);
        assert_eq!(super::split("I'm 25. You?", "en"), ["I'm 25.", "You?"]);
    }

    #[test]
    fn short_answers_are_sentences() {
        assert_eq!(split("No. So am I. Let's go."), ["No.", "So am I.", "Let's go."]);
        assert_eq!(split("Vâng ạ. Ừ. Con đi đây."), ["Vâng ạ.", "Ừ.", "Con đi đây."]);
        assert_eq!(split("네. 알겠습니다."), ["네.", "알겠습니다."]);
        assert_eq!(split("Кто? Я. Открой."), ["Кто?", "Я.", "Открой."]);
    }
}
