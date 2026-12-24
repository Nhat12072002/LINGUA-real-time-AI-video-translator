//! Writes an answer with the help of an earlier one.
//!
//! A run of the model takes a fixed time and a little more for every token in it, so checking tokens
//! that are probably right is much quicker than writing them one by one. While somebody speaks, the
//! translation of the words so far is a good draft for the translation of the longer line. The model
//! keeps only what it would have written itself: a bad draft costs time, but it changes nothing.

use crate::onnx::Result;
use std::ops::Range;

/// Every token that ends an answer.
pub const STOPS: [i64; 3] = [120_020, 120_001, 120_008];

/// Tokens of the draft that are checked in one run. With more of them, too many are read in vain behind
/// the place where the answer leaves the draft, and a stop signal has to wait longer.
const GUESS: usize = 5;
/// Behind that place, the next word of the answer is looked up in this many tokens of the draft.
const REACH: usize = 12;

/// A prompt is read in pieces of this size, because a run cannot be stopped. For 96 tokens, six runs took
/// 2.9 seconds, as long as a single one.
pub const PIECE: usize = 16;

/// A language model that remembers what it has read.
pub trait LanguageModel {
    /// The tokens that it remembers.
    fn memory(&self) -> &[i64];

    /// Position of the next token.
    fn position(&self) -> i64;

    /// Reads tokens and returns the most likely next one after each of the last `count`.
    /// After an error the memory is as it was.
    fn read(&mut self, tokens: &[i64], count: usize) -> Result<Vec<i64>>;

    /// Removes tokens from the memory. The ones behind them keep their positions.
    fn forget(&mut self, range: Range<usize>) -> Result<()>;

    /// Forgets everything behind `start`, except for the beginning of `tokens` if it stands there.
    /// Returns the length of this beginning. At least one token is left, because the model only
    /// says how the text goes on when it reads something.
    fn recall(&mut self, start: usize, tokens: &[i64]) -> Result<usize> {
        let memory = &self.memory()[start..];
        let known = memory.iter().zip(tokens).take_while(|(a, b)| a == b).count().min(tokens.len() - 1);
        self.forget(start + known..self.memory().len())?;
        Ok(known)
    }
}

#[derive(Debug, PartialEq)]
pub enum Answer {
    /// The model remembers the prompt and this answer.
    Complete(Vec<i64>),
    /// What was written so far, and behind it the unused part of the draft. As a draft for the same
    /// prompt it lets the work go on where it was stopped.
    Stopped(Vec<i64>),
    /// The model did not find an end.
    TooLong(Vec<i64>),
}

/// Answers the prompt that begins at the place `start` of the memory. `stop` is asked before every run
/// of the model, and `show` gets what is written so far after every run.
pub fn answer(
    model: &mut impl LanguageModel,
    start: usize,
    prompt: &[i64],
    draft: &[i64],
    limit: usize,
    stop: &dyn Fn() -> bool,
    show: &mut dyn FnMut(&[i64]) -> Result<()>,
) -> Result<Answer> {
    let text = [prompt, draft].concat();
    let known = model.recall(start, &text)?;
    // When the memory reaches beyond the prompt, then the work on it was stopped, and the draft
    // is what was written until then.
    let certain = prompt.len().max(known + 1);
    let mut answer = draft[..certain - prompt.len()].to_vec();
    let mut unread = text[known..certain].to_vec();
    let mut rest = &draft[answer.len()..];
    let mut guess = &rest[..GUESS.min(rest.len())];
    loop {
        if stop() {
            answer.extend(rest);
            return Ok(Answer::Stopped(answer));
        }
        if unread.len() > PIECE {
            model.read(&unread[..PIECE], 0)?;
            unread.drain(..PIECE);
            continue;
        }
        let next = model.read(&[&unread, guess].concat(), guess.len() + 1)?;
        let right = next.iter().zip(guess).take_while(|(a, b)| a == b).count();
        let next = next[right];
        answer.extend(&guess[..right]);
        rest = &rest[right..];
        model.forget(start + prompt.len() + answer.len()..model.memory().len())?;
        if STOPS.contains(&next) {
            return Ok(Answer::Complete(answer));
        }
        if answer.len() >= limit {
            return Ok(Answer::TooLong(answer));
        }
        answer.push(next);
        show(&answer)?;
        unread = vec![next];
        guess = &[];
        if let Some(place) = rest.iter().take(REACH).position(|token| *token == next) {
            rest = &rest[place + 1..];
            guess = &rest[..GUESS.min(rest.len())];
        }
    }
}

/// A model for tests that goes on the way a function tells it.
#[cfg(test)]
pub struct Toy {
    pub next: fn(&[i64]) -> i64,
    pub memory: Vec<i64>,
    /// Number of tokens in every run.
    pub runs: Vec<usize>,
}

#[cfg(test)]
impl LanguageModel for Toy {
    fn memory(&self) -> &[i64] {
        &self.memory
    }

