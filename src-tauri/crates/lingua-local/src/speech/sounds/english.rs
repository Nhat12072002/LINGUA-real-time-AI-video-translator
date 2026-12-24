//! English from a list of 180,000 words, in the letters of the Paradee and Kokoro voices.
//! Rules, names and a small network cover the words that are not in it.

use super::guess::Guesser;
use super::{Signs, Sounds, WordList, find, plain, vietnamese_names, words, write, written_out};
use crate::onnx;
use crate::speech::icu;
use std::path::Path;
use std::sync::Arc;

/// The American and the British pronunciation from the files in `folder`.
pub fn english_accents(folder: &Path) -> onnx::Result<[Arc<dyn Sounds>; 2]> {
    let guesser = Arc::new(Guesser::read(&folder.join("checkpoint20.npz"))?);
    let american = English::read(&folder.join("lexicon-us-en.txt"), false, guesser.clone())?;
    let british = English::read(&folder.join("lexicon-gb-en.txt"), true, guesser)?;
    Ok([Arc::new(american), Arc::new(british)])
}

struct English {
    list: WordList,
    british: bool,
    guesser: Arc<Guesser>,
}

const SIGNS: Signs = Signs { and: "and", percent: "percent", plus: "plus", at: "at" };

const WRITTEN_OUT: &[(&str, &str)] = &[
    ("mr.", "mister"),
    ("mrs.", "missus"),
    ("ms.", "miz"),
    ("dr.", "doctor"),
    ("prof.", "professor"),
    ("jr.", "junior"),
    ("sr.", "senior"),
    ("gen.", "general"),
    ("col.", "colonel"),
    ("capt.", "captain"),
    ("lt.", "lieutenant"),
    ("sgt.", "sergeant"),
    ("inc.", "incorporated"),
    ("ltd.", "limited"),
    ("vs.", "versus"),
    ("vs", "versus"),
    ("etc.", "et cetera"),
    ("etc", "et cetera"),
    ("e.g.", "for example"),
    ("i.e.", "that is"),
    ("approx.", "approximately"),
    ("dept.", "department"),
    ("ph.d.", "P H D"),
    ("lbs", "pounds"),
    ("ft", "feet"),
    ("w/", "with"),
];

/// Words that are missing in the list, or wrong.
const ADDED: &[(&str, &str)] = &[
    ("aah", "ˈɑ"),
    ("em", "əm"),
    ("aww", "ˈɔ"),
    ("hehe", "hˈihi"),
    ("shh", "ʃʃ"),
    ("miz", "mˈɪz"),
    ("missus", "mˈɪsᵻz"),
    ("iphone", "ˈIfˌOn"),
    ("wifi", "wˈIfˌI"),
    ("covid", "kˈOvɪd"),
    ("beyonce", "biˈɑnsˌA"),
    ("joaquin", "wɑkˈin"),
    ("keanu", "kiˈɑnu"),
    ("saoirse", "sˈɪɹʃə"),
    ("siobhan", "ʃəvˈɔn"),
];

/// Abbreviations that look like a word when they are written in small letters.
const SPELLED: &[&str] = &["US", "IT", "ID", "AI", "AM", "PM", "ER", "UN", "EU", "PI", "LA", "ET", "MIT", "MIA"];

