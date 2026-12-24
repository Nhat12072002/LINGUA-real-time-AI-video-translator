//! Vietnamese names for English voices. They are frequent in translated films, and an English
//! reader would make nonsense of them.

use crate::speech::icu;

const BEGINNINGS: &[(&str, &str)] = &[
    ("ngh", "n"),
    ("ng", "n"),
    ("nh", "nj"),
    ("ch", "ʧ"),
    ("tr", "ʧ"),
    ("th", "t"),
    ("ph", "f"),
    ("kh", "k"),
    ("gh", "ɡ"),
    ("gi", "z"),
    ("qu", "kw"),
    ("đ", "d"),
    ("b", "b"),
    ("c", "k"),
    ("d", "z"),
    ("g", "ɡ"),
    ("h", "h"),
    ("k", "k"),
    ("l", "l"),
    ("m", "m"),
    ("n", "n"),
    ("p", "p"),
    ("r", "ɹ"),
    ("s", "s"),
    ("t", "t"),
    ("v", "v"),
    ("x", "s"),
];

/// Written without tones. The second column is the sound before a consonant, the third one at the end.
const VOWELS: &[(&str, &str, &str)] = &[
    ("uyê", "wˈiə", "wˈiə"),
    ("uye", "wˈiə", "wˈiə"),
    ("iêu", "iˈu", "iˈu"),
    ("ieu", "iˈu", "iˈu"),
    ("yêu", "iˈu", "iˈu"),
    ("ươi", "uˈi", "uˈi"),
    ("uôi", "uˈi", "uˈi"),
    ("oai", "wˈI", "wˈI"),
    ("oay", "wˈI", "wˈI"),
    ("uây", "wˈA", "wˈA"),
    ("ai", "ˈI", "ˈI"),
    ("ay", "ˈI", "ˈI"),
    ("ây", "ˈA", "ˈA"),
    ("ao", "ˈW", "ˈW"),
    ("au", "ˈW", "ˈW"),
    ("âu", "ˈO", "ˈO"),
    ("eo", "ˈAO", "ˈAO"),
    ("êu", "ˈAu", "ˈAu"),
    ("iu", "ˈiu", "ˈiu"),
    ("ưu", "ˈiu", "ˈiu"),
    ("oi", "ˈY", "ˈY"),
    ("ôi", "ˈY", "ˈY"),
    ("ơi", "ˈʌi", "ˈʌi"),
    ("ui", "ˈui", "ˈui"),
    ("ưi", "ˈui", "ˈui"),
    ("ia", "ˈiə", "ˈiə"),
    ("iê", "iˈɛ", "iˈɛ"),
    ("ie", "iˈɛ", "iˈɛ"),
    ("yê", "iˈɛ", "iˈɛ"),
    ("ye", "iˈɛ", "iˈɛ"),
    ("oa", "wˈɑ", "wˈɑ"),
    ("oă", "wˈæ", "wˈɑ"),
    ("oe", "wˈɛ", "wˈɛ"),
    ("ua", "wˈɑ", "ˈuə"),
    ("uâ", "wˈʌ", "wˈʌ"),
    ("uê", "wˈA", "wˈA"),
    ("ue", "wˈA", "wˈA"),
    ("uô", "ˈuə", "ˈuə"),
    ("uo", "ˈuə", "ˈuə"),
    ("uơ", "wˈʌ", "wˈʌ"),
    ("ưa", "ˈuə", "ˈuə"),
    ("ươ", "ˈuə", "ˈuə"),
    ("uy", "wˈi", "wˈi"),
    ("a", "ˈɑ", "ˈɑ"),
    ("ă", "ˈæ", "ˈɑ"),
    ("â", "ˈʌ", "ˈʌ"),
    ("e", "ˈɛ", "ˈɛ"),
    ("ê", "ˈA", "ˈA"),
    ("i", "ˈɪ", "ˈi"),
    ("y", "ˈɪ", "ˈi"),
    ("o", "ˈɔ", "ˈɔ"),
    ("ô", "ˈO", "ˈO"),
    ("ơ", "ˈʌ", "ˈʌ"),
    ("u", "ˈʊ", "ˈu"),
    ("ư", "ˈʊ", "ˈu"),
];