    fn position(&self) -> i64 {
        self.memory.len() as i64
    }

    fn read(&mut self, tokens: &[i64], count: usize) -> Result<Vec<i64>> {
        self.runs.push(tokens.len());
        self.memory.extend(tokens);
        let end = self.memory.len();
        Ok((end - count..end).map(|i| (self.next)(&self.memory[..=i])).collect())
    }

    fn forget(&mut self, range: Range<usize>) -> Result<()> {
        self.memory.drain(range);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of eight words, or the end of the answer.
    fn next(text: &[i64]) -> i64 {
        let sum: i64 = text.iter().zip(1..).map(|(token, place)| token * place).sum();
        if sum % 20 == 0 || text.len() == 40 { STOPS[1] } else { sum % 8 }
    }

    fn toy() -> Toy {
        Toy { next, memory: vec![], runs: vec![] }
    }

    fn write(model: &mut Toy, prompt: &[i64], draft: &[i64], stop: &dyn Fn() -> bool) -> Answer {
        answer(model, 0, prompt, draft, 100, stop, &mut |_| Ok(())).unwrap()
    }

    /// Prompts with the answers that the model writes token by token.
    fn examples() -> Vec<(Vec<i64>, Vec<i64>)> {
        let mut examples = vec![];
        for first in 0..60 {
            let prompt = vec![first, 7, 3];
            let mut text = prompt.clone();
            while !STOPS.contains(&next(&text)) {
                text.push(next(&text));
            }
            examples.push((prompt, text.split_off(3)));
        }
        examples
    }

    #[test]
    fn a_draft_does_not_change_the_answer() {
        for (prompt, right) in examples() {
            let mut drafts = vec![vec![], right.clone(), [&right[..], &[1, 2, 3]].concat(), vec![4; 30]];
            for i in 0..right.len() {
                let (before, after) = (&right[..i], &right[i + 1..]);
                drafts.extend([before.to_vec(), [before, after].concat(), [before, &[1, 1], after].concat()]);
            }
            for draft in drafts {
                let mut model = toy();
                assert_eq!(write(&mut model, &prompt, &draft, &|| false), Answer::Complete(right.clone()));
                assert_eq!(model.memory, [&prompt[..], &right].concat(), "{draft:?}");
            }
        }
    }

    #[test]
    fn a_good_draft_saves_runs() {
        let (prompt, right) = examples().into_iter().max_by_key(|(_, right)| right.len()).unwrap();
        assert!(right.len() > 20);
        let runs = |draft: &[i64]| {
            let mut model = toy();
            write(&mut model, &prompt, draft, &|| false);
            model.runs
        };
        assert_eq!(runs(&[]).len(), right.len() + 1);
        assert_eq!(runs(&right).len(), right.len() / (GUESS + 1) + 1);
        // One word is missing in the draft. Behind it, the draft fits again.
        assert!(runs(&[&right[..7], &right[8..]].concat()).len() < right.len() / 2);
    }

    #[test]
    fn stopped_work_goes_on_later() {
        for (prompt, right) in examples() {
            let draft = [&[1], &right[..right.len() / 2]].concat();
            for limit in 1..right.len() {
                let mut model = toy();
                let stop = {
                    let runs = std::cell::Cell::new(0);
                    move || runs.replace(runs.get() + 1) == limit
                };
                let Answer::Stopped(draft) = write(&mut model, &prompt, &draft, &stop) else { continue };
                assert_eq!(model.runs.len(), limit);
                assert_eq!(write(&mut model, &prompt, &draft, &|| false), Answer::Complete(right.clone()));
                // Neither the prompt nor the words that were written are read again.
                assert!(model.runs[limit] <= 1 + GUESS);
            }
        }
    }

    #[test]
    fn a_long_prompt_is_read_in_pieces() {
        let mut model = Toy { next: |text| if text.len() == 153 { STOPS[0] } else { 5 }, ..toy() };
        let prompt: Vec<i64> = (0..150).collect();
        let asked = std::cell::Cell::new(0);
        let stop = || asked.replace(asked.get() + 1) == 1;
        assert_eq!(write(&mut model, &prompt, &[5, 6], &stop), Answer::Stopped(vec![5, 6]));
        assert_eq!(write(&mut model, &prompt, &[5, 6], &|| false), Answer::Complete(vec![5, 5, 5]));
        assert_eq!(
            model.runs,
            [PIECE, PIECE, PIECE, PIECE, PIECE, PIECE, PIECE, PIECE, PIECE, 150 - 9 * PIECE + 2, 1, 1]
        );
    }

    #[test]
    fn an_answer_without_an_end_is_given_up() {
        let mut model = Toy { next: |_| 5, ..toy() };
        let result = answer(&mut model, 0, &[1, 2], &[], 10, &|| false, &mut |_| Ok(())).unwrap();
        assert_eq!(result, Answer::TooLong(vec![5; 10]));
    }
}