/// Words before a verb.
const VERB_SIGNS: &[&str] = &[
    "to",
    "i",
    "you",
    "we",
    "they",
    "will",
    "would",
    "can",
    "could",
    "can't",
    "cannot",
    "couldn't",
    "don't",
    "didn't",
    "doesn't",
    "won't",
    "wouldn't",
    "shouldn't",
    "should",
    "must",
    "may",
    "might",
    "let's",
    "i'll",
    "you'll",
    "we'll",
    "they'll",
    "he'll",
    "she'll",
    "it'll",
    "please",
    "i'd",
    "you'd",
    "we'd",
    "they'd",
    "did",
    "do",
    "gonna",
    "gotta",
    "wanna",
];
/// Words before a noun.
const NOUN_SIGNS: &[&str] = &[
    "a", "an", "the", "my", "your", "his", "her", "our", "their", "its", "this", "that", "these", "those", "no", "any",
    "some", "of", "in", "one", "another", "every", "each", "what",
];
const LIVE_SHOW: &[&str] = &[
    "a",
    "the",
    "go",
    "goes",
    "going",
    "went",
    "broadcast",
    "broadcasting",
    "streaming",
    "stream",
    "are",
    "we're",
    "is",
    "it's",
    "you're",
];
const SEVERAL_LIVES: &[&str] = &[
    "our", "your", "their", "the", "of", "many", "two", "three", "nine", "both", "all", "these", "those", "human",
    "innocent", "save", "saved", "saves", "saving", "own", "past", "other", "new", "more", "several", "million",
    "thousand", "hundred", "people's", "private", "ruined", "changed", "risk", "risked", "risking",
];
const HAVE_READ: &[&str] = &[
    "have", "has", "had", "haven't", "hasn't", "hadn't", "i've", "you've", "we've", "they've", "was", "were", "been",
    "be", "is", "are", "already", "just", "ever", "never", "he", "she",
];
const IS_CONTENT: &[&str] = &["am", "i'm", "is", "are", "was", "were", "be", "feel", "feels", "quite", "perfectly"];

/// When a word gets its other sounds, by the word before it.
enum When {
    After(&'static [&'static str]),
    /// Also at the start of a sentence, as in "Record this".
    Verb,
    NotAfter(&'static [&'static str]),
}
use When::{After, NotAfter, Verb};

/// Words with two pronunciations: the American and the British one that the list does not have.
const TWO_WAYS: &[(&str, &str, &str, When)] = &[
    ("live", "lˈɪv", "lˈɪv", NotAfter(LIVE_SHOW)),
    ("lives", "lˈɪvz", "lˈɪvz", NotAfter(SEVERAL_LIVES)),
    ("read", "ɹˈɛd", "ɹˈɛd", After(HAVE_READ)),
    ("close", "klˈOz", "klˈQz", Verb),
    ("use", "jˈus", "jˈuːs", After(NOUN_SIGNS)),
    ("excuse", "ɪkskjˈus", "ɪkskjˈuːs", After(NOUN_SIGNS)),
    ("excuses", "ɪkskjˈusᵻz", "ɪkskjˈuːsɪz", NotAfter(&["he", "she", "it"])),
    ("abuse", "əbjˈus", "əbjˈuːs", NotAfter(VERB_SIGNS)),
    ("content", "kˈɑntɛnt", "kˈɒntɛnt", NotAfter(IS_CONTENT)),
    ("deliberate", "dəlˈɪbəɹət", "dɪlˈɪbəɹət", NotAfter(VERB_SIGNS)),
    ("record", "ɹəkˈɔɹd", "ɹɪkˈɔːd", Verb),
    ("object", "əbʤˈɛkt", "əbʤˈɛkt", Verb),
    ("present", "pɹəzˈɛnt", "pɹɪzˈɛnt", Verb),
    ("project", "pɹəʤˈɛkt", "pɹəʤˈɛkt", Verb),
    ("contract", "kəntɹˈækt", "kəntɹˈakt", Verb),
    ("conduct", "kəndˈʌkt", "kəndˈʌkt", Verb),
    ("conflict", "kənflˈɪkt", "kənflˈɪkt", Verb),
    ("insult", "ɪnsˈʌlt", "ɪnsˈʌlt", Verb),
    ("suspect", "səspˈɛkt", "səspˈɛkt", Verb),
    ("rebel", "ɹəbˈɛl", "ɹɪbˈɛl", Verb),
    ("protest", "pɹətˈɛst", "pɹətˈɛst", Verb),
    ("progress", "pɹəɡɹˈɛs", "pɹəɡɹˈɛs", Verb),
    ("permit", "pəɹmˈɪt", "pəmˈɪt", Verb),
    ("perfect", "pəɹfˈɛkt", "pəfˈɛkt", Verb),
    ("separate", "sˈɛpəɹˌAt", "sˈɛpəɹAt", Verb),
    ("graduate", "ɡɹˈæʤuˌAt", "ɡɹˈaʤuAt", Verb),
    ("desert", "dəzˈɜɹt", "dɪzˈɜːt", Verb),
    ("tear", "tˈɛɹ", "tˈɛː", Verb),
    ("wind", "wˈInd", "wˈInd", Verb),
];

