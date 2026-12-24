//! Spanish by rules, because it is written as it is spoken.

use super::{Signs, Sounds, in_words, plain, write, written_out};

pub struct Spanish;

const LETTERS: &str = "áéíóúüñ";
const SIGNS: Signs = Signs { and: "y", percent: "por ciento", plus: "más", at: "arroba" };

const WRITTEN_OUT: &[(&str, &str)] = &[
    ("sr.", "señor"),
    ("sra.", "señora"),
    ("srta.", "señorita"),
    ("sres.", "señores"),
    ("dr.", "doctor"),
    ("dra.", "doctora"),
    ("d.", "don"),
    ("ud.", "usted"),
    ("uds.", "ustedes"),
    ("etc.", "etcétera"),
    ("ee.uu.", "Estados Unidos"),
    ("ok", "okéi"),
    ("okay", "okéi"),
    ("n.º", "número"),
    // Foreign words, in Spanish letters.
    ("whisky", "uiski"),
    ("facebook", "féisbuk"),
    ("john", "yon"),
    ("nguyen", "nuyén"),
];

const LETTER_NAMES: &[(&str, &str)] = &[
    ("a", "a"),
    ("b", "be"),
    ("c", "ce"),
    ("d", "de"),
    ("e", "e"),
    ("f", "efe"),
    ("g", "ge"),
    ("h", "hache"),
    ("i", "i"),
    ("j", "jota"),
    ("k", "ka"),
    ("l", "ele"),
    ("m", "eme"),
    ("n", "ene"),
    ("o", "o"),
    ("p", "pe"),
    ("q", "cu"),
    ("r", "erre"),
    ("s", "ese"),
    ("t", "te"),
    ("u", "u"),
    ("v", "uve"),
    ("w", "dobleuve"),
    ("x", "equis"),
    ("y", "ye"),
    ("z", "ceta"),
];

/// Small words that nobody stresses.
const WEAK: &[&str] = &[
    "el", "la", "los", "las", "lo", "le", "les", "de", "del", "al", "a", "en", "y", "e", "o", "u", "que", "se", "me",
    "te", "nos", "os", "mi", "tu", "su", "mis", "tus", "sus", "si", "con", "por", "sin", "para", "un", "como", "pero",
];

impl Sounds for Spanish {
    fn of(&self, text: &str) -> String {
        let text = written_out(text, &SIGNS, |word, _| super::find(WRITTEN_OUT, word));
        write(&in_words(&text, "es"), |word| {
            // Without a list only the letters tell an abbreviation: "FBI" has no vowel in the middle.
            let readable = |lower: &str| lower.chars().filter(|c| is_vowel(*c)).count() > 1 && lower.len() > 3;
            if let Some(letters) = super::abbreviation(word, readable) {
                return super::spell(&letters, |letter| super::find(LETTER_NAMES, letter).map(|name| say(name, false)));
            }
            let lower = plain(word, LETTERS).replace('\'', "");
            say(&lower, WEAK.contains(&lower.as_str()))
        })
    }
}

/// A sound, and whether it is the middle of a syllable.
struct Sound {
    text: &'static str,
    vowel: bool,
    accent: bool,
}

fn is_vowel(c: char) -> bool {
    "aeiouáéíóúü".contains(c)
}

/// The sounds of a word in small letters.
fn say(word: &str, weak: bool) -> String {
    let sounds = sounds(word);
    let vowels: Vec<usize> = (0..sounds.len()).filter(|at| sounds[*at].vowel).collect();
    let stressed = match vowels.iter().position(|at| sounds[*at].accent) {
        Some(accent) => accent,
        None if vowels.len() > 1 && word.ends_with(|c| is_vowel(c) || matches!(c, 'n' | 's')) => vowels.len() - 2,
        None => vowels.len().saturating_sub(1),
    };
    let mut out = String::new();
    for (at, sound) in sounds.iter().enumerate() {
        match vowels.iter().position(|vowel| *vowel == at) {
            Some(syllable) if syllable == stressed && !weak => out.push('ˈ'),
            Some(syllable) if syllable + 1 < stressed && syllable % 2 == 0 => out.push('ˌ'),
            _ => {}
        }
        out.push_str(sound.text);
    }
    out
}

