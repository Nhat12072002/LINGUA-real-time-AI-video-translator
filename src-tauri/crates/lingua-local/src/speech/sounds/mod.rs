//! Turns text into sounds for the small voices. They know nothing about spelling: every
//! model wants the phonetic letters it was trained with.

mod chinese;
mod chinese_words;
mod english;
mod french;
mod german;
mod guess;
mod numbers;
mod rules;
mod spanish;
mod vietnamese;
mod vietnamese_names;
mod word_list;

use crate::speech::icu;
pub use chinese::Chinese;
pub use english::english_accents;
pub use french::French;
pub use german::German;
use numbers::in_words;
pub use spanish::Spanish;
pub use vietnamese::Vietnamese;
use word_list::WordList;

/// How a language is pronounced.
pub trait Sounds: Send + Sync {
    /// The sounds of a piece of a line, with a space between two words and the signs
    /// `. , ! ? ; : … —` behind the word they follow.
    fn of(&self, text: &str) -> String;
}

/// Writes `text` in sounds. `say` gets one word after the other, as it is written, and
/// returns nothing for a word that has no sound.
fn write(text: &str, mut say: impl FnMut(&str) -> String) -> String {
    let mut out = String::with_capacity(2 * text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let length = word(rest);
        if length > 0 {
            let sounds = say(&rest[..length]);
            if !sounds.is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&sounds);
            }
            rest = &rest[length..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
        // A sign before the first word has no sound, and of several signs the first one counts.
        if let Some(sign) = sign(c, rest)
            && out.ends_with(|last: char| !is_sign(last))
        {
            out.push(sign);
        } else if c == '.' && out.ends_with('.') {
            out.pop();
            out.push('…');
        }
    }
    if out.ends_with(['…', '—']) {
        out.pop();
        out.push('.');
    }
    out
}

/// How a language says the signs that stand for words.
struct Signs {
    and: &'static str,
    percent: &'static str,
    plus: &'static str,
    at: &'static str,
}

/// The entry of `word` in a small table.
fn find(table: &[(&str, &'static str)], word: &str) -> Option<&'static str> {
    table.iter().find(|(written, _)| *written == word).map(|(_, spoken)| *spoken)
}

/// Writes signs and abbreviations in words. `known` gets the small letters of a word together
/// with its full stops, and the word behind it.
fn written_out(text: &str, signs: &Signs, known: impl Fn(&str, &str) -> Option<&'static str>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut tokens = text.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        let start = token.find(char::is_alphanumeric).unwrap_or(0);
        let core = token[start..].trim_end_matches(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '/')));
        let end = start + core.len();
        let next = tokens.peek().copied().unwrap_or_default();
        let letters = core.strip_suffix('.').unwrap_or_default();
        let spoken = if let Some(spoken) = known(&core.to_lowercase(), next) {
            spoken.to_owned()
        } else if letters.contains('.') && letters.split('.').all(is_one_letter) {
            // "U.S." and "a.m."
            letters.replace('.', "").to_uppercase()
        } else if is_one_letter(letters) && letters != "I" && !next.is_empty() {
            // "J. Smith"
            letters.to_owned()
        } else {
            core.to_owned()
        };
        out.push_str(&token[..start]);
        out.push_str(&spoken);
        // The full stop of "etc." also ends the sentence.
        if next.is_empty() && core.ends_with('.') && !spoken.ends_with('.') {
            out.push('.');
        }
        out.push_str(&token[end..]);
        out.push(' ');
    }
    for (sign, word) in [('&', signs.and), ('%', signs.percent), ('+', signs.plus), ('@', signs.at)] {
        if out.contains(sign) {
            out = out.replace(sign, &format!(" {word} "));
        }
    }
    out
}

fn is_one_letter(text: &str) -> bool {
    let mut letters = text.chars();
    letters.next().is_some_and(char::is_alphabetic) && letters.next().is_none()
}