impl Sounds for English {
    fn of(&self, text: &str) -> String {
        let text = written_out(text, &SIGNS, |word, next| match word {
            "st." if next.starts_with(char::is_uppercase) => Some("saint"),
            "st." => Some("street"),
            "no." if next.starts_with(|c: char| c.is_ascii_digit()) => Some("number"),
            _ => find(WRITTEN_OUT, word),
        });
        let words = words(&text);
        let mut at = 0;
        write(&text, |_| {
            at += 1;
            self.in_sentence(&words, at - 1)
        })
    }
}

impl English {
    fn read(list: &Path, british: bool, guesser: Arc<Guesser>) -> onnx::Result<Self> {
        Ok(Self { list: WordList::read(list)?, british, guesser })
    }

    /// Many short words sound different next to others.
    fn in_sentence(&self, words: &[&str], at: usize) -> String {
        let word = words[at];
        let next = words.get(at + 1);
        // In "GET OUT!" the capitals say nothing about a word.
        let shouted = !words.iter().any(|w| w.contains(char::is_lowercase));
        match plain(word, "").as_str() {
            "a" if word == "a" || at == 0 || shouted || next.is_some_and(|n| n.starts_with(char::is_lowercase)) => {
                "ɐ".into()
            }
            "an" => "ɐn".into(),
            "i" => "ˌI".into(),
            "the" if next.is_some_and(|n| self.starts_with_vowel(n, shouted)) => "ði".into(),
            "the" => "ðə".into(),
            "to" if next.is_some_and(|n| self.starts_with_vowel(n, shouted)) => "tʊ".into(),
            "to" if next.is_some() => "tə".into(),
            "used" if next.is_some_and(|n| *n == "to") => self.accent("jˈust", "jˈuːst"),
            lower => {
                let before = at.checked_sub(1).map(|at| plain(words[at], ""));
                let next = next.map(|next| plain(next, "")).unwrap_or_default();
                match other_way(lower, before.as_deref(), &next) {
                    Some((american, british)) => self.accent(american, british),
                    None => self.word(word, shouted),
                }
            }
        }
    }

    fn accent(&self, american: &str, british: &str) -> String {
        if self.british { british } else { american }.to_owned()
    }

    fn starts_with_vowel(&self, word: &str, shouted: bool) -> bool {
        self.word(word, shouted).trim_start_matches(['ˈ', 'ˌ']).starts_with(is_vowel)
    }

    fn word(&self, word: &str, shouted: bool) -> String {
        if word.contains(|c: char| c.is_ascii_digit()) {
            return self.with_digits(word);
        }
        let lower = plain(word, "");
        if !lower.contains(|c: char| c.is_ascii_lowercase()) {
            return String::new();
        }
        if let Some(abbreviation) = self.abbreviation(word, &lower, shouted) {
            return abbreviation;
        }
        let vietnamese = || vietnamese_names::sounds(word).map(|sounds| self.as_british(&sounds));
        if vietnamese_names::is_vietnamese(word)
            && let Some(name) = vietnamese()
        {
            return name;
        }
        if let Some(known) = self.known(&lower) {
            return known;
        }
        if let Some(name) = lower.strip_prefix("o'").filter(|name| name.len() > 1) {
            return self.as_british("O") + &self.word(name, shouted);
        }
        if word.starts_with(char::is_uppercase)
            && let Some(name) = vietnamese()
        {
            return name;
        }
        // "Nooo!" and "goood".
        for most in [2, 1] {
            let short = without_repeats(&lower, most);
            if short != lower
                && let Some(known) = self.known(&short)
            {
                return known;
            }
        }
        let shortest = if word.starts_with(char::is_uppercase) { 4 } else { 3 };
        self.two_words(&lower, shortest)
            .unwrap_or_else(|| self.as_british(&self.guesser.sounds(&without_repeats(&lower, 2))))
    }

