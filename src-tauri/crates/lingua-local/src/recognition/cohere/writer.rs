//! Decides what the decoder reads next and collects the text.
//!
//! For every token it reads, the decoder says which one follows. Alone it needs one run for each
//! token of the text, but it can check many guessed tokens in a single run. The guess comes from a
//! draft, such as the text of the same line a second ago. Only what the decoder chooses itself gets
//! into the text, so a wrong draft costs time and nothing else. This needs a decoder whose answer for
//! a token does not depend on the guesses behind it, see `graph.rs`.

use std::ops::Range;

/// Most tokens of the draft in one run. A run with so many takes about as long as two with one.
const GUESS: usize = 24;

/// Sometimes the decoder repeats a few tokens until the budget is used up, most often in Chinese. This
/// many tokens in a row that only repeat themselves are too many. People do say "no, no, no, no".
const REPEATED: usize = 16;
/// Most tokens in the part that repeats.
const LONGEST_REPEATED: usize = 12;
/// How often a repetition is cut out before the text ends there.
const MOST_CUTS: usize = 3;

pub struct Writer {
    prompt: Vec<i64>,
    /// The token behind the last word.
    end: i64,
    /// Most tokens that the text may have.
    budget: usize,
    draft: Vec<i64>,
    /// The part of the draft that the decoder checks in the next run.
    guess: Range<usize>,
    text: Vec<i64>,
    /// Places in the text and tokens that must not stand there, because a repetition began with them.
    forbidden: Vec<(usize, i64)>,
    cuts: usize,
    is_complete: bool,
}

impl Writer {
    pub fn new(prompt: Vec<i64>, end: i64, budget: usize, draft: Vec<i64>) -> Self {
        let mut writer = Self {
            prompt,
            end,
            budget,
            draft,
            guess: 0..0,
            text: vec![],
            forbidden: vec![],
            cuts: 0,
            is_complete: false,
        };
        writer.guess_from(0, GUESS);
        writer
    }

    /// What the decoder reads next, and how many tokens before that it knows already. `None` when
    /// the text is complete. The cache needs places for the prompt and the budget.
    pub fn to_read(&self) -> Option<(Vec<i64>, usize)> {
        if self.is_complete {
            return None;
        }
        let (mut tokens, known) = match self.text.last() {
            Some(last) => (vec![*last], self.prompt.len() + self.text.len() - 1),
            None => (self.prompt.clone(), 0),
        };
        tokens.extend(&self.draft[self.guess.clone()]);
        Some((tokens, known))
    }

    /// Takes the answers of the decoder: for each token that it read, how well every token would follow.
    pub fn take<'a>(&mut self, scores: impl Iterator<Item = &'a [f32]>) {
        // What follows inside the prompt is of no interest.
        let known = if self.text.is_empty() { self.prompt.len() - 1 } else { 0 };
        for (place, scores) in (self.guess.start..).zip(scores.skip(known)) {
            let token = self.best(scores);
            if token == self.end {
                self.is_complete = true;
                return;
            }
            self.text.push(token);
            if let Some(once) = without_repetition(&self.text) {
                self.cut(once);
                self.follow(place);
                return;
            }
            if self.text.len() >= self.budget {
                self.is_complete = true;
                return;
            }
            if place == self.guess.end || self.draft[place] != token {
                self.follow(place);
                return;
            }
        }
    }

    /// The token that follows best among those that are allowed here.
    fn best(&self, scores: &[f32]) -> i64 {
        let is_allowed = |token: &i64| !self.forbidden.contains(&(self.text.len(), *token));
        let tokens = (0..).zip(scores).filter(|(token, _)| is_allowed(token));
        tokens.fold((self.end, f32::MIN), |best, (token, score)| if *score > best.1 { (token, *score) } else { best }).0
    }

    /// Takes a repetition out of the text and lets the decoder try something else there.
    fn cut(&mut self, length: usize) {
        self.forbidden.retain(|(place, _)| *place <= length);
        self.forbidden.push((length, self.text[length]));
        self.text.truncate(length);
        self.cuts += 1;
        self.is_complete = self.cuts >= MOST_CUTS;
    }

    /// The decoder has written something else than the draft has at `place`. Goes on behind the same
    /// token in the draft, the nearest one if there are several.
    fn follow(&mut self, place: usize) {
        match self.text.last().and_then(|last| behind(&self.draft, *last, place)) {
            Some(next) => self.guess_from(next, GUESS),
            // Perhaps only this token is another one, and the draft is right again behind it.
            None => self.guess_from(place + 1, 1),
        }
    }

    fn guess_from(&mut self, place: usize, most: usize) {
        // Behind the guess the decoder adds one token of its own.
        let most = most.min(self.budget.saturating_sub(self.text.len() + 1));
        let start = place.min(self.draft.len());
        self.guess = start..self.draft.len().min(start + most);
    }

    pub fn text(&self) -> &[i64] {
        &self.text
    }

    /// The draft for the next text of the same line. If the work was stopped, the rest of the old
    /// draft is still the best guess for what follows.
    pub fn into_draft(mut self) -> Vec<i64> {
        if !self.is_complete {
            self.text.extend(&self.draft[self.guess.start..]);
        }
        self.text
    }
}