/// Small letters. Accents that are not in `keep` are taken off, and letters of other scripts left out.
fn plain(word: &str, keep: &str) -> String {
    let lower = icu::compose(&word.to_lowercase()).replace('’', "'");
    let mut out = String::with_capacity(lower.len());
    for c in lower.chars() {
        match c {
            c if c.is_ascii() || keep.contains(c) => out.push(c),
            'đ' | 'ð' => out.push('d'),
            'ø' => out.push('o'),
            'ł' => out.push('l'),
            'ı' => out.push('i'),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'þ' => out.push_str("th"),
            c => out.extend(icu::decompose(&c.to_string()).chars().filter(char::is_ascii)),
        }
    }
    out
}

/// The small letters of FBI and BMW, but not of a word that `is_word` knows, such as NATO.
fn abbreviation(word: &str, is_word: impl Fn(&str) -> bool) -> Option<String> {
    let capitals = (2..=5).contains(&word.len()) && word.chars().all(|c| c.is_ascii_uppercase());
    let lower = word.to_lowercase();
    (capitals && !is_word(&lower)).then_some(lower)
}

/// The names of the letters, with the stress on the last one.
fn spell(letters: &str, name: impl Fn(&str) -> Option<String>) -> String {
    let names: Vec<String> = letters.chars().filter_map(|letter| name(&letter.to_string())).collect();
    match names.split_last() {
        Some((last, others)) => others.concat().replace('ˈ', "ˌ") + last,
        None => String::new(),
    }
}

/// The words that [`write`] finds in `text`.
fn words(text: &str) -> Vec<&str> {
    let mut words = vec![];
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let (word, after) = rest.split_at(word(rest).max(c.len_utf8()));
        if word.starts_with(is_letter) {
            words.push(word);
        }
        rest = after;
    }
    words
}

/// Length of the word at the start of `text`. An apostrophe belongs to it when letters follow.
fn word(text: &str) -> usize {
    let mut end = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let inside = matches!(c, '\'' | '’') && at > 0 && chars.peek().is_some_and(|(_, next)| is_letter(*next));
        if !(is_letter(c) || inside) {
            break;
        }
        end = at + c.len_utf8();
    }
    end
}

/// Letters, digits, and accents that stand apart from their letter.
fn is_letter(c: char) -> bool {
    c.is_alphanumeric() || ('\u{300}'..'\u{370}').contains(&c)
}

fn is_sign(c: char) -> bool {
    matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | '…' | '—')
}

/// The sign as the voices know it. `after` is the text behind it.
fn sign(c: char, after: &str) -> Option<char> {
    Some(match c {
        '。' | '．' | '۔' | '।' => '.',
        '，' | '、' | '،' => ',',
        '！' => '!',
        '？' | '؟' => '?',
        '；' | '؛' => ';',
        '：' => ':',
        '–' => '—',
        // A hyphen joins two words. Without a word behind it, it is a dash.
        '-' if !after.starts_with(is_letter) => '—',
        c if is_sign(c) => c,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upper(text: &str) -> String {
        write(text, str::to_uppercase)
    }

    #[test]
    fn signs_follow_their_word() {
        assert_eq!(upper("Hi , you .Go"), "HI, YOU. GO");
        assert_eq!(upper("\"What?!\" he said: “no”."), "WHAT? HE SAID: NO.");
        assert_eq!(upper("... a well-known man - or not"), "A WELL KNOWN MAN— OR NOT");
        assert_eq!(upper("何，你！"), "何, 你!");
    }

    #[test]
    fn a_hesitation_is_a_pause_only_inside_of_a_sentence() {
        assert_eq!(upper("I... I don't know..."), "I… I DON'T KNOW.");
        assert_eq!(upper("Wait…"), "WAIT.");
        assert_eq!(upper("But I -"), "BUT I.");
    }

    #[test]
    fn words_without_a_sound_leave_no_gap() {
        let quiet = |text| write(text, |word| if word == "x" { String::new() } else { word.to_owned() });
        assert_eq!(quiet("a x b"), "a b");
        assert_eq!(quiet("x, b"), "b");
        assert_eq!(quiet(" 'x' - "), "");
    }
}
