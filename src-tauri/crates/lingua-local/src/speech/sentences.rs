//! Cuts a line into the pieces that are spoken one after the other.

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
    for sentence in sentences(text) {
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

fn sentences(text: &str) -> Vec<&str> {
    let mut found = vec![];
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        // Signs that always end a sentence, and signs that also stand inside of one.
        let sure = matches!(c, '\n' | '。' | '！' | '？' | '।');
        if !(sure || matches!(c, '.' | '!' | '?' | '…' | '؟' | '۔')) {
            continue;
        }
        // Repeated signs and closing quotes belong to the sentence: `"What?!"`.
        let mut end = at + c.len_utf8();
        while let Some((next, n)) = chars.peek().copied() {
            if !matches!(
                n,
                '.' | '!' | '?' | '…' | '。' | '！' | '？' | '"' | '”' | '’' | '\'' | '»' | '」' | '』' | ')'
            ) {
                break;
            }
            end = next + n.len_utf8();
            chars.next();
        }
        let after = &text[end..];
        if sure || after.is_empty() || (after.starts_with(char::is_whitespace) && !goes_on(&text[start..at], c, after))
        {
            found.push(&text[start..end]);
            start = end;
        }
    }
    found.push(&text[start..]);
    found.retain(|s| !s.trim().is_empty());
    found
}

/// True for "Mr. Smith", "J. K. Rowling" and "Wait... what".
fn goes_on(before: &str, sign: char, after: &str) -> bool {
    const TITLES: &[&str] = &["mr", "mrs", "ms", "dr", "st", "prof", "vs", "sr", "sra", "ts", "ths", "gs", "pgs", "tp"];
    let next = after.trim_start().chars().next();
    if matches!(sign, '.' | '…') && next.is_some_and(char::is_lowercase) {
        return true;
    }
    let word = before.rsplit(|c: char| c.is_whitespace() || matches!(c, '"' | '“' | '.')).next().unwrap_or("");
    let initial = word.chars().count() == 1 && word.chars().all(char::is_uppercase);
    sign == '.' && (initial || TITLES.contains(&word.to_lowercase().as_str()))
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
    fn sentences_are_found_in_every_script() {
        assert_eq!(texts("Đi đâu đấy? Về nhà ngay! Muộn rồi."), ["Đi đâu đấy?", "Về nhà ngay!", "Muộn rồi."]);
        assert_eq!(texts("何してるの？早く来て。はい"), ["何してるの？", "早く来て。", "はい"]);
        assert_eq!(texts("तुम कहाँ हो। जल्दी आओ।"), ["तुम कहाँ हो।", "जल्दी आओ।"]);
        assert_eq!(texts("\"What?!\" he said. \"No.\" One\nTwo"), ["\"What?!\"", "he said.", "\"No.\"", "One", "Two"]);
    }

    #[test]
    fn points_inside_a_sentence_do_not_cut_it() {
        for whole in
            ["Dr. Smith met J. K. Rowling.", "Wait... what is it?", "It is 3.5 times better.", "TS. Nguyễn Văn An"]
        {
            assert_eq!(texts(whole), [whole]);
        }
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
