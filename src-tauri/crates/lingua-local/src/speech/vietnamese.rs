//! Respells foreign names for the Vietnamese Piper voice. It knows only
//! Vietnamese syllables and leaves out every other word without a sound.

use std::collections::HashSet;

/// All syllables of the pronunciation list that comes with the voice.
pub struct Syllables(HashSet<String>);

/// Longest syllable, "nghiêng".
const LONGEST: usize = 7;
/// Every syllable costs a little, so that few long ones win over many short ones.
const PER_SYLLABLE: usize = 2;
/// Leaving out a consonant is what Vietnamese speakers do as well.
const LOST_CONSONANT: usize = 5;
const LOST_VOWEL: usize = 30;

/// Foreign spellings and how a Vietnamese reader would write the sound. Order matters.
const SOUNDS: &[(&str, &str)] = &[
    ("tion", "sần"),
    ("sh", "s"),
    ("ck", "c"),
    ("ph", "f"),
    ("ff", "f"),
    ("ll", "l"),
    ("ss", "s"),
    ("tt", "t"),
    ("nn", "n"),
    ("mm", "m"),
    ("rr", "r"),
    ("pp", "p"),
    ("bb", "b"),
    ("dd", "d"),
    ("gg", "g"),
    ("zz", "z"),
    ("cc", "c"),
    ("ee", "i"),
    ("ea", "i"),
    ("oo", "u"),
    ("ew", "iu"),
    ("ow", "ao"),
    ("wh", "w"),
    ("hn", "n"),
    ("ce", "xe"),
    ("ci", "xi"),
    ("cy", "xi"),
    ("ka", "ca"),
    ("ko", "co"),
    ("ku", "cu"),
    ("ge", "ghe"),
    ("gi", "ghi"),
    ("d", "đ"),
    ("f", "ph"),
    ("j", "gi"),
    ("z", "d"),
    ("w", "u"),
];

/// Consonants that no Vietnamese syllable ends with, and the closest one that can.
const ENDINGS: &[(char, char)] =
    &[('đ', 't'), ('b', 'p'), ('v', 'p'), ('g', 'c'), ('k', 'c'), ('q', 'c'), ('l', 'n'), ('s', 't'), ('d', 't')];

/// Syllables that end in p, t or c need a high or a low tone.
const HIGH_TONE: &[(char, char)] = &[
    ('a', 'á'),
    ('ă', 'ắ'),
    ('â', 'ấ'),
    ('e', 'é'),
    ('ê', 'ế'),
    ('i', 'í'),
    ('o', 'ó'),
    ('ô', 'ố'),
    ('ơ', 'ớ'),
    ('u', 'ú'),
    ('ư', 'ứ'),
    ('y', 'ý'),
];

const LETTERS: &[(char, &str)] = &[
    ('a', "a"),
    ('b', "bê"),
    ('c', "xê"),
    ('d', "đê"),
    ('đ', "đê"),
    ('e', "e"),
    ('f', "ép phờ"),
    ('g', "gờ"),
    ('h', "hát"),
    ('i', "i"),
    ('j', "gi"),
    ('k', "ca"),
    ('l', "e lờ"),
    ('m', "em mờ"),
    ('n', "en nờ"),
    ('o', "o"),
    ('p', "pê"),
    ('q', "quy"),
    ('r', "e rờ"),
    ('s', "ét sì"),
    ('t', "tê"),
    ('u', "u"),
    ('v', "vê"),
    ('w', "vê kép"),
    ('x', "ích xì"),
    ('y', "i"),
    ('z', "dét"),
];

fn swap(c: char, table: &[(char, char)]) -> Option<char> {
    table.iter().find(|(from, _)| *from == c).map(|(_, to)| *to)
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y') || !c.is_ascii() && c != 'đ'
}

impl Syllables {
    /// Reads lines such as `ba || b ˈ a ː`.
    pub fn parse(list: &str) -> Self {
        Self(list.lines().filter_map(|l| l.split_once(" || ")).map(|(word, _)| word.to_owned()).collect())
    }

