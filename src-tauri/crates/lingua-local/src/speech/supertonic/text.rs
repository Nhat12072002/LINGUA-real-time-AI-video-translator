//! Text in the form that the model was trained with. The rules are those of its makers.

use crate::onnx::{Result, failed};
use icu_normalizer::DecomposingNormalizerBorrowed;
use std::path::Path;

/// What the makers write instead of signs that the model does not know. Emoji, arrows and
/// brackets are not here, because `normalize::for_speech` has removed them before.
const REPLACED: &[(&str, &str)] = &[
    ("–", "-"),
    ("—", "-"),
    ("“", "\""),
    ("”", "\""),
    ("‘", "'"),
    ("’", "'"),
    ("/", " "),
    ("@", " at "),
    ("e.g.,", "for example, "),
    ("i.e.,", "that is, "),
];
/// A text that ends with one of them needs no full stop.
const ENDS: &[char] = &['.', '!', '?', ';', ':', ',', '\'', '"', '。', '」', '』', '»'];

/// The number of every character in the model, by its code point.
pub struct Letters(Vec<i32>);

impl Letters {
    pub fn read(file: &Path) -> Result<Self> {
        let bytes = std::fs::read(file).map_err(failed)?;
        let numbers: Vec<_> = bytes.as_chunks().0.iter().map(|n| i32::from_le_bytes(*n)).collect();
        if numbers.len() != 0x1_0000 {
            return Err(failed("the list of the letters is damaged"));
        }
        Ok(Self(numbers))
    }

    /// Leaves out what the model does not know.
    pub fn numbers(&self, text: &str, language: &str) -> Vec<i64> {
        let text = format!("<{language}>{}</{language}>", prepare(text));
        let known = text.chars().filter_map(|c| self.0.get(c as usize)).filter(|n| **n >= 0);
        known.map(|n| i64::from(*n)).collect()
    }
}

fn prepare(text: &str) -> String {
    // The model reads letters and their marks one after the other: "ề" is an "e" with two marks.
    let mut text = DecomposingNormalizerBorrowed::new_nfkd().normalize(text).into_owned();
    for (sign, instead) in REPLACED {
        text = text.replace(sign, instead);
    }
    let mut out = String::with_capacity(text.len() + 1);
    for c in text.trim().chars() {
        let repeated = matches!(c, ' ' | '"' | '\'') && out.ends_with(c);
        if repeated {
            continue;
        }
        if matches!(c, ',' | '.' | '!' | '?' | ';' | ':' | '\'') && out.ends_with(' ') {
            out.pop();
        }
        out.push(c);
    }
    if !out.ends_with(ENDS) {
        out.push('.');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_their_marks_are_separate() {
        assert_eq!(prepare("Về ạ."), "Ve\u{302}\u{300} a\u{323}.");
        assert_eq!(prepare("가！"), "\u{1100}\u{1161}!");
    }

    #[test]
    fn signs_are_written_like_the_makers_do() {
        assert_eq!(prepare("“Đi – ngay!”"), "\"Đi - ngay!\"");
        assert_eq!(prepare("and/or l ’ amour…"), "and or l' amour...");
        assert_eq!(prepare("a@b.vn"), "a at b.vn.");
        assert_eq!(prepare("Fruit, e.g., apples"), "Fruit, for example, apples.");
        assert_eq!(prepare("''Yes''"), "'Yes'");
    }

    #[test]
    fn only_a_text_without_an_end_gets_a_full_stop() {
        assert_eq!(prepare("Hallo"), "Hallo.");
        for complete in ["Hallo?", "Hallo,", "「はい」"] {
            assert_eq!(prepare(complete), complete);
        }
    }

    #[test]
    fn unknown_characters_are_left_out() {
        let mut numbers = vec![-1; 0x1_0000];
        for (number, c) in "</>eno.".chars().enumerate() {
            numbers[c as usize] = number as i32;
        }
        let letters = Letters(numbers);
        assert_eq!(letters.numbers("one؛ 😀", "en"), [0, 3, 4, 2, 5, 4, 3, 6, 0, 1, 3, 4, 2]);
    }

    #[test]
    fn a_damaged_list_is_an_error() {
        assert!(Letters::read(Path::new("no such file")).is_err());
        assert!(Letters::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
    }
}
