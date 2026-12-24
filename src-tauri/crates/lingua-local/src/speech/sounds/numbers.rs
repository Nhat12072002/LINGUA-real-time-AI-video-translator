//! Digits in words, for voices that cannot read them.

use crate::sentences::GERMAN_MONTHS;
use crate::speech::icu;

const SPANISH_ORDER: [&str; 10] =
    ["primer", "segund", "tercer", "cuart", "quint", "sext", "séptim", "octav", "noven", "décim"];

/// Every number of `text` in words. Large numbers, dates and units were written out before.
pub fn in_words(text: &str, language: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if !first.is_ascii_digit() {
            // "A4"
            let end = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
            out.push_str(&rest[..end]);
            if end < rest.len() && out.ends_with(char::is_alphabetic) {
                out.push(' ');
            }
            rest = &rest[end..];
            continue;
        }
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let digits = &rest[..end];
        rest = &rest[end..];
        let spell = |number: f64| icu::spell(number, language, false).unwrap_or_default();
        match digits.parse::<u32>().ok().and_then(|number| ordinal(number, rest, language)) {
            Some((words, after)) => {
                out.push_str(&words);
                rest = after;
            }
            None if digits.len() > 15 || digits.len() > 1 && digits.starts_with('0') => {
                let names: Vec<String> = digits.bytes().map(|digit| spell(f64::from(digit - b'0'))).collect();
                out.push_str(&names.join(" "));
            }
            None => out.push_str(&spell(digits.parse().unwrap_or(0.0))),
        }
        if rest.starts_with(char::is_alphabetic) {
            out.push(' ');
        }
    }
    out
}

/// "3. März", "2e" and "1ª": the words, and the text behind them.
fn ordinal<'a>(number: u32, after: &'a str, language: &str) -> Option<(String, &'a str)> {
    let words = || icu::spell(f64::from(number), language, false);
    match language {
        "de" => {
            let rest = after.strip_prefix(". ")?;
            GERMAN_MONTHS.iter().find(|month| rest.starts_with(**month))?;
            let word = match number {
                1 => "ersten".into(),
                3 => "dritten".into(),
                7 => "siebten".into(),
                8 => "achten".into(),
                _ => words()? + if number < 20 { "ten" } else { "sten" },
            };
            Some((word, &after[1..]))
        }
        "fr" => {
            let ending = after.find(|c: char| !c.is_alphabetic()).unwrap_or(after.len());
            let word = match (number, &after[..ending]) {
                (1, "er") => "premier".into(),
                (1, "re" | "ère") => "première".into(),
                (_, "e" | "ème" | "eme") => {
                    let words = words()?;
                    match words.strip_suffix('e').or_else(|| words.strip_suffix('f').filter(|w| w.ends_with("neu"))) {
                        Some(start) if words.ends_with('f') => format!("{start}vième"),
                        Some(start) => format!("{start}ième"),
                        None if words.ends_with('q') => words + "uième",
                        None => words + "ième",
                    }
                }
                _ => return None,
            };
            Some((word, &after[ending..]))
        }
        "es" => {
            let sign = after.trim_start_matches('.');
            let ending = if sign.starts_with('º') { "o" } else { sign.starts_with('ª').then_some("a")? };
            let start = SPANISH_ORDER.get((number as usize).checked_sub(1)?)?;
            Some((format!("{start}{ending}"), &sign['º'.len_utf8()..]))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_become_words() {
        for (language, written, spoken) in [
            ("de", "Um 8 Uhr 30, Raum A4", "Um acht Uhr dreißig, Raum A vier"),
            ("de", "am 1. Mai, am 21. Juni", "am ersten Mai, am einundzwanzigsten Juni"),
            ("de", "Es sind 3. Nein.", "Es sind drei. Nein."),
            ("fr", "le 1er, la 1re, la 9e, 5ème", "le premier, la première, la neuvième, cinquième"),
            ("fr", "4e et 21e", "quatrième et vingt-et-unième"),
            ("es", "1º, 2ª, 3.ª, 16", "primero, segunda, tercera, dieciséis"),
            ("es", "007", "cero cero siete"),
            ("fr", "", ""),
        ] {
            assert_eq!(in_words(written, language), spoken, "{written}");
        }
        assert!(!in_words(&"9".repeat(40), "de").contains(|c: char| c.is_ascii_digit()));
    }
}
