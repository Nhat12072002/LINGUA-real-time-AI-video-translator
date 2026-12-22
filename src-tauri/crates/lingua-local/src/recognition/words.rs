//! Builds words from the tokens of a recogniser.

use lingua_types::Word;

/// A token that starts with a space, or with the `▁` that stands for one, begins a
/// word. The others continue it, which also puts punctuation at its word.
/// Without `durations` a word lasts until the next one, the last one until `end`.
/// All times are in seconds.
pub fn words(tokens: &[String], starts: &[f32], durations: &[f32], end: f32) -> Vec<Word> {
    let ms = |seconds: f32| (seconds.clamp(0.0, end) * 1000.0).round() as i64;
    let mut words: Vec<Word> = vec![];
    for (i, (token, start)) in tokens.iter().zip(starts).enumerate() {
        let part = token.trim_start_matches([' ', '▁']);
        let begins = part.len() < token.len();
        let token_end = match durations.get(i) {
            Some(duration) => start + duration,
            None => starts.get(i + 1).copied().unwrap_or(end),
        };
        match words.last_mut() {
            // A space on its own announces the word whose letters come with the next token.
            Some(word) if !begins || word.text.is_empty() => {
                word.text.push_str(part);
                word.end_ms = ms(token_end);
            }
            _ => words.push(Word { text: part.to_owned(), start_ms: ms(*start), end_ms: ms(token_end) }),
        }
    }
    words.retain(|w| !w.text.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(tokens: &[&str], starts: &[f32], durations: &[f32], end: f32) -> Vec<(String, i64, i64)> {
        let tokens: Vec<String> = tokens.iter().map(|t| t.to_string()).collect();
        words(&tokens, starts, durations, end).into_iter().map(|w| (w.text, w.start_ms, w.end_ms)).collect()
    }

    fn word(text: &str, start: i64, end: i64) -> (String, i64, i64) {
        (text.to_owned(), start, end)
    }

    #[test]
    fn tokens_become_words_with_their_punctuation() {
        assert_eq!(
            build(&[" A", "sk", " not", ",", " you", "."], &[0.0, 0.24, 0.4, 0.64, 1.2, 1.36], &[0.16; 6], 2.0),
            [word("Ask", 0, 400), word("not,", 400, 800), word("you.", 1200, 1520)]
        );
    }

    #[test]
    fn the_underscore_of_sentencepiece_is_a_space() {
        assert_eq!(
            build(&["Gu", "ten", "▁Tag", "▁", "auch"], &[0.0, 0.1, 0.5, 0.8, 0.9], &[0.1; 5], 2.0),
            [word("Guten", 0, 200), word("Tag", 500, 600), word("auch", 800, 1000)]
        );
    }

    #[test]
    fn without_durations_a_word_lasts_until_the_next() {
        assert_eq!(build(&[" one", " two"], &[0.2, 0.6], &[], 1.5), [word("one", 200, 600), word("two", 600, 1500)]);
    }

    #[test]
    fn times_stay_inside_the_recording() {
        assert_eq!(build(&[" end"], &[0.9], &[0.3], 1.0), [word("end", 900, 1000)]);
        assert_eq!(build(&[], &[], &[], 1.0), []);
        // Fewer times than tokens: better a shorter list than wrong times.
        assert_eq!(build(&[" a", " b"], &[0.1], &[0.1], 1.0), [word("a", 100, 200)]);
    }
}
