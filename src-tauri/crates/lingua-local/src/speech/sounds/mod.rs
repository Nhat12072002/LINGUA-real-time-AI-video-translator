//! Turns text into sounds for the small voices. They know nothing about spelling: every
//! model wants the phonetic letters it was trained with.

mod vietnamese;
mod word_list;

pub use vietnamese::Vietnamese;
use word_list::WordList;

/// How a language is pronounced.
pub trait Sounds: Send {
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