/// The length of the text when the part that repeats itself at the end stands there only once. `None`
/// when nothing repeats too often.
fn without_repetition(text: &[i64]) -> Option<usize> {
    (1..=LONGEST_REPEATED).find_map(|size| {
        let start = text.len().checked_sub(size * REPEATED.div_ceil(size).max(4))?;
        let repeated = &text[start..];
        (repeated[size..] == repeated[..repeated.len() - size]).then_some(start + size)
    })
}

/// The place behind `token`, the nearest one to `place` if the token occurs several times.
fn behind(tokens: &[i64], token: i64, place: usize) -> Option<usize> {
    (1..=tokens.len()).filter(|next| tokens[next - 1] == token).min_by_key(|next| next.abs_diff(place))
}

/// One draft from two for the same sound: the `better` one first, and then what only `longer` has.
pub fn join(mut better: Vec<i64>, longer: &[i64]) -> Vec<i64> {
    let common = |length: usize| behind(longer, better[length - 1], length);
    let rest = (1..=better.len()).rev().find_map(common).unwrap_or(0);
    better.extend(&longer[rest..]);
    better
}

#[cfg(test)]
mod tests {
    use super::*;

    const END: i64 = 0;
    const PROMPT: [i64; 3] = [1, 2, 3];
    const VOCABULARY: usize = 100;
    const BUDGET: usize = 60;

    /// A decoder that wants to write one certain text. It remembers what it has read, as the real one does.
    struct Decoder {
        wanted: Vec<i64>,
        read: Vec<i64>,
        runs: usize,
    }

    impl Decoder {
        fn new(wanted: &[i64]) -> Self {
            Self { wanted: wanted.to_vec(), read: vec![], runs: 0 }
        }

        /// Answers once. `false` when the text is complete.
        fn run(&mut self, writer: &mut Writer) -> bool {
            let Some((tokens, known)) = writer.to_read() else { return false };
            assert!(known <= self.read.len(), "the decoder has not read so much");
            assert!(known + tokens.len() < PROMPT.len() + BUDGET, "the cache is too short");
            self.runs += 1;
            self.read.truncate(known);
            let scores: Vec<Vec<f32>> = tokens
                .iter()
                .map(|token| {
                    self.read.push(*token);
                    let text = self.read.strip_prefix(&PROMPT);
                    let rest = text.and_then(|text| self.wanted.strip_prefix(text));
                    // Behind a wrong word it writes nonsense.
                    let next = rest.map_or(99, |rest| *rest.first().unwrap_or(&END));
                    (0..VOCABULARY).map(|token| if token as i64 == next { 1.0 } else { 0.0 }).collect()
                })
                .collect();
            writer.take(scores.iter().map(Vec::as_slice));
            true
        }
    }