    fn known(&self, word: &str) -> Option<String> {
        if let Some(sounds) = find(ADDED, word) {
            return Some(self.as_british(sounds));
        }
        self.list.sounds(word).or_else(|| self.with_ending(word))
    }

    /// Many regular forms are not in the list: "opened", "John's", "what'll", "goin".
    fn with_ending(&self, word: &str) -> Option<String> {
        // The first ground form in the list, for example "stop" or "hope" for "stopped" and "hoped".
        let ground = |ending: &str, also: &[&str]| {
            let stem = word.strip_suffix(ending).filter(|stem| stem.len() > 1 || ending.starts_with('\''))?;
            let doubled =
                stem.as_bytes().windows(2).last().is_some_and(|w| w[0] == w[1]).then(|| &stem[..stem.len() - 1]);
            let mut forms = vec![stem.to_owned()];
            forms.extend(also.iter().map(|letters| format!("{stem}{letters}")));
            forms.extend(doubled.map(str::to_owned));
            forms.iter().find_map(|form| {
                self.list.sounds(form).map(|sounds| (sounds, form.ends_with('r') || form.ends_with("re")))
            })
        };
        if let Some((sounds, _)) = ground("'s", &[]).or_else(|| ground("s'", &["s"])).or_else(|| ground("s", &[])) {
            return Some(with_s(sounds));
        }
        if let Some((sounds, _)) = word.strip_suffix("ies").and_then(|_| ground("ies", &["y"])) {
            return Some(with_s(sounds));
        }
        if let Some((sounds, _)) = ground("es", &[]) {
            return Some(with_s(sounds));
        }
        for (ending, spoken) in [("'ll", "ᵊl"), ("'ve", "əv"), ("'re", "əɹ"), ("'d", "d"), ("in", "ɪn"), ("ing", "ɪŋ")]
        {
            let also: &[&str] = if ending.starts_with('i') { &["e"] } else { &[] };
            if let Some((sounds, r)) = ground(ending, also) {
                return Some(self.join(&sounds, spoken, r));
            }
        }
        let (sounds, r) = match word.strip_suffix("ied") {
            Some(_) => ground("ied", &["y"])?,
            None => ground("ed", &["e"])?,
        };
        Some(match sounds.chars().last()? {
            't' | 'd' => self.join(&sounds, "ᵻd", r),
            'p' | 'k' | 'f' | 'θ' | 'ʃ' | 's' | 'ʧ' => sounds + "t",
            _ => sounds + "d",
        })
    }

    /// Adds an ending that starts with a vowel.
    fn join(&self, stem: &str, ending: &str, written_with_r: bool) -> String {
        let vowel = ending.starts_with(is_vowel);
        if self.british {
            // British speakers say the r of "hear" only before a vowel.
            let r = if vowel && written_with_r && !stem.ends_with('ɹ') { "ɹ" } else { "" };
            return format!("{stem}{r}{}", self.as_british(ending));
        }
        match stem.strip_suffix('t') {
            // The soft t of "waiting".
            Some(start) if vowel && start.ends_with(|c| is_vowel(c) || c == 'ɹ') => format!("{start}ɾ{ending}"),
            _ => format!("{stem}{ending}"),
        }
    }

