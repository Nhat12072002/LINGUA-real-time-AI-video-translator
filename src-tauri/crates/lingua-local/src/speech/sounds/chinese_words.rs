//! The file `paradee_g2p.bin` of the Chinese Paradee voices: words, their readings and how common they are.
//!
//! The format, and how the tables are used, come from the makers' own reader in the repository
//! `greenerdalii/paradee-zh-8m-bilingual` (Apache-2.0).

use crate::onnx::{self, Failure, failed};
use flate2::read::ZlibDecoder;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

pub struct ChineseWords {
    /// Letters and the number of their most common reading.
    letters: Vec<(char, u16)>,
    phrases: Table,
    words: Table,
    english: Table,
    english_names: Table,
    contents: Contents,
}

/// How a letter is read: "zh", "ong", 4.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub initial: String,
    pub end: String,
    pub tone: u8,
}

#[derive(Deserialize)]
struct Contents {
    initials: Vec<String>,
    finals: Vec<String>,
    syllables: Vec<[usize; 2]>,
    jieba_pos: Vec<String>,
    jieba_total_freq: f64,
    en_ipa_syms: Vec<char>,
    en_pos_tags: Vec<String>,
    en_letters: HashMap<char, String>,
    sections: HashMap<String, Section>,
}

#[derive(Deserialize)]
struct Section {
    offset: usize,
    nbytes: usize,
}

impl ChineseWords {
    pub fn read(file: &Path) -> onnx::Result<Self> {
        Self::parse(&std::fs::read(file).map_err(failed)?).unwrap_or_else(|| Err(damaged()))
    }

    /// Nothing when the file ends too early.
    fn parse(file: &[u8]) -> Option<onnx::Result<Self>> {
        if file.get(..8)? != b"PG2P\x01\0\0\0" {
            return None;
        }
        let (length, data) = (number(file, 8)?, number(file, 12)?);
        let contents: Contents = match serde_json::from_slice(file.get(16..)?.get(..length)?) {
            Ok(contents) => contents,
            Err(e) => return Some(Err(failed(e))),
        };
        let section = |name: &str| {
            let Section { offset, nbytes } = contents.sections.get(name)?;
            file.get(data..)?.get(*offset..)?.get(..*nbytes)
        };
        let letters = unpack(section("pinyin_chars")?.get(4..)?)?;
        let letters = letters.as_chunks::<6>().0.iter();
        let letters = letters.filter_map(|l| Some((char::from_u32(number(l, 0)? as u32)?, short(l, 4)?))).collect();
        Some(Ok(Self {
            letters,
            phrases: Table::read(section("pinyin_phrases")?)?,
            words: Table::read(section("jieba_dict")?)?,
            english: Table::read(section("en_lex")?)?,
            english_names: Table::read(section("en_oov")?)?,
            contents,
        }))
    }

    /// The usual reading of one letter.
    pub fn letter(&self, letter: char) -> Option<Reading> {
        let at = self.letters.binary_search_by_key(&letter, |(letter, _)| *letter).ok()?;
        self.reading(self.letters[at].1)
    }

    /// The readings of the longest phrase that `text` starts with.
    pub fn phrase(&self, text: &[char]) -> Option<Vec<Reading>> {
        let (length, readings) = self.phrases.prefixes(text).pop()?;
        let readings = readings.as_chunks::<2>().0.iter();
        let readings: Vec<_> = readings.filter_map(|r| self.reading(u16::from_le_bytes(*r))).collect();
        (readings.len() == length).then_some(readings)
    }

    /// Lengths of the words that `text` starts with, and the logarithm of how common each one is.
    pub fn words(&self, text: &[char]) -> Vec<(usize, f64)> {
        let words = self.words.prefixes(text).into_iter();
        let common = words.filter_map(|(length, value)| Some((length, number(value, 0)? as f64)));
        common.filter(|(_, count)| *count > 0.0).map(|(length, count)| (length, self.common(count))).collect()
    }

    /// The logarithm of the share of a word that was counted so often.
    pub fn common(&self, count: f64) -> f64 {
        (count / self.contents.jieba_total_freq).ln()
    }

    /// The kind of a word in the letters of the jieba dictionary, such as "v" for a verb.
    pub fn kind(&self, word: &str) -> Option<&str> {
        let kind = *self.words.find(word)?.get(4)?;
        self.contents.jieba_pos.get(usize::from(kind)).map(String::as_str)
    }

    /// The sounds of an English word.
    pub fn english(&self, word: &str) -> Option<String> {
        self.english.find(word).and_then(|value| self.usual_sounds(value)).or_else(|| {
            let sounds = self.english_names.find(word)?;
            Some(self.english_sounds(sounds))
        })
    }

    /// The name of an English letter.
    pub fn english_letter(&self, letter: char) -> Option<&str> {
        self.contents.en_letters.get(&letter.to_ascii_uppercase()).map(String::as_str)
    }