    fn writer(draft: &[i64]) -> Writer {
        Writer::new(PROMPT.to_vec(), END, BUDGET, draft.to_vec())
    }

    /// Writes `wanted` with a draft. Returns the number of runs.
    #[track_caller]
    fn runs(wanted: &[i64], draft: &[i64]) -> usize {
        let (mut decoder, mut writer) = (Decoder::new(wanted), writer(draft));
        while decoder.run(&mut writer) {}
        assert_eq!(writer.text(), wanted, "with the draft {draft:?}");
        assert_eq!(writer.into_draft(), wanted);
        decoder.runs
    }

    fn numbers(range: Range<i64>) -> Vec<i64> {
        range.collect()
    }

    #[test]
    fn without_a_draft_every_token_takes_one_run() {
        assert_eq!(runs(&numbers(10..30), &[]), 21);
        assert_eq!(runs(&[], &[]), 1);
    }

    #[test]
    fn a_draft_is_checked_in_one_run() {
        assert_eq!(runs(&numbers(10..30), &numbers(10..30)), 1);
        // The next words are new.
        assert_eq!(runs(&numbers(10..33), &numbers(10..30)), 4);
        // A long draft needs a second run.
        assert_eq!(runs(&numbers(10..50), &numbers(10..50)), 2);
    }

    #[test]
    fn writing_goes_on_behind_a_difference() {
        let wanted = numbers(10..30);
        let draft = |place: usize, tokens: &[i64]| [&wanted[..place], tokens, &wanted[place + 1..]].concat();
        // The first run finds the difference, the second one a word that both have, and the third one
        // checks the rest.
        assert_eq!(runs(&wanted, &draft(0, &[80])), 3);
        assert_eq!(runs(&wanted, &draft(10, &[80])), 3);
        assert_eq!(runs(&wanted, &draft(10, &[])), 3);
        // Here the word is only a little further on.
        assert_eq!(runs(&wanted, &draft(10, &[80, 81, 20])), 2);
        // The sound ended in the middle of a word.
        assert_eq!(runs(&wanted, &[&wanted[..18], &[80, 81]].concat()), 3);
    }

    #[test]
    fn the_nearest_place_counts_when_a_word_repeats() {
        let wanted = [10, 11, 12, 13, 20, 14, 15, 16, 20, 17, 18, 19];
        for place in [4, 8] {
            let mut draft = wanted.to_vec();
            draft.insert(place, 80);
            assert_eq!(runs(&wanted, &draft), 2);
        }
    }