    /// "livestream" is "live" and "stream".
    fn two_words(&self, word: &str, shortest: usize) -> Option<String> {
        if !word.is_ascii() {
            return None;
        }
        // The most even cut is the most likely one.
        let mut cuts: Vec<usize> = (shortest..(word.len() + 1).saturating_sub(shortest)).collect();
        cuts.sort_by_key(|at| (2 * at).abs_diff(word.len()));
        cuts.iter().find_map(|at| {
            let (first, second) = word.split_at(*at);
            Some(self.list.sounds(first)? + &self.known(second)?.replace('ˈ', "ˌ"))
        })
    }

    /// FBI, TVs and CEO's, but not NASA or NO.
    fn abbreviation(&self, word: &str, lower: &str, shouted: bool) -> Option<String> {
        let letters = word.strip_suffix("'s").or_else(|| word.strip_suffix("’s")).or_else(|| word.strip_suffix('s'));
        let letters = letters.filter(|l| l.len() > 1).unwrap_or(word);
        if !letters.chars().all(|c| c.is_ascii_uppercase()) || letters.len() > 5 {
            return None;
        }
        let spelled = letters.len() == 1
            || !shouted && SPELLED.contains(&letters)
            || self.known(lower).is_none()
                && (!shouted || letters.len() <= 3 || !letters.contains(['A', 'E', 'I', 'O', 'U', 'Y']));
        if !spelled {
            return None;
        }
        let sounds = self.spell(&letters.to_lowercase());
        Some(if letters.len() < word.len() { with_s(sounds) } else { sounds })
    }

    /// The names of the letters, with the weight on the last one.
    fn spell(&self, letters: &str) -> String {
        let last = letters.len().saturating_sub(1);
        let name = |(at, letter): (usize, char)| {
            let name = self.list.sounds(&letter.to_string())?.replace('ˈ', "");
            let stress = if at == last { 'ˈ' } else { 'ˌ' };
            let vowel = name.find(is_vowel)?;
            Some(format!("{}{stress}{}", &name[..vowel], &name[vowel..]))
        };
        letters.char_indices().filter_map(name).collect()
    }

    /// "22nd", "1990s", "A4" and "10am".
    fn with_digits(&self, word: &str) -> String {
        let mut spoken: Vec<String> = vec![];
        let mut rest = word;
        while let Some(first) = rest.chars().next() {
            let digit = first.is_ascii_digit();
            let end = rest.find(|c: char| c.is_ascii_digit() != digit).unwrap_or(rest.len());
            let part = &rest[..end];
            rest = &rest[end..];
            if !digit {
                let small = part.to_lowercase();
                let letters = matches!(small.as_str(), "am" | "pm") || small.len() == 1;
                spoken.push(if letters && small.is_ascii() { self.spell(&small) } else { self.word(part, false) });
                continue;
            }
            let number = part.parse().ok().filter(|_| part.len() <= 15);
            let mut words = match number.and_then(|number| icu::spell(number, "en", false)) {
                Some(words) => words.replace('-', " "),
                None => part.chars().map(digit_name).collect::<Vec<_>>().join(" "),
            };
            for ending in ["st", "nd", "rd", "th", "s"] {
                let Some(after) = rest.strip_prefix(ending).filter(|r| !r.starts_with(char::is_alphanumeric)) else {
                    continue;
                };
                rest = after;
                words = if ending == "s" { words + "'s" } else { ordinal(&words) };
            }
            spoken.extend(words.split(' ').map(|word| self.word(word, false)));
        }
        spoken.retain(|sounds| !sounds.is_empty());
        spoken.join(" ")
    }

