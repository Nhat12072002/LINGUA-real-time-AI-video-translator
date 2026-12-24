//! French from a list of 90,000 words, with the consonants that are only heard before a vowel.

use super::rules::At::{Anywhere, Before, End, NotBefore, Start};
use super::rules::{self, Rule};
use super::{Signs, Sounds, WordList, in_words, plain, words, write, written_out};
use crate::onnx;

pub struct French {
    list: WordList,
}

const LETTERS: &str = "àâçéèêëîïôùûüÿœæ";
const SIGNS: Signs = Signs { and: "et", percent: "pour cent", plus: "plus", at: "arobase" };

const WRITTEN_OUT: &[(&str, &str)] = &[
    ("m.", "monsieur"),
    ("mm.", "messieurs"),
    ("mme", "madame"),
    ("mme.", "madame"),
    ("mlle", "mademoiselle"),
    ("mlle.", "mademoiselle"),
    ("dr", "docteur"),
    ("dr.", "docteur"),
    ("pr.", "professeur"),
    ("st.", "saint"),
    ("etc.", "et cetera"),
    ("c.-à-d.", "c'est-à-dire"),
];

/// Small words as they sound before a consonant, and words that are missing or wrong in the list.
const ADDED: &[(&str, &str)] = &[
    ("le", "lə"),
    ("la", "la"),
    ("les", "le"),
    ("je", "ʒə"),
    ("de", "də"),
    ("des", "de"),
    ("ce", "sə"),
    ("ces", "se"),
    ("se", "sə"),
    ("ses", "se"),
    ("me", "mə"),
    ("mes", "me"),
    ("te", "tə"),
    ("tes", "te"),
    ("ne", "nə"),
    ("que", "kə"),
    ("un", "œ̃"),
    ("en", "ɑ̃"),
    ("on", "ɔ̃"),
    ("est", "ɛ"),
    ("ils", "il"),
    ("elles", "ɛl"),
    ("aux", "o"),
    ("tous", "tu"),
    ("fils", "fˈis"),
    ("ok", "okˈɛ"),
    ("okay", "okˈɛ"),
    ("cetera", "seteʁˈa"),
    ("otan", "otˈɑ̃"),
    ("onu", "onˈy"),
    ("john", "dʒˈɔn"),
    ("nguyen", "nɡwijˈɛn"),
    // What is left of "a-t-il", "l'ami" and "qu'il".
    ("t", "t"),
    ("d", "d"),
    ("l", "l"),
    ("j", "ʒ"),
    ("c", "s"),
    ("s", "s"),
    ("m", "m"),
    ("n", "n"),
    ("qu", "k"),
    ("jusqu", "ʒysk"),
    ("lorsqu", "lɔʁsk"),
    ("puisqu", "pyisk"),
    ("quelqu", "kɛlk"),
];

/// The consonant that is heard between these words and a vowel.
const LINKS: &[(&str, &[&str])] = &[
    (
        "z",
        &[
            "les",
            "des",
            "ces",
            "mes",
            "tes",
            "ses",
            "nos",
            "vos",
            "leurs",
            "nous",
            "vous",
            "ils",
            "elles",
            "aux",
            "deux",
            "trois",
            "six",
            "dix",
            "très",
            "sans",
            "chez",
            "dans",
            "plus",
            "plusieurs",
            "quelques",
            "autres",
            "petits",
            "petites",
            "grands",
            "grandes",
            "bons",
            "bonnes",
        ],
    ),
    ("n", &["un", "mon", "ton", "son", "en", "on", "aucun", "bien", "rien"]),
    ("t", &["est", "c'est", "quand", "grand", "petit", "tout", "sont", "ont", "vingt", "cent"]),
];
/// Most words with h link as if it was not there. These do not.
const NO_LINK: &[&str] = &[
    "haut",
    "haute",
    "hauts",
    "hautes",
    "héros",
    "honte",
    "haine",
    "hasard",
    "hors",
    "huit",
    "huitième",
    "onze",
    "onzième",
    "hall",
    "handicapé",
    "hibou",
    "hockey",
    "homard",
    "hurler",
    "oui",
    "ouais",
    "hein",
    "hé",
    "ho",
    "ha",
    "hollande",
    "hongrie",
    "harcèlement",
    "hache",
    "haie",
    "halte",
    "hamburger",
    "hanche",
    "hérisson",
    "housse",
];

const VOWELS: &str = "aeiouyéèêëàâîïôùûüœ";
const SOFT: &str = "eiyéèêëîï";
const VOWEL_SOUNDS: &str = "aeiouyɑɛɔøœ";