    /// Replaces the words that the voice does not know.
    pub fn respell(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for piece in text.split_inclusive(|c: char| !is_part_of_word(c)) {
            let word = piece.trim_end_matches(|c: char| !is_part_of_word(c));
            let lower = word.to_lowercase();
            // Accents that stand apart from their letter are left to the voice, which joins them.
            let known =
                word.is_empty() || self.0.contains(&lower) || word.contains(|c| ('\u{300}'..'\u{370}').contains(&c));
            if known {
                out.push_str(word);
            } else {
                out.push_str(&self.word(word, &lower));
            }
            out.push_str(&piece[word.len()..]);
        }
        out
    }

    fn word(&self, word: &str, lower: &str) -> String {
        let letters = lower.chars().count();
        let abbreviation = word.chars().all(char::is_uppercase) && (letters <= 3 || !lower.contains(is_vowel));
        if abbreviation || !lower.contains(is_vowel) {
            return lower
                .chars()
                .filter_map(|c| LETTERS.iter().find(|(l, _)| *l == c).map(|(_, name)| *name))
                .collect::<Vec<_>>()
                .join(" ");
        }
        let mut sounds = lower.to_owned();
        for (from, to) in SOUNDS {
            sounds = sounds.replace(from, to);
        }
        self.syllables(&sounds.chars().collect::<Vec<_>>())
    }

    /// The cheapest way to write `letters` with syllables that the voice knows.
    fn syllables(&self, letters: &[char]) -> String {
        // For every position: the cost to get there, and the syllables on the way.
        let mut best: Vec<(usize, Vec<String>)> = vec![(0, vec![])];
        for end in 1..=letters.len() {
            let (cost, spoken) = &best[end - 1];
            let lost = if is_vowel(letters[end - 1]) { LOST_VOWEL } else { LOST_CONSONANT };
            let mut found = (cost + lost, spoken.clone());
            for start in end.saturating_sub(LONGEST)..end {
                let cost = best[start].0 + PER_SYLLABLE;
                if cost < found.0
                    && let Some((syllable, changed)) = self.closest(&letters[start..end])
                    && cost + changed < found.0
                {
                    found = (cost + changed, best[start].1.iter().cloned().chain([syllable]).collect());
                }
            }
            best.push(found);
        }
        best.pop().map(|(_, s)| s.join(" ")).unwrap_or_default()
    }

    /// The syllable itself, or with an ending and a tone that Vietnamese allows.
    fn closest(&self, letters: &[char]) -> Option<(String, usize)> {
        let exact: String = letters.iter().collect();
        if self.0.contains(&exact) {
            return Some((exact, 0));
        }
        let mut other = letters.to_vec();
        let last = other.last_mut()?;
        if let Some(ending) = swap(*last, ENDINGS) {
            *last = ending;
        }
        let toneless: String = other.iter().collect();
        if self.0.contains(&toneless) {
            return Some((toneless, 1));
        }
        let vowel = other.iter().rposition(|c| swap(*c, HIGH_TONE).is_some())?;
        other[vowel] = swap(other[vowel], HIGH_TONE)?;
        let high: String = other.iter().collect();
        self.0.contains(&high).then_some((high, 1))
    }
}

fn is_part_of_word(c: char) -> bool {
    c.is_alphanumeric() || ('\u{300}'..'\u{370}').contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn syllables() -> Syllables {
        let known = "anh a ba bê ca cho cô con đa đê đi en e gion giôn i la lin ma mai mi mít na níu nờ o oác ơ pê sa sít \
                     tê thú tôm vê ví vít xê ép phờ sì ét đến york và";
        Syllables(known.split_whitespace().map(str::to_owned).collect())
    }

    #[test]
    fn vietnamese_text_is_not_touched() {
        let s = syllables();
        assert_eq!(s.respell("Anh đến, và cô đi!"), "Anh đến, và cô đi!");
        assert_eq!(s.respell(""), "");
        assert_eq!(s.respell("e\u{302}"), "e\u{302}");
    }

    #[test]
    fn foreign_names_become_syllables() {
        let s = syllables();
        assert_eq!(s.respell("David"), "đa vít");
        assert_eq!(s.respell("John"), "gion");
        assert!(!s.respell("Xqzt").is_empty());
    }

    #[test]
    fn abbreviations_are_spelled() {
        let s = syllables();
        assert_eq!(s.respell("VTV"), "vê tê vê");
        assert_eq!(s.respell("FBI đến"), "ép phờ bê i đến");
    }
}