const ENDINGS: &[(&str, &str)] = &[
    ("", ""),
    ("c", "k"),
    ("ch", "k"),
    ("k", "k"),
    ("m", "m"),
    ("n", "n"),
    ("ng", "ŋ"),
    ("nh", "n"),
    ("p", "p"),
    ("t", "t"),
];

/// True when the word has accents that only Vietnamese uses, as in "Hương" or "Nguyễn".
pub fn is_vietnamese(word: &str) -> bool {
    let apart = icu::decompose(&word.to_lowercase());
    // The horn, the hook and the dot below, and a tone on top of a circumflex or a breve.
    let tone = |c: char| matches!(c, '\u{300}' | '\u{301}' | '\u{303}' | '\u{309}' | '\u{323}');
    let marks: Vec<char> = apart.chars().collect();
    marks.iter().any(|c| matches!(c, 'đ' | '\u{31b}' | '\u{309}' | '\u{323}'))
        || marks.windows(2).any(|w| {
            matches!(w[0], '\u{302}' | '\u{306}') && tone(w[1]) || tone(w[0]) && matches!(w[1], '\u{302}' | '\u{306}')
        })
}

/// The sounds that come closest in American English, if the word is one Vietnamese syllable.
pub fn sounds(word: &str) -> Option<String> {
    let lower = word.to_lowercase();
    let tones = |c: &char| !matches!(c, '\u{300}' | '\u{301}' | '\u{303}' | '\u{309}' | '\u{323}');
    let plain = icu::compose(&icu::decompose(&lower).chars().filter(tones).collect::<String>());
    match plain.as_str() {
        // The most frequent family name has an English pronunciation of its own.
        "nguyên" | "nguyen" => return Some("nwˈɪn".into()),
        "" => return None,
        _ => {}
    }
    // "gì" and "giêng" share their i.
    let beginning = BEGINNINGS.iter().find(|(written, _)| {
        plain.strip_prefix(written).is_some_and(|rest| rest.starts_with(|c: char| !"bcghklmnpqtr".contains(c)))
    });
    let (rest, mut spoken) = match beginning {
        // Without accents nobody can tell d from đ. English readers say d.
        Some((written @ "d", _)) if lower == plain && plain.is_ascii() => (&plain[written.len()..], "d".to_owned()),
        Some((written, sound)) => (&plain[written.len()..], (*sound).to_owned()),
        None => (&plain[..], String::new()),
    };
    let (vowel, ending, closed, open) = VOWELS.iter().find_map(|(written, closed, open)| {
        let ending = rest.strip_prefix(written)?;
        let (_, ending) = ENDINGS.iter().find(|(written, _)| *written == ending)?;
        Some((*written, *ending, *closed, *open))
    })?;
    spoken.push_str(match (vowel, ending) {
        ("a", "k") if rest.ends_with("ch") => "ˈæ",
        (_, "") => open,
        _ => closed,
    });
    spoken.push_str(ending);
    Some(spoken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_letters_are_noticed() {
        assert!(["Nguyễn", "Hương", "Đà", "Trần", "Bảo", "Lực"].iter().all(|w| is_vietnamese(w)));
        assert!(!["Renée", "café", "Zoë", "Chloe", "São", "tête", "Hà"].iter().any(|w| is_vietnamese(w)));
    }

    #[test]
    fn a_syllable_gets_english_sounds() {
        for (name, spoken) in [
            ("Nguyễn", "nwˈɪn"),
            ("Hương", "hˈuəŋ"),
            ("Đà", "dˈɑ"),
            ("Nẵng", "nˈæŋ"),
            ("Minh", "mˈɪn"),
            ("Duc", "dˈʊk"),
            ("Dũng", "zˈʊŋ"),
            ("Quang", "kwˈɑŋ"),
            ("Thủy", "twˈi"),
            ("Phạm", "fˈɑm"),
            ("Khánh", "kˈɑn"),
            ("An", "ˈɑn"),
        ] {
            assert_eq!(sounds(name).as_deref(), Some(spoken), "{name}");
        }
        for other in ["", "Hermione", "John", "Smith", "b", "Đ", "中"] {
            assert_eq!(sounds(other), None, "{other}");
        }
    }
}
