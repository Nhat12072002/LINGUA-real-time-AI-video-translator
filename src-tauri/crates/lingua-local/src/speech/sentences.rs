//! Cuts a line into the pieces that are spoken one after the other.

use crate::sentences;

/// A piece above this effort is cut at a comma. The voices lose words in very
/// long sentences, and the listener would wait too long for the first sound.
const LONGEST: usize = 160;
/// Cutting off less than this would sound like stuttering.
const SHORTEST: usize = 25;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    /// False when the sentence goes on in the next piece.
    pub ends_sentence: bool,
}

/// Every piece contains something that can be spoken.
pub fn split(text: &str) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = vec![];
    for sentence in sentences::split(text) {
        let parts = shorten(sentence);
        let last = parts.len() - 1;
        pieces.extend(parts.into_iter().enumerate().map(|(i, p)| Piece { text: p, ends_sentence: i == last }));
    }
    pieces.retain(|p| p.text.chars().any(char::is_alphanumeric));
    pieces
}

/// A character of Chinese, Japanese or Korean takes about as long as two letters.
pub fn effort(text: &str) -> usize {
    text.chars().map(|c| if c >= '\u{2e80}' { 2 } else { 1 }).sum()
}

/// Cuts a long sentence at the comma closest to its middle, else between words.
fn shorten(sentence: &str) -> Vec<String> {
    let sentence = sentence.trim();
    let total = effort(sentence);
    if total <= LONGEST {
        return vec![sentence.to_owned()];
    }
    let middle = |wanted: fn(char) -> bool| {
        sentence
            .char_indices()
            .filter(|(_, c)| wanted(*c))
            .map(|(at, c)| at + c.len_utf8())
            .filter(|at| effort(&sentence[..*at]) >= SHORTEST && effort(&sentence[*at..]) >= SHORTEST)
            .min_by_key(|at| (effort(&sentence[..*at]) * 2).abs_diff(total))
    };
    let cut = middle(|c| matches!(c, ',' | ';' | ':' | '、' | '，' | '；' | '：' | '،' | '؛'))
        .or_else(|| middle(char::is_whitespace))
        .or_else(|| middle(|_| true));
    match cut {
        Some(at) => [shorten(&sentence[..at]), shorten(&sentence[at..])].concat(),
        None => vec![sentence.to_owned()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<String> {
        split(text).into_iter().map(|p| p.text).collect()
    }

    #[test]
    fn every_sentence_is_a_piece() {
        assert_eq!(texts("Đi đâu đấy? Về nhà ngay!"), ["Đi đâu đấy?", "Về nhà ngay!"]);
        assert_eq!(texts("\"What?!\" he said. \"No.\" One\nTwo"), ["\"What?!\" he said.", "\"No.\"", "One", "Two"]);
    }

    #[test]
    fn nothing_to_say_gives_no_piece() {
        assert!(split("").is_empty());
        assert!(split(" ... \n - ").is_empty());
    }

    #[test]
    fn long_sentences_are_cut_at_a_comma() {
        let long = "When the old man finally opened the door of the house at the end of the street, nobody was there \
                    any more, and only the wind moved the curtains in the empty rooms on the first floor.";
        let pieces = split(long);
        assert_eq!(pieces.len(), 2);
        assert!(pieces[0].text.ends_with("any more,") || pieces[0].text.ends_with("street,"), "{pieces:?}");
        assert_eq!(pieces.iter().map(|p| p.ends_sentence).collect::<Vec<_>>(), [false, true]);
        assert!(split(&"あ".repeat(300)).iter().all(|p| effort(&p.text) <= LONGEST));
        assert_eq!(split(&"word ".repeat(100)).iter().map(|p| p.text.split(' ').count()).sum::<usize>(), 100);
    }
}
