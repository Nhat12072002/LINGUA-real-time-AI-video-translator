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
pub fn split(text: &str, language: &str) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = vec![];
    for sentence in sentences::split(text, language) {
        let mut parts = shorten(sentence);
        // The listener waits for the first piece of a line, so it ends at the first comma.
        if pieces.is_empty()
            && let Some(at) = first_comma(&parts[0])
        {
            let rest = parts[0].split_off(at);
            parts.insert(1, rest.trim_start().to_owned());
        }
        let last = parts.len() - 1;
        let parts = parts.into_iter().enumerate().map(|(i, p)| Piece { text: p, ends_sentence: i == last });
        pieces.extend(parts.filter(|p| p.text.chars().any(char::is_alphanumeric)));
    }
    pieces
}

/// A character of Chinese, Japanese or Korean takes about as long as two letters.
pub fn effort(text: &str) -> usize {
    text.chars().map(effort_of).sum()
}

fn effort_of(c: char) -> usize {
    if c >= '\u{2e80}' { 2 } else { 1 }
}

/// Cuts a long sentence at the comma closest to its middle, else between words.
fn shorten(sentence: &str) -> Vec<String> {
    let sentence = sentence.trim();
    let total = effort(sentence);
    if total <= LONGEST {
        return vec![sentence.to_owned()];
    }
    let middle = |wanted| places(sentence, wanted).min_by_key(|(_, before)| (before * 2).abs_diff(total));
    let cut = middle(is_comma).or_else(|| middle(|c, _| c.is_whitespace())).or_else(|| middle(|_, _| true));
    match cut {
        Some((at, _)) => [shorten(&sentence[..at]), shorten(&sentence[at..])].concat(),
        None => vec![sentence.to_owned()],
    }
}

/// The first comma that leaves enough time for the rest: it is spoken while the first piece is heard.
/// A second of speech takes a third of a second at most, so a quarter of the letters is enough.
fn first_comma(sentence: &str) -> Option<usize> {
    let least = effort(sentence) / 4;
    places(sentence, is_comma).find(|(_, before)| *before >= least).map(|(at, _)| at)
}

/// Where a sentence can be cut, with the effort before it: behind the characters that are wanted,
/// with enough to say on both sides.
fn places(sentence: &str, wanted: fn(char, &str) -> bool) -> impl Iterator<Item = (usize, usize)> {
    let total = effort(sentence);
    let mut before = 0;
    sentence.char_indices().filter_map(move |(start, c)| {
        let at = start + c.len_utf8();
        before += effort_of(c);
        let fits = before >= SHORTEST && total - before >= SHORTEST;
        (fits && wanted(c, &sentence[at..])).then_some((at, before))
    })
}

/// Any sign for a short pause. In "3,5" and "7:30" it is none.
fn is_comma(sign: char, after: &str) -> bool {
    match sign {
        '、' | '，' | '；' | '：' => true,
        ',' | ';' | ':' | '،' | '؛' => after.starts_with(char::is_whitespace),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<Piece> {
        super::split(text, "vi")
    }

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
    fn the_first_piece_ends_at_the_first_comma() {
        let line = "Nếu ngày mai trời không mưa nữa, chúng ta sẽ lên núi từ sáng sớm, rồi về nhà trước buổi tối.";
        let pieces = split(line);
        assert_eq!(
            pieces.iter().map(|p| (p.text.as_str(), p.ends_sentence)).collect::<Vec<_>>(),
            [
                ("Nếu ngày mai trời không mưa nữa,", false),
                ("chúng ta sẽ lên núi từ sáng sớm, rồi về nhà trước buổi tối.", true)
            ]
        );
        // Nobody waits for the second sentence.
        assert_eq!(texts(&format!("Đi thôi! {line}")), ["Đi thôi!", line]);
        assert_eq!(texts("雨が降り始める前に帰らないと、みんなが心配して探しに来ますよ。").len(), 2);
    }

    #[test]
    fn a_line_is_not_cut_where_it_would_stutter() {
        for whole in [
            "Vâng, tôi sẽ gọi lại cho anh sau khi họp xong.",
            "Tôi đã tìm khắp cả khu rừng suốt đêm rồi, anh ạ.",
            "The temperature will rise by about 3,5 degrees until the end of the week.",
        ] {
            assert_eq!(texts(whole), [whole]);
        }
        // The rest would not be ready in time.
        let early = "When we came home from the lake, ";
        let late =
            "nobody was there any more and only the wind moved the curtains in the empty rooms on the first floor";
        assert_eq!(texts(&format!("{early}{late}.")).len(), 1);
        assert_eq!(texts(&format!("{early}{late}, as if we had never lived there.")).len(), 2);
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
