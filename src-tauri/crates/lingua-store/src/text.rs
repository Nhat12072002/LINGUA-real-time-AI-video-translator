//! What the search and the word count know about writing systems.

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError};
use windows::Win32::Globalization::{NORM_FORM, NormalizationC, NormalizationKD, NormalizeString};

/// Characters that are written without spaces between words.
pub fn is_unspaced(c: char) -> bool {
    matches!(c as u32,
        0x0E00..=0x0EFF      // Thai, Lao
        | 0x1000..=0x109F    // Burmese
        | 0x1780..=0x17FF    // Khmer
        | 0x3000..=0x30FF    // Chinese and Japanese punctuation, kana
        | 0x31F0..=0x31FF
        | 0x3400..=0x4DBF    // Han
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF66..=0xFF9F
        | 0x20000..=0x3FFFF)
}

/// Signs that are drawn on top of the character before them.
pub fn is_mark(c: char) -> bool {
    is_accent(c)
        || matches!(c as u32,
            0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E
            | 0x0EB1 | 0x0EB4..=0x0EBC | 0x0EC8..=0x0ECE
            | 0x102B..=0x103E | 0x1056..=0x1059
            | 0x17B4..=0x17D3 | 0x17DD
            | 0x200B..=0x200F
            | 0x3099 | 0x309A
            | 0xFE00..=0xFE0F)
}

fn is_accent(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}')
}

/// Puts a text on one line, without control characters.
pub fn single_line(text: &str) -> String {
    let words = text.split_whitespace().map(|w| w.replace(char::is_control, ""));
    words.filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Words are separated by spaces. In scripts without spaces every character counts.
pub fn count_words(text: &str) -> u32 {
    let mut words = 0;
    let mut inside = false;
    for c in text.chars() {
        if is_unspaced(c) {
            words += u32::from(c.is_alphanumeric() && !is_mark(c));
            inside = false;
        } else if c.is_whitespace() {
            inside = false;
        } else if c.is_alphanumeric() && !inside {
            words += 1;
            inside = true;
        }
    }
    words
}

/// The form in which texts are compared: lower case, without accents, with single spaces.
/// "Tiếng  Việt" and "tieng viet" are the same, and so are "đ" and "d".
pub fn fold(text: &str) -> String {
    let split = if text.is_ascii() { text.to_owned() } else { normalize(NormalizationKD, text) };
    let mut plain = String::with_capacity(split.len());
    for c in split.chars().filter(|c| !is_accent(*c)).flat_map(char::to_lowercase) {
        match c {
            // Letters that Unicode does not take apart.
            'đ' | 'ð' => plain.push('d'),
            'ł' => plain.push('l'),
            'ø' => plain.push('o'),
            'ı' => plain.push('i'),
            'ς' => plain.push('σ'),
            'ß' => plain.push_str("ss"),
            'æ' => plain.push_str("ae"),
            'œ' => plain.push_str("oe"),
            // Lower case of "İ" brings its dot back.
            c if is_accent(c) => {}
            c => plain.push(c),
        }
    }
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    // Puts Korean syllables and Japanese voiced signs together again.
    if plain.is_ascii() { plain } else { normalize(NormalizationC, &plain) }
}

/// Unicode normalisation of Windows. Returns the text as it is when Windows cannot do it.
fn normalize(form: NORM_FORM, text: &str) -> String {
    let source: Vec<u16> = text.encode_utf16().collect();
    if source.is_empty() {
        return String::new();
    }
    let mut size = unsafe { NormalizeString(form, &source, None) };
    // The first answer is an estimate. A negative one is a better estimate for the next try.
    for _ in 0..10 {
        let mut target = vec![0u16; size.unsigned_abs() as usize];
        size = unsafe { NormalizeString(form, &source, Some(&mut target)) };
        if size > 0 {
            return String::from_utf16_lossy(&target[..size as usize]);
        }
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
            break;
        }
    }
    tracing::warn!("Windows could not normalise a text, so the search may miss it");
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_and_case_do_not_matter() {
        for (text, want) in [
            ("Tiếng  Việt", "tieng viet"),
            ("Đường ĐI khó, Ưu ái ỷ lại", "duong di kho, uu ai y lai"),
            // The same letters, typed with separate accents.
            ("Tie\u{0302}\u{0301}ng Vie\u{0323}\u{0302}t", "tieng viet"),
            ("ÀÉÎÕÜ Çš ŁØ straße Œuvre", "aeiou cs lo strasse oeuvre"),
            ("İstanbul IĞDIR ılık", "istanbul igdir ilik"),
            ("ΟΔΟΣ οδός", "οδοσ οδοσ"),
            ("Ёлка", "елка"),
            ("ＡＢＣ　ｶﾞ", "abc ガ"),
            ("がっこう 한국어", "がっこう 한국어"),
            (" \n ", ""),
            ("", ""),
        ] {
            assert_eq!(fold(text), want, "{text}");
        }
    }

    #[test]
    fn texts_that_grow_a_lot_are_folded_completely() {
        let text = "\u{FDFA}".repeat(500);
        let folded = fold(&text);
        assert_eq!(folded.split(' ').count(), 4 * 500 - 499, "{} characters", folded.chars().count());
    }

    #[test]
    fn words_are_counted_by_script() {
        for (text, want) in [
            ("", 0),
            ("  Don't   stop - now!  ", 3),
            ("...", 0),
            ("Xin chào các bạn", 4),
            ("안녕하세요 여러분", 2),
            ("你好，世界。", 4),
            ("これはiPhone 15です。", 7),
            ("我用Windows系统", 5),
            // Vowel signs and tone marks belong to the letter below them.
            ("ที่นี่", 2),
            ("مرحبا بالعالم", 2),
        ] {
            assert_eq!(count_words(text), want, "{text}");
        }
    }

    #[test]
    fn a_single_line_has_no_breaks_and_no_control_characters() {
        assert_eq!(single_line("  a\r\n\tb\u{2028}c\u{7} \u{0} d "), "a b c d");
    }
}