    #[test]
    fn a_wrong_draft_never_changes_the_text() {
        let wanted: Vec<i64> = (0..40).map(|i| 10 + i * i % 7 + i / 14).collect();
        let mut seed = 1u32;
        for length in 0..200 {
            let mut random = || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                i64::from(seed >> 16) % 10 + 9
            };
            runs(&wanted, &(0..length).map(|_| random()).collect::<Vec<_>>());
        }
        // Not even when the draft contains the token of the end.
        runs(&wanted, &[END, 10, END, 11]);
    }

    #[test]
    fn a_text_never_gets_longer_than_the_budget() {
        let endless: Vec<i64> = (0..200).map(|i| 10 + i % 50).collect();
        for draft in [&endless[..0], &endless[..55], &endless, &endless[7..]] {
            let (mut decoder, mut writer) = (Decoder::new(&endless), writer(draft));
            while decoder.run(&mut writer) {}
            assert_eq!(writer.text(), &endless[..BUDGET]);
        }
    }

    #[test]
    fn a_repetition_is_too_much_only_when_it_is_long() {
        let repeat = |tokens: &[i64], times: usize| [&[9][..], &tokens.repeat(times)].concat();
        assert_eq!(without_repetition(&[]), None);
        assert_eq!(without_repetition(&numbers(10..60)), None);
        for (tokens, times) in [(&[10][..], 16), (&[10, 11], 8), (&[10, 11, 12], 6), (&[1, 2, 3, 4, 5, 6, 7, 8], 4)] {
            assert_eq!(without_repetition(&repeat(tokens, times - 1)), None, "{tokens:?}");
            assert_eq!(without_repetition(&repeat(tokens, times)), Some(1 + tokens.len()));
        }
    }

    /// Writes with a decoder that repeats two tokens for ever, and is right again when it gets past them.
    fn written_without_end(draft: &[i64]) -> (Vec<i64>, usize) {
        let mut writer = writer(draft);
        let mut runs = 0;
        while let Some((tokens, known)) = writer.to_read() {
            runs += 1;
            let first = if known == 0 { PROMPT.len() - 1 } else { 0 };
            let scores: Vec<Vec<f32>> = (0..tokens.len())
                .map(|i| {
                    let mut scores = vec![0.0; VOCABULARY];
                    let next = match tokens[i] {
                        _ if i < first => 0,
                        10 => 11,
                        20 => 21,
                        21 => END as usize,
                        _ => 10,
                    };
                    (scores[next], scores[20]) = (1.0, 0.5);
                    scores
                })
                .collect();
            writer.take(scores.iter().map(Vec::as_slice));
        }
        (writer.into_draft(), runs)
    }

    #[test]
    fn an_endless_repetition_is_cut_out() {
        let (text, runs) = written_without_end(&[]);
        // The repeated part stays once, and the second best token leads out of it.
        assert_eq!(text, [10, 11, 20, 21]);
        assert!(runs < 25, "{runs} runs");
    }

    #[test]
    fn a_draft_does_not_bring_a_repetition_back() {
        let text = written_without_end(&[]).0;
        for draft in [vec![10, 11].repeat(30), vec![11, 10].repeat(9), [&text[..], &[10, 11].repeat(20)].concat()] {
            assert_eq!(written_without_end(&draft).0, text, "{draft:?}");
        }
    }

    #[test]
    fn writing_ends_when_every_way_leads_to_a_repetition() {
        let mut writer = writer(&[]);
        let mut runs = 0;
        while let Some((tokens, _)) = writer.to_read() {
            runs += 1;
            // Always the last token again, or the next number where that is forbidden.
            let scores: Vec<Vec<f32>> = tokens
                .iter()
                .map(|token| {
                    let mut scores = vec![0.0; VOCABULARY];
                    (scores[*token as usize], scores[*token as usize + 1]) = (1.0, 0.5);
                    scores
                })
                .collect();
            writer.take(scores.iter().map(Vec::as_slice));
        }
        assert_eq!(writer.text().len(), MOST_CUTS);
        assert!(runs < MOST_CUTS * (REPEATED + 1), "{runs} runs");
    }

    #[test]
    fn two_drafts_become_one() {
        let join = |better: &[i64], longer: &[i64]| join(better.to_vec(), longer);
        assert_eq!(join(&[], &[10, 11]), [10, 11]);
        assert_eq!(join(&[10, 11], &[]), [10, 11]);
        assert_eq!(join(&[10, 11, 12], &[10, 80, 12, 13, 14]), [10, 11, 12, 13, 14]);
        // The end of the better one is only a full stop where the sound ended.
        assert_eq!(join(&[10, 11, 12, 90], &[10, 11, 12, 13]), [10, 11, 12, 90, 13]);
        // The nearest place counts when a word repeats.
        assert_eq!(join(&[10, 11, 10], &[10, 11, 10, 12]), [10, 11, 10, 12]);
        assert_eq!(join(&[10], &[20, 21]), [10, 20, 21]);
    }

    #[test]
    fn a_stopped_text_is_still_a_draft() {
        let (old, new) = (numbers(10..50), [&[80][..], &numbers(11..50)].concat());
        let (mut decoder, mut writer) = (Decoder::new(&new), writer(&old));
        decoder.run(&mut writer);
        decoder.run(&mut writer);
        assert_eq!(writer.text(), &new[..3]);
        assert_eq!(writer.into_draft(), new);
        // Stopped before the first run.
        assert_eq!(self::writer(&old).into_draft(), old);
    }
}
