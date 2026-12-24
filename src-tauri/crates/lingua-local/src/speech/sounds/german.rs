//! German from a list of 280,000 words. Compounds are cut into words that are in it.

use super::rules::At::{After, Anywhere, Before, End, Open, Start};
use super::rules::{self, Rule};
use super::{Signs, Sounds, WordList, in_words, plain, write, written_out};
use crate::onnx;

pub struct German {
    list: WordList,
}

const SIGNS: Signs = Signs { and: "und", percent: "Prozent", plus: "plus", at: "ät" };

const WRITTEN_OUT: &[(&str, &str)] = &[
    ("z.b.", "zum Beispiel"),
    ("d.h.", "das heißt"),
    ("u.a.", "unter anderem"),
    ("usw.", "und so weiter"),
    ("bzw.", "beziehungsweise"),
    ("ca.", "circa"),
    ("dr.", "Doktor"),
    ("prof.", "Professor"),
    ("hr.", "Herr"),
    ("fr.", "Frau"),
    ("nr.", "Nummer"),
    ("st.", "Sankt"),
    ("str.", "Straße"),
];

/// Words that are missing in the list, or wrong.
const ADDED: &[(&str, &str)] = &[
    ("ok", "okˈeː"),
    ("okay", "okˈeː"),
    ("ä", "ˈɛː"),
    ("ät", "ɛt"),
    ("ö", "ˈøː"),
    ("ü", "ˈyː"),
    ("q", "kˈuː"),
    ("y", "ˈʏpsiːlɔn"),
    ("hm", "hm"),
    ("fenster", "fˈɛnstɜ"),
    ("hört", "hˈøːɾt"),
    ("facebook", "fˈeːsbʊk"),
    ("mcdonald", "mɛkdˈɔnalt"),
    ("whiskey", "vˈɪskiː"),
    ("team", "tˈiːm"),
    ("john", "dʒˈɔn"),
    ("nguyen", "nɡʊjˈɛn"),
    ("michael", "mˈɪçaːɛl"),
];

/// Small words that nobody stresses inside of a sentence.
const WEAK: &[&str] = &[
    "der", "die", "das", "den", "dem", "des", "ein", "eine", "einen", "einem", "einer", "und", "oder", "ich", "du",
    "er", "es", "sie", "wir", "ihr", "mich", "dich", "sich", "mir", "dir", "ihm", "ihn", "uns", "zu", "in", "im", "an",
    "am", "auf", "von", "vom", "mit", "bei", "für", "ist", "bin", "hat", "dass", "wie", "so",
];

const VOWELS: &str = "aeiouäöüy";
/// How a vowel sound can begin.
const VOWEL_SOUNDS: &str = "aeiouyɑɛɪɔʊʏøœə";

const RULES: &[Rule] = &[
    ("tsch", Anywhere, "tʃ"),
    ("sch", Anywhere, "ʃ"),
    ("chs", Anywhere, "ks"),
    ("ch", After("aou"), "x"),
    ("ch", Start, "k"),
    ("ch", Anywhere, "ç"),
    ("ck", Anywhere, "k"),
    ("ph", Anywhere, "f"),
    ("th", Anywhere, "t"),
    ("sh", Anywhere, "ʃ"),
    ("qu", Anywhere, "kv"),
    ("tz", Anywhere, "ts"),
    ("dt", Anywhere, "t"),
    ("ss", Anywhere, "s"),
    ("ß", Anywhere, "s"),
    ("sp", Start, "ʃp"),
    ("st", Start, "ʃt"),
    ("s", Before(VOWELS), "z"),
    ("s", Anywhere, "s"),
    ("zz", Anywhere, "ts"),
    ("z", Anywhere, "ts"),
    ("w", Anywhere, "v"),
    ("v", Anywhere, "f"),
    ("x", Anywhere, "ks"),
    ("ng", Anywhere, "ŋ"),
    ("nk", Anywhere, "ŋk"),
    ("c", Before("eiy"), "ts"),
    ("c", Anywhere, "k"),
    ("ei", Anywhere, "aɪ"),
    ("ai", Anywhere, "aɪ"),
    ("ey", Anywhere, "aɪ"),
    ("ay", Anywhere, "aɪ"),
    ("au", Anywhere, "aʊ"),
    ("äu", Anywhere, "ɔø"),
    ("eu", Anywhere, "ɔø"),
    ("ie", Anywhere, "iː"),
    ("ee", Anywhere, "eː"),
    ("aa", Anywhere, "ɑː"),
    ("oo", Anywhere, "oː"),
    ("ah", Anywhere, "ɑː"),
    ("eh", Anywhere, "eː"),
    ("ih", Anywhere, "iː"),
    ("oh", Anywhere, "oː"),
    ("uh", Anywhere, "uː"),
    ("äh", Anywhere, "ɛː"),
    ("öh", Anywhere, "øː"),
    ("üh", Anywhere, "yː"),
    ("ig", End, "ɪç"),
    ("er", End, "ɜ"),
    ("en", End, "ən"),
    ("el", End, "əl"),
    ("e", End, "ə"),
    ("a", End, "ɑː"),
    ("i", End, "iː"),
    ("o", End, "oː"),
    ("u", End, "uː"),
    ("a", Open(VOWELS), "ɑː"),
    ("e", Open(VOWELS), "eː"),
    ("i", Open(VOWELS), "iː"),
    ("o", Open(VOWELS), "oː"),
    ("u", Open(VOWELS), "uː"),
    ("ä", Open(VOWELS), "ɛː"),
    ("ö", Open(VOWELS), "øː"),
    ("ü", Open(VOWELS), "yː"),
    ("a", Anywhere, "a"),
    ("e", Anywhere, "ɛ"),
    ("i", Anywhere, "ɪ"),
    ("o", Anywhere, "ɔ"),
    ("u", Anywhere, "ʊ"),
    ("ä", Anywhere, "ɛ"),
    ("ö", Anywhere, "œ"),
    ("ü", Anywhere, "ʏ"),
    ("y", Anywhere, "ʏ"),
    ("b", Before("b"), ""),
    ("d", Before("d"), ""),
    ("f", Before("f"), ""),
    ("g", Before("g"), ""),
    ("l", Before("l"), ""),
    ("m", Before("m"), ""),
    ("n", Before("n"), ""),
    ("p", Before("p"), ""),
    ("r", Before("r"), ""),
    ("t", Before("t"), ""),
    ("b", End, "p"),
    ("d", End, "t"),
    ("g", End, "k"),
    ("b", Anywhere, "b"),
    ("d", Anywhere, "d"),
    ("f", Anywhere, "f"),
    ("g", Anywhere, "ɡ"),
    ("h", Anywhere, "h"),
    ("j", Anywhere, "j"),
    ("k", Anywhere, "k"),
    ("l", Anywhere, "l"),
    ("m", Anywhere, "m"),
    ("n", Anywhere, "n"),
    ("p", Anywhere, "p"),
    ("r", Anywhere, "ɾ"),
    ("t", Anywhere, "t"),
];