    /// The list of a voice has the sounds of its country, all other sources are American.
    fn as_british(&self, sounds: &str) -> String {
        if !self.british {
            return sounds.to_owned();
        }
        let sounds: Vec<char> = sounds.chars().collect();
        let mut out = String::new();
        for (at, c) in sounds.iter().enumerate() {
            let next = sounds[at + 1..].iter().find(|c| !matches!(c, 'ˈ' | 'ˌ'));
            let r_is_silent = sounds.get(at + 1) == Some(&'ɹ')
                && !sounds[at + 2..].iter().find(|c| !matches!(c, 'ˈ' | 'ˌ')).is_some_and(|c| is_vowel(*c));
            match c {
                'ɹ' if !next.is_some_and(|c| is_vowel(*c)) => {}
                'æ' => out.push('a'),
                'O' => out.push('Q'),
                'ɾ' => out.push('t'),
                'ɪ' if r_is_silent => out.push_str("ɪə"),
                'ɑ' | 'ɔ' | 'ɜ' | 'u' => out.extend([*c, 'ː']),
                'ɛ' if r_is_silent => out.push_str("ɛː"),
                // The weak end of "happy" stays short.
                'i' if next.is_some() => out.push_str("iː"),
                c => out.push(*c),
            }
        }
        out
    }
}

/// The pronunciation that is not in the list, if it fits here.
fn other_way(word: &str, before: Option<&str>, next: &str) -> Option<(&'static str, &'static str)> {
    let (_, american, british, when) = TWO_WAYS.iter().find(|(written, ..)| *written == word)?;
    let after = |words: &[&str]| before.is_some_and(|before| words.contains(&before));
    let fits = match when {
        After(words) => after(words),
        NotAfter(words) => !after(words),
        // "Are you close to him?"
        Verb if word == "close" && next == "to" => false,
        Verb => after(VERB_SIGNS) || before.is_none() && (NOUN_SIGNS.contains(&next) || matches!(next, "it" | "me")),
    };
    fits.then_some((*american, *british))
}

/// "nooo" with at most `most` equal letters in a row, when there are three or more.
fn without_repeats(word: &str, most: usize) -> String {
    let letters: Vec<char> = word.chars().collect();
    letters.chunk_by(|a, b| a == b).flat_map(|run| &run[..if run.len() > 2 { most } else { run.len() }]).collect()
}

fn with_s(sounds: String) -> String {
    let ending = match sounds.chars().last() {
        Some('s' | 'z' | 'ʃ' | 'ʒ' | 'ʧ' | 'ʤ') => "ᵻz",
        Some('p' | 't' | 'k' | 'f' | 'θ') => "s",
        _ => "z",
    };
    sounds + ending
}

/// "twenty two" as "twenty second".
fn ordinal(words: &str) -> String {
    let (start, last) = words.rsplit_once(' ').map_or(("", words), |(start, last)| (start, last));
    let last = match last {
        "one" => "first".into(),
        "two" => "second".into(),
        "three" => "third".into(),
        "five" => "fifth".into(),
        "eight" => "eighth".into(),
        "nine" => "ninth".into(),
        "twelve" => "twelfth".into(),
        tens if tens.ends_with('y') => format!("{}ieth", &tens[..tens.len() - 1]),
        other => format!("{other}th"),
    };
    format!("{start} {last}").trim_start().to_owned()
}

fn digit_name(digit: char) -> &'static str {
    const NAMES: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    digit.to_digit(10).map_or("", |d| NAMES[d as usize])
}