const RULES: &[Rule] = &[
    ("eaux", End, "o"),
    ("eau", Anywhere, "o"),
    ("aux", End, "o"),
    ("au", Anywhere, "o"),
    ("oin", NotBefore(VOWELS), "wɛ̃"),
    ("oy", Before(VOWELS), "waj"),
    ("oi", Anywhere, "wa"),
    ("ou", Anywhere, "u"),
    ("où", Anywhere, "u"),
    ("oo", Anywhere, "u"),
    ("ain", NotBefore(VOWELS), "ɛ̃"),
    ("ein", NotBefore(VOWELS), "ɛ̃"),
    ("ien", NotBefore(VOWELS), "jɛ̃"),
    ("aille", Anywhere, "aj"),
    ("eille", Anywhere, "ɛj"),
    ("ouille", Anywhere, "uj"),
    ("ail", End, "aj"),
    ("eil", End, "ɛj"),
    ("euil", Anywhere, "œj"),
    ("ill", Before(VOWELS), "ij"),
    ("ai", Anywhere, "ɛ"),
    ("ay", Anywhere, "ɛ"),
    ("ei", Anywhere, "ɛ"),
    ("œu", Anywhere, "œ"),
    ("eu", Anywhere, "ø"),
    ("an", NotBefore("aeiouyéèên"), "ɑ̃"),
    ("am", Before("bp"), "ɑ̃"),
    ("en", NotBefore("aeiouyéèên"), "ɑ̃"),
    ("em", Before("bp"), "ɑ̃"),
    ("in", NotBefore("aeiouyéèên"), "ɛ̃"),
    ("im", Before("bp"), "ɛ̃"),
    ("yn", NotBefore("aeiouyéèên"), "ɛ̃"),
    ("on", NotBefore("aeiouyéèên"), "ɔ̃"),
    ("om", Before("bp"), "ɔ̃"),
    ("un", NotBefore("aeiouyéèên"), "œ̃"),
    ("er", End, "e"),
    ("ez", End, "e"),
    ("ent", End, ""),
    ("es", End, ""),
    ("e", End, ""),
    ("ch", Anywhere, "ʃ"),
    ("sh", Anywhere, "ʃ"),
    ("ph", Anywhere, "f"),
    ("th", Anywhere, "t"),
    ("gn", Anywhere, "ɲ"),
    ("qu", Anywhere, "k"),
    ("gu", Before(SOFT), "ɡ"),
    ("ge", Before("aou"), "ʒ"),
    ("g", Before(SOFT), "ʒ"),
    ("sc", Before(SOFT), "s"),
    ("cc", Before(SOFT), "ks"),
    ("c", Before(SOFT), "s"),
    ("ck", Anywhere, "k"),
    ("ç", Anywhere, "s"),
    ("tion", Anywhere, "sjɔ̃"),
    ("ss", Anywhere, "s"),
    // Doubled letters sound once.
    ("b", Before("b"), ""),
    ("c", Before("c"), ""),
    ("d", Before("d"), ""),
    ("f", Before("f"), ""),
    ("g", Before("g"), ""),
    ("l", Before("l"), ""),
    ("m", Before("m"), ""),
    ("n", Before("n"), ""),
    ("p", Before("p"), ""),
    ("r", Before("r"), ""),
    ("t", Before("t"), ""),
    ("z", Before("z"), ""),
    // Silent at the end.
    ("ds", End, ""),
    ("ts", End, ""),
    ("ps", End, ""),
    ("d", End, ""),
    ("p", End, ""),
    ("s", End, ""),
    ("t", End, ""),
    ("x", End, ""),
    ("y", Before(VOWELS), "j"),
    ("i", Before(VOWELS), "j"),
    ("s", Start, "s"),
    ("s", Before(VOWELS), "z"),
    ("a", Anywhere, "a"),
    ("à", Anywhere, "a"),
    ("â", Anywhere, "a"),
    ("b", Anywhere, "b"),
    ("c", Anywhere, "k"),
    ("d", Anywhere, "d"),
    ("e", Before("bcdfgjklmnpqrstvwxz"), "ɛ"),
    ("e", Anywhere, "ə"),
    ("é", Anywhere, "e"),
    ("è", Anywhere, "ɛ"),
    ("ê", Anywhere, "ɛ"),
    ("ë", Anywhere, "ɛ"),
    ("f", Anywhere, "f"),
    ("g", Anywhere, "ɡ"),
    ("i", Anywhere, "i"),
    ("î", Anywhere, "i"),
    ("ï", Anywhere, "i"),
    ("j", Anywhere, "ʒ"),
    ("k", Anywhere, "k"),
    ("l", Anywhere, "l"),
    ("m", Anywhere, "m"),
    ("n", Anywhere, "n"),
    ("o", Anywhere, "o"),
    ("ô", Anywhere, "o"),
    ("œ", Anywhere, "œ"),
    ("p", Anywhere, "p"),
    ("q", Anywhere, "k"),
    ("r", Anywhere, "ʁ"),
    ("s", Anywhere, "s"),
    ("t", Anywhere, "t"),
    ("u", Anywhere, "y"),
    ("ù", Anywhere, "y"),
    ("û", Anywhere, "y"),
    ("ü", Anywhere, "y"),
    ("v", Anywhere, "v"),
    ("w", Anywhere, "w"),
    ("x", Anywhere, "ks"),
    ("y", Anywhere, "i"),
    ("z", Anywhere, "z"),
];