fn sounds(word: &str) -> Vec<Sound> {
    let letters: Vec<char> = word.chars().collect();
    let mut out: Vec<Sound> = vec![];
    let mut at = 0;
    while at < letters.len() {
        let letter = letters[at];
        let next = letters.get(at + 1).copied().unwrap_or(' ');
        let before = at.checked_sub(1).map_or(' ', |at| letters[at]);
        let soft = |c: char| matches!(c, 'e' | 'i' | 'é' | 'í');
        // After a pause and after n or m, b, d and g are hard.
        let hard = before == ' ' || matches!(before, 'n' | 'm');
        let mut length = 1;
        let (text, vowel) = match (letter, next) {
            ('c', 'h') => {
                length = 2;
                ("tʃ", false)
            }
            ('s', 'h') => {
                length = 2;
                ("ʃ", false)
            }
            ('l', 'l') => {
                length = 2;
                ("ʎ", false)
            }
            ('r', 'r') => {
                length = 2;
                ("ɾɾ", false)
            }
            ('q', 'u') => {
                length = 2;
                ("k", false)
            }
            ('g', 'u') if letters.get(at + 2).is_some_and(|c| soft(*c)) => {
                length = 2;
                (if hard { "ɡ" } else { "ɣ" }, false)
            }
            ('i', c) if is_vowel(c) => ("j", false),
            ('u' | 'ü', c) if is_vowel(c) => ("w", false),
            ('i', _) if "aeoáéóu".contains(before) => ("ɪ", false),
            ('y', c) if !is_vowel(c) && is_vowel(before) => ("ɪ", false),
            ('u', _) if "aeoáéó".contains(before) => ("ʊ", false),
            ('a' | 'á', _) => ("a", true),
            ('e' | 'é', _) => ("e", true),
            ('i' | 'í', _) => ("i", true),
            ('y', c) if !is_vowel(c) => ("i", true),
            ('o' | 'ó', _) => ("o", true),
            ('u' | 'ú' | 'ü', _) => ("u", true),
            ('b' | 'v', _) => (if hard { "b" } else { "β" }, false),
            ('d', _) => (if hard { "d" } else { "ð" }, false),
            ('g', c) if soft(c) => ("x", false),
            ('g', _) => (if hard { "ɡ" } else { "ɣ" }, false),
            ('c', c) if soft(c) => ("θ", false),
            ('c' | 'k' | 'q', _) => ("k", false),
            ('j', _) => ("x", false),
            ('ñ', _) => ("ɲ", false),
            ('x', _) => ("ks", false),
            ('y', _) => ("ʝ", false),
            ('z', _) => ("θ", false),
            ('w', _) => ("w", false),
            ('r', _) if matches!(before, ' ' | 'n' | 'l' | 's') => ("ɾɾ", false),
            ('r', _) => ("ɾ", false),
            ('n', 'b' | 'v' | 'p' | 'm' | 'f') => ("m", false),
            ('n', 'g') => ("ŋ", false),
            ('f', _) => ("f", false),
            ('l', _) => ("l", false),
            ('m', _) => ("m", false),
            ('n', _) => ("n", false),
            ('p', _) => ("p", false),
            ('s', _) => ("s", false),
            ('t', _) => ("t", false),
            // The h is silent.
            _ => ("", false),
        };
        if !text.is_empty() {
            out.push(Sound { text, vowel, accent: "áéíóú".contains(letter) });
        }
        at += length;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_is_read_by_its_letters() {
        for (written, spoken) in [
            ("ciudad", "θjuðˈað"),
            ("guerra", "ɡˈeɾɾa"),
            ("pingüino", "piŋɡwˈino"),
            ("perro", "pˈeɾɾo"),
            ("rápido", "ɾɾˈapiðo"),
            ("llamar", "ʎamˈaɾ"),
            ("aeropuerto", "ˌaeɾopwˈeɾto"),
            ("champán", "tʃampˈan"),
            ("hoy", "ˈoɪ"),
            ("país", "paˈis"),
            ("exacto", "eksˈakto"),
            ("queso", "kˈeso"),
            ("jefe", "xˈefe"),
            ("envidia", "embˈiðja"),
        ] {
            assert_eq!(say(written, false), spoken, "{written}");
        }
    }

    #[test]
    fn sentences_become_sounds() {
        for (written, spoken) in [
            ("¿Qué haces? ¡Ven!", "kˈe ˈaθes? bˈen!"),
            ("El niño y la niña", "el nˈiɲo i la nˈiɲa"),
            ("la CIA, el FBI", "la θˌeˌiˈa, el ˌefebˌeˈi"),
            ("", ""),
            ("中文 …", ""),
        ] {
            assert_eq!(Spanish.of(written), spoken, "{written}");
        }
        assert_eq!(Spanish.of("El 21 %"), Spanish.of("El veintiuno por ciento"));
        assert_eq!(Spanish.of("Sr. Gómez & Sra. Ruiz"), Spanish.of("señor Gómez y señora Ruiz"));
        assert_eq!(Spanish.of("la 2ª vez"), Spanish.of("la segunda vez"));
    }
}