    /// An entry has one pronunciation, or one for every kind of word it can be.
    fn usual_sounds(&self, entry: &[u8]) -> Option<String> {
        let (count, mut rest) = entry.split_first()?;
        if *count == 0 {
            return rest.split_first().map(|(_, sounds)| self.english_sounds(sounds));
        }
        let mut usual = None;
        for _ in 0..*count {
            let [kind, length, after @ ..] = rest else { break };
            // This length stands for "no pronunciation".
            let (sounds, after) = after.split_at_checked(if *length == 0xff { 0 } else { usize::from(*length) })?;
            let default = self.contents.en_pos_tags.get(usize::from(*kind)).is_some_and(|kind| kind == "DEFAULT");
            if !sounds.is_empty() && (default || usual.is_none()) {
                usual = Some(sounds);
            }
            rest = after;
        }
        usual.map(|sounds| self.english_sounds(sounds))
    }

    fn english_sounds(&self, numbers: &[u8]) -> String {
        numbers.iter().filter_map(|n| self.contents.en_ipa_syms.get(usize::from(*n).checked_sub(1)?)).collect()
    }

    fn reading(&self, syllable: u16) -> Option<Reading> {
        let [initial, end] = self.contents.syllables.get(usize::from(syllable))?;
        let (initial, end) = (self.contents.initials.get(*initial)?, self.contents.finals.get(*end)?);
        let (end, tone) = end.split_at_checked(end.len().checked_sub(1)?)?;
        Some(Reading { initial: initial.clone(), end: end.into(), tone: tone.parse().ok()? })
    }
}

/// Words with a value, in the order of their bytes.
struct Table {
    /// For every entry: the length of the word, the length of the value, the word, the value.
    bytes: Vec<u8>,
    starts: Vec<u32>,
}

impl Table {
    /// The file has them in compressed blocks. A word leaves out what it shares with the one before.
    fn read(section: &[u8]) -> Option<Self> {
        let (blocks, first_words) = (number(section, 0)?, number(section, 4)?);
        let fixed = number(section, 8)?;
        let data = section.get(12 + 16 * blocks + first_words..)?;
        let mut table = Self { bytes: vec![], starts: vec![] };
        for block in 0..blocks {
            let about = 12 + 16 * block;
            let (from, length) = (number(section, about + 8)?, number(section, about + 12)?);
            let block = unpack(data.get(from..)?.get(..length)?)?;
            let mut rest = &block[..];
            let mut word = vec![];
            while let [shared, own, after @ ..] = rest {
                let (own, after) = after.split_at_checked(usize::from(*own))?;
                word.truncate(usize::from(*shared));
                word.extend_from_slice(own);
                let (length, after) =
                    if fixed > 0 { (fixed, after) } else { after.split_first().map(|(l, a)| (usize::from(*l), a))? };
                let (value, after) = after.split_at_checked(length)?;
                table.starts.push(table.bytes.len() as u32);
                table.bytes.extend([u8::try_from(word.len()).ok()?, u8::try_from(length).ok()?]);
                table.bytes.extend_from_slice(&word);
                table.bytes.extend_from_slice(value);
                rest = after;
            }
        }
        Some(table)
    }

    fn entry(&self, start: u32) -> (&[u8], &[u8]) {
        let [word, value, rest @ ..] = &self.bytes[start as usize..] else { return (&[], &[]) };
        let (word, rest) = rest.split_at(usize::from(*word));
        (word, &rest[..usize::from(*value)])
    }

    /// The first entry that is not before `word`.
    fn from(&self, word: &str) -> Option<(&[u8], &[u8])> {
        let at = self.starts.partition_point(|start| self.entry(*start).0 < word.as_bytes());
        self.starts.get(at).map(|start| self.entry(*start))
    }

    fn find(&self, word: &str) -> Option<&[u8]> {
        self.from(word).filter(|(found, _)| *found == word.as_bytes()).map(|(_, value)| value)
    }

    /// Every entry that `text` starts with, the shortest first, with its number of letters.
    fn prefixes(&self, text: &[char]) -> Vec<(usize, &[u8])> {
        let mut found = vec![];
        let mut word = String::new();
        for (at, letter) in text.iter().enumerate() {
            word.push(*letter);
            match self.from(&word) {
                Some((entry, value)) if entry == word.as_bytes() => found.push((at + 1, value)),
                Some((entry, _)) if entry.starts_with(word.as_bytes()) => {}
                _ => break,
            }
        }
        found
    }
}

fn damaged() -> Failure {
    Failure("the list of Chinese words is damaged".into())
}

fn number(bytes: &[u8], at: usize) -> Option<usize> {
    let bytes = bytes.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*bytes) as usize)
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..)?.first_chunk::<2>().map(|bytes| u16::from_le_bytes(*bytes))
}

fn unpack(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![];
    ZlibDecoder::new(bytes).read_to_end(&mut out).ok()?;
    Some(out)
}