impl Sounds for French {
    fn of(&self, text: &str) -> String {
        let text = written_out(text, &SIGNS, |word, _| super::find(WRITTEN_OUT, word));
        let text = in_words(&text, "fr");
        let words = words(&text);
        let mut at = 0;
        write(&text, |word| {
            at += 1;
            let sounds = self.word(word);
            match words.get(at).and_then(|next| self.link(word, next)) {
                Some(consonant) if !sounds.is_empty() => sounds + consonant,
                _ => sounds,
            }
        })
    }
}

impl French {
    pub fn new() -> onnx::Result<Self> {
        Ok(Self { list: WordList::packed(include_bytes!("../../../assets/french.txt.gz"))? })
    }

    fn link(&self, word: &str, next: &str) -> Option<&'static str> {
        let (word, next) = (plain(word, LETTERS), plain(next, LETTERS));
        let (consonant, _) = LINKS.iter().find(|(_, words)| words.contains(&word.as_str()))?;
        let vowel = next.starts_with(|c| c == 'h' || VOWELS.contains(c) && c != 'y');
        (vowel && next.len() > 1 && !NO_LINK.contains(&next.as_str())).then_some(*consonant)
    }

    fn word(&self, word: &str) -> String {
        let lower = plain(word, LETTERS);
        if let Some(letters) = super::abbreviation(word, |_| self.known(&lower).is_some()) {
            return super::spell(&letters, |letter| self.list.sounds(letter));
        }
        if let Some(known) = self.known(&lower) {
            return known;
        }
        // "l'arbre" and "qu'on".
        if let Some((before, after)) = lower.split_once('\'') {
            let before = self.known(before).unwrap_or_else(|| rules::apply(before, RULES));
            return before + &self.word(after);
        }
        rules::stress(&rules::apply(&lower, RULES), VOWEL_SOUNDS, true)
    }

    fn known(&self, word: &str) -> Option<String> {
        super::find(ADDED, word).map(str::to_owned).or_else(|| self.list.sounds(word)).or_else(|| {
            // The s of a plural is silent.
            self.list.sounds(word.strip_suffix('s').filter(|word| word.len() > 2)?)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(cases: &[(&str, &str)]) {
        let french = French::new().unwrap();
        for (written, spoken) in cases {
            assert_eq!(french.of(written), *spoken, "{written}");
        }
    }

    #[test]
    fn words_come_from_the_list() {
        check(&[
            ("Oui, la maison !", "wˌi, la mɛzˈɔ̃!"),
            ("l'arbre", "lˈaʁbʁ"),
            ("l’oignon", "loɲˈɔ̃"),
            ("", ""),
            ("中文 …", ""),
        ]);
    }

    #[test]
    fn consonants_are_heard_before_a_vowel() {
        check(&[
            ("les amis", "lez amˈi"),
            ("les maisons", "le mɛzˈɔ̃"),
            ("un homme", "œ̃n ˈɔm"),
            ("les héros", "le eʁˈo"),
            ("Que va-t-il", "kə vˈa t il"),
        ]);
    }

    #[test]
    fn unknown_words_are_read_by_their_letters() {
        check(&[("Chardonneau", "ʃaʁdonˈo"), ("Bredin", "bʁɛdˈɛ̃"), ("Nguyen", "nɡwijˈɛn")]);
    }

    #[test]
    fn numbers_and_abbreviations_are_spoken() {
        let french = French::new().unwrap();
        assert_eq!(french.of("21 %"), french.of("vingt et un pour cent"));
        assert_eq!(french.of("le 1er mai, la 2e fois"), french.of("le premier mai, la deuxième fois"));
        assert_eq!(french.of("Mme Dupont"), french.of("madame Dupont"));
        assert_eq!(french.of("la BNP"), "la bˌeˌɛnpˈe");
    }
}