fn is_vowel(c: char) -> bool {
    "AIOQWYaiuæɑɒɔəɛɜɪʊʌᵻᵊɐ".contains(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english(british: bool) -> English {
        let list = "a ˈA\nb bˈi\nbaker bˈAkəɹ\nbe bi\nbook bˈʊk\ncat kˈæt\nclose klˈOs\ndrop dɹˈɑp\nearly ˈɜɹli\nf ˈɛf\n\
                    forty fˈɔɹɾi\nfour fˈɔɹ\nhate hˈAt\nhear hˈɪɹ\ni ˈI\nlive lˈIv\nm ˈɛm\nno nˈO\nopen ˈOpən\nread ɹˈid\ns ˈɛs\n\
                    say sˈA\nsecond sˈɛkənd\nstop stˈɑp\nstream stɹˈim\nthe ði\nthirty θˈɜɹɾi\nto tu\ntwenty twˈɛnti\ntwo tˈu\n\
                    u jˈu\nuse jˈuz\nused jˈuzd\nus ˌʌs\nwatch wˈɑʧ\nwe wi\nwhat wˌʌt\nyou ju";
        English { list: WordList::new(list.into()), british, guesser: Arc::new(Guesser::silent()) }
    }

    fn check(cases: &[(&str, &str)]) {
        let english = english(false);
        for (written, spoken) in cases {
            assert_eq!(english.of(written), *spoken, "{written}");
        }
    }

    #[test]
    fn regular_endings_are_added() {
        check(&[
            ("opened stopped hated", "ˈOpənd stˈɑpt hˈAɾᵻd"),
            ("cats watches books'", "kˈæts wˈɑʧᵻz bˈʊks"),
            ("the cat’s hating", "ðə kˈæts hˈAɾɪŋ"),
            ("what'll what's sayin'", "wˌʌɾᵊl wˌʌts sˈAɪn"),
        ]);
        assert_eq!(english(true).of("hearing"), "hˈɪɹɪŋ");
    }

    #[test]
    fn small_words_follow_their_neighbours() {
        check(&[
            ("a cat to open", "ɐ kˈæt tʊ ˈOpən"),
            ("the early cat used to read", "ði ˈɜɹli kˈæt jˈust tə ɹˈid"),
            ("We live. You read. We've read a book.", "wi lˈɪv. ju ɹˈid. wiəv ɹˈɛd ɐ bˈʊk."),
            ("a live stream", "ɐ lˈIv stɹˈim"),
            ("Close the book, no use.", "klˈOz ðə bˈʊk, nˈO jˈus."),
        ]);
    }

    #[test]
    fn numbers_and_signs_become_words() {
        check(&[("22 32nd 40s", "twˈɛnti tˈu θˈɜɹɾi sˈɛkənd fˈɔɹɾiz"), ("4am", "fˈɔɹ ˌAˈɛm"), ("a&b", "ɐ bˈi")]);
    }

    #[test]
    fn abbreviations_are_spelled() {
        check(&[
            ("the US, us", "ðə jˌuˈɛs, ˌʌs"),
            ("USE US!", "jˈuz ˌʌs!"),
            ("the U.S. cat, 4 a.m.", "ðə jˌuˈɛs kˈæt, fˈɔɹ ˌAˈɛm."),
            ("the FBS's", "ði ˌɛfbˌiˈɛsᵻz"),
        ]);
    }

    #[test]
    fn other_words_do_not_break_the_line() {
        check(&[
            ("Nooo! Caaat", "nˈO! kˈæt"),
            ("the livestream", "ðə lˈIvstɹˌim"),
            ("Hương", "hˈuəŋ"),
            ("中文 Кто", ""),
            ("", ""),
            ("👋 ... ' -", ""),
        ]);
    }

    #[test]
    fn american_sounds_become_british() {
        let british = english(true);
        for (american, sounds) in [
            ("wˈɔɾəɹ", "wˈɔːtə"),
            ("hˈæpi", "hˈapi"),
            ("ɹˈivz", "ɹˈiːvz"),
            ("kˈɑɹ", "kˈɑː"),
            ("nˈO", "nˈQ"),
            ("bˈɛɹ", "bˈɛː"),
        ] {
            assert_eq!(british.as_british(american), sounds);
        }
    }

    #[test]
    fn ordinals_are_built_from_numbers() {
        for (number, order) in
            [("one", "first"), ("twenty two", "twenty second"), ("thirty", "thirtieth"), ("ten", "tenth")]
        {
            assert_eq!(ordinal(number), order);
        }
    }
}
