//! Pronunciation from the letters, for words that no list has.

/// Where the letters of a rule stand.
#[derive(Clone, Copy)]
pub enum At {
    Anywhere,
    Start,
    End,
    /// Before one of these letters.
    Before(&'static str),
    /// Before any other letter, or at the end.
    NotBefore(&'static str),
    After(&'static str),
    /// Before a single consonant with a vowel behind it, where German vowels are long.
    Open(&'static str),
}

/// Letters, their place, and their sounds.
pub type Rule = (&'static str, At, &'static str);

/// Applies the first rule that fits at every place. A letter without a rule is silent.
pub fn apply(word: &str, rules: &[Rule]) -> String {
    let mut out = String::with_capacity(2 * word.len());
    let mut at = 0;
    while let Some(letter) = word[at..].chars().next() {
        let fits = |(letters, place, _): &&Rule| {
            let Some(after) = word[at..].strip_prefix(letters) else { return false };
            let next = after.chars().next();
            match place {
                At::Anywhere => true,
                At::Start => at == 0,
                At::End => after.is_empty(),
                At::Before(set) => next.is_some_and(|c| set.contains(c)),
                At::NotBefore(set) => !next.is_some_and(|c| set.contains(c)),
                At::After(set) => word[..at].ends_with(|c| set.contains(c)),
                At::Open(vowels) => {
                    next.is_some_and(|c| !vowels.contains(c))
                        && after.chars().nth(1).is_some_and(|c| vowels.contains(c))
                }
            }
        };
        match rules.iter().find(fits) {
            Some((letters, _, sounds)) => {
                out.push_str(sounds);
                at += letters.len();
            }
            None => at += letter.len_utf8(),
        }
    }
    out
}

/// Puts the stress before the first or the last of the vowels.
pub fn stress(sounds: &str, vowels: &str, last: bool) -> String {
    let is_vowel = |c: char| vowels.contains(c);
    let at = if last { sounds.rfind(is_vowel) } else { sounds.find(is_vowel) };
    match at {
        Some(at) => format!("{}ˈ{}", &sounds[..at], &sounds[at..]),
        None => sounds.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_rule_that_fits_wins() {
        let rules: &[Rule] = &[
            ("sch", At::Anywhere, "ʃ"),
            ("s", At::Before("ao"), "z"),
            ("s", At::Anywhere, "s"),
            ("a", At::Open("aeo"), "aː"),
            ("a", At::Anywhere, "a"),
            ("e", At::End, "ə"),
            ("n", At::Start, "N"),
            ("n", At::Anywhere, "n"),
        ];
        assert_eq!(apply("schasen", rules), "ʃaːsn");
        assert_eq!(apply("nase", rules), "Naːsə");
        assert_eq!(apply("sans", rules), "zans");
        assert_eq!(apply("", rules), "");
        assert_eq!(apply("中é", rules), "");
    }

    #[test]
    fn stress_stands_before_a_vowel() {
        assert_eq!(stress("banana", "a", false), "bˈanana");
        assert_eq!(stress("banana", "a", true), "bananˈa");
        assert_eq!(stress("bcd", "a", true), "bcd");
    }
}
