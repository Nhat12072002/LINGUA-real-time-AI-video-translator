//! Vietnamese from a list of all syllables. Foreign names are not in it, so they are
//! respelled with syllables that a Vietnamese reader would use.

use super::{Sounds, WordList, write};
use crate::onnx;
use crate::speech::icu;
use std::path::Path;

pub struct Vietnamese {
    syllables: WordList,
}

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

impl Sounds for Vietnamese {
    fn of(&self, text: &str) -> String {
        // The list has whole letters. Some programs write the accents behind them.
        write(&icu::compose(text), |word| {
            self.syllables.sounds(&word.to_lowercase()).unwrap_or_else(|| {
                let known = self.respell(word);
                known.iter().filter_map(|s| self.syllables.sounds(s)).collect::<Vec<_>>().join(" ")
            })
        })
    }
}

impl Vietnamese {
    pub fn read(folder: &Path) -> onnx::Result<Box<dyn Sounds>> {
        Ok(Box::new(Self { syllables: WordList::read(&folder.join("lexicon-vi.txt"))? }))
    }

    /// Syllables for a word that is not Vietnamese.
    fn respell(&self, word: &str) -> Vec<String> {
        let lower = word.to_lowercase();
        let letters = lower.chars().count();
        let abbreviation = word.chars().all(char::is_uppercase) && (letters <= 3 || !lower.contains(is_vowel));
        if abbreviation || !lower.contains(is_vowel) {
            let names = lower.chars().filter_map(|c| LETTERS.iter().find(|(l, _)| *l == c));
            return names.flat_map(|(_, name)| name.split(' ')).map(str::to_owned).collect();
        }
        let mut sounds = lower;
        for (from, to) in SOUNDS {
            sounds = sounds.replace(from, to);
        }
        self.syllables(&sounds.chars().collect::<Vec<_>>())
    }

    /// The cheapest way to write `letters` with syllables that the voice knows.
    fn syllables(&self, letters: &[char]) -> Vec<String> {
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
        best.pop().map(|(_, syllables)| syllables).unwrap_or_default()
    }

    /// The syllable itself, or with an ending and a tone that Vietnamese allows.
    fn closest(&self, letters: &[char]) -> Option<(String, usize)> {
        let exact: String = letters.iter().collect();
        if self.syllables.contains(&exact) {
            return Some((exact, 0));
        }
        let mut other = letters.to_vec();
        let last = other.last_mut()?;
        if let Some(ending) = swap(*last, ENDINGS) {
            *last = ending;
        }
        let toneless: String = other.iter().collect();
        if self.syllables.contains(&toneless) {
            return Some((toneless, 1));
        }
        let vowel = other.iter().rposition(|c| swap(*c, HIGH_TONE).is_some())?;
        other[vowel] = swap(other[vowel], HIGH_TONE)?;
        let high: String = other.iter().collect();
        self.syllables.contains(&high).then_some((high, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every syllable of this list sounds like it is written.
    fn vietnamese() -> Vietnamese {
        let known = "anh a ba bê ca cho cô con đa đê đi en e gion giôn i la lin ma mai mi mít na níu nờ o oác ơ pê sa sít \
                     tê thú tôm vê ví vít xê ép phờ sì ét đến york và";
        Vietnamese { syllables: WordList::new(known.split(' ').map(|s| format!("{s} || {s}\n")).collect()) }
    }

    #[test]
    fn vietnamese_words_come_from_the_list() {
        let v = vietnamese();
        assert_eq!(v.of("Anh đến, và cô đi!"), "anh đến, và cô đi!");
        assert_eq!(v.of("Ba me\u{302}\u{301}n, co\u{302}"), "ba, cô");
        assert_eq!(v.of(""), "");
    }

    #[test]
    fn foreign_names_become_syllables() {
        let v = vietnamese();
        assert_eq!(v.of("Anh David, John đến"), "anh đa vít, gion đến");
        assert!(!v.of("Xqzt").is_empty());
    }

    #[test]
    fn abbreviations_are_spelled() {
        let v = vietnamese();
        assert_eq!(v.of("VTV"), "vê tê vê");
        assert_eq!(v.of("FBI đến"), "ép phờ bê i đến");
    }
}
