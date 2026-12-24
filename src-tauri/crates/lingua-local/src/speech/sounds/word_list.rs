//! Pronunciation lists.

use crate::onnx::{self, failed};
use flate2::read::GzDecoder;
use std::io::Read;
use std::path::Path;

/// A list with a word and its sounds in every line: `cat k æ t` or `cat || k æ t`.
///
/// Stays one text in memory. A map with 180,000 words would need several times as much.
pub struct WordList {
    text: String,
    /// Where the lines start, in the order of their words.
    lines: Vec<u32>,
}

impl WordList {
    pub fn read(file: &Path) -> onnx::Result<Self> {
        let text = std::fs::read_to_string(file).map_err(failed)?;
        Ok(Self::new(text))
    }

    /// A list that is a part of the program.
    pub fn packed(file: &[u8]) -> onnx::Result<Self> {
        let mut text = String::new();
        GzDecoder::new(file).read_to_string(&mut text).map_err(failed)?;
        Ok(Self::new(text))
    }

    pub fn new(text: String) -> Self {
        let mut lines = vec![];
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            if !line.starts_with(['#', ' ', '\r', '\n']) {
                lines.push(start);
            }
            start += line.len() as u32;
        }
        // Some words have several lines. The first one is the usual reading, and this sort keeps it first.
        lines.sort_by(|a, b| entry(&text, *a).0.cmp(entry(&text, *b).0));
        Self { text, lines }
    }

    pub fn contains(&self, word: &str) -> bool {
        self.find(word).is_some()
    }

    /// The sounds of a word, without the spaces between them.
    pub fn sounds(&self, word: &str) -> Option<String> {
        self.find(word).map(|sounds| sounds.split_whitespace().collect())
    }

    fn find(&self, word: &str) -> Option<&str> {
        let first = self.lines.partition_point(|line| entry(&self.text, *line).0 < word);
        let (found, sounds) = entry(&self.text, *self.lines.get(first)?);
        (found == word).then_some(sounds)
    }
}

/// The word and the sounds in the line that starts at `line`.
fn entry(text: &str, line: u32) -> (&str, &str) {
    let line = text[line as usize..].lines().next().unwrap_or_default();
    let (word, sounds) = line.split_once(' ').unwrap_or((line, ""));
    (word, sounds.trim_start_matches("|| "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_in_both_kinds_of_lists() {
        let list = WordList::new("# comment\nzoo z ˈ u\ncat k ˈ æ t\ncat other\n\nba || b ˈ a ː\r\nlast l".into());
        assert_eq!(list.sounds("zoo").as_deref(), Some("zˈu"));
        assert_eq!(list.sounds("cat").as_deref(), Some("kˈæt"));
        assert_eq!(list.sounds("ba").as_deref(), Some("bˈaː"));
        assert_eq!(list.sounds("last").as_deref(), Some("l"));
        assert!(list.contains("cat") && !list.contains("ca") && !list.contains("zz") && !list.contains(""));
    }

    #[test]
    fn a_damaged_list_knows_nothing() {
        assert!(WordList::packed(b"no archive").is_err());
        for text in ["", "\n\n", "#", " a b", "word"] {
            let list = WordList::new(text.into());
            assert_eq!(list.sounds("a"), None);
            assert_eq!(list.sounds("word").unwrap_or_default(), "");
        }
    }
}