impl Sounds for German {
    fn of(&self, text: &str) -> String {
        let text = written_out(text, &SIGNS, |word, _| super::find(WRITTEN_OUT, word));
        write(&in_words(&text, "de"), |word| self.word(word))
    }
}

impl German {
    pub fn new() -> onnx::Result<Self> {
        Ok(Self { list: WordList::packed(include_bytes!("../../../assets/german.txt.gz"))? })
    }

    fn word(&self, word: &str) -> String {
        let lower = plain(word, "äöüß").replace('\'', "");
        if let Some(letters) = super::abbreviation(word, |_| self.known(&lower).is_some()) {
            return super::spell(&letters, |letter| self.known(letter));
        }
        if WEAK.contains(&lower.as_str()) {
            return self.known(&lower).unwrap_or_default().replace(['ˈ', 'ˌ'], "");
        }
        self.known(&lower)
            .or_else(|| self.compound(&lower))
            .unwrap_or_else(|| rules::stress(&rules::apply(&lower, RULES), VOWEL_SOUNDS, false))
    }

    fn known(&self, word: &str) -> Option<String> {
        self.listed(word).or_else(|| {
            // "Annas", and "gehts" for "geht's".
            let stem = word.strip_suffix('s').filter(|stem| stem.chars().count() > 2)?;
            Some(self.listed(stem)? + "s")
        })
    }

    fn listed(&self, word: &str) -> Option<String> {
        super::find(ADDED, word).map(str::to_owned).or_else(|| self.list.sounds(word))
    }

    /// The fewest known words that make up a long one, with an s between them where German has one.
    fn compound(&self, word: &str) -> Option<String> {
        const SHORTEST: usize = 3;
        // For every position: how many words there are before it, and their sounds.
        let mut best: Vec<Option<(usize, String)>> = vec![None; word.len() + 1];
        best[0] = Some((0, String::new()));
        for end in SHORTEST..=word.len() {
            for start in 0..=end - SHORTEST {
                let Some((count, before)) = best[start].clone() else { continue };
                if best[end].as_ref().is_some_and(|(least, _)| *least <= count + 1) {
                    continue;
                }
                let Some(part) = word.get(start..end) else { continue };
                let linked = part.strip_suffix('s').filter(|part| end < word.len() && part.len() > SHORTEST);
                let sounds = self.listed(part).or_else(|| Some(self.listed(linked?)? + "s"));
                let Some(sounds) = sounds else { continue };
                let sounds = if count > 0 { sounds.replace('ˈ', "ˌ") } else { sounds };
                best[end] = Some((count + 1, before + &sounds));
            }
        }
        best.pop()?.map(|(_, sounds)| sounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(cases: &[(&str, &str)]) {
        let german = German::new().unwrap();
        for (written, spoken) in cases {
            assert_eq!(german.of(written), *spoken, "{written}");
        }
    }

    #[test]
    fn words_come_from_the_list() {
        check(&[
            ("Heute, Straße!", "hˈɔøtə, ʃtɾˈɑːsə!"),
            ("ich habe Zeit", "ɪç hɑːbə tsˈaɪt"),
            ("Wie geht's?", "viː ɡˈeːts?"),
            ("", ""),
            ("中文 …", ""),
        ]);
    }

    #[test]
    fn unknown_words_are_cut_or_read_by_their_letters() {
        let german = German::new().unwrap();
        assert_eq!(german.compound("fensterhund").as_deref(), Some("fˈɛnstɜhˌʊnt"));
        assert_eq!(german.compound("xyz"), None);
        check(&[("Nguyen", "nɡʊjˈɛn"), ("Schmidtke", "ʃmˈɪtkə")]);
    }

    #[test]
    fn numbers_and_abbreviations_are_spoken() {
        let german = German::new().unwrap();
        assert_eq!(german.of("21 %"), german.of("einundzwanzig Prozent"));
        assert_eq!(german.of("am 3. März"), german.of("am dritten März"));
        assert_eq!(german.of("am 15. Mai"), german.of("am fünfzehnten Mai"));
        assert_eq!(german.of("Dr. Bauer, z.B. BMW"), german.of("Doktor Bauer, zum Beispiel BMW"));
        assert_eq!(german.of("BMW ist da"), "bˌeːˌɛmvˈeː ɪst dɑː");
    }
}
