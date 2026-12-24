//! Hy-MT3 as a translator of dialogue.
//!
//! The whole dialogue is one chat with the model. The instruction stands in the
//! first message, every line is a message and every translation an answer. The
//! model therefore sees the last lines as context at no extra cost, and a line
//! takes one to two seconds on a laptop processor.
//!
//! A line can be translated again and again while it grows. Then only its new
//! words are read, and the last translation is the draft of the next one.

use super::repair::repaired;
use super::text_model::{Shape, TextModel};
use super::writer::{self, Answer, LanguageModel, PIECE};
use crate::onnx::{Graph, Result};
use lingua_providers::{ContextLine, TranslationRequest};
use lingua_types::{GlossaryEntry, find_language};
use std::collections::VecDeque;
use std::path::Path;
use tokenizers::{DecodeOptions, EncodeOptions, Tokenizer};

const SHAPE: Shape = Shape { layers: 32, heads: 4, head_size: 128 };

const BEGIN: &str = "<｜hy_begin▁of▁sentence｜>";
const USER: &str = "<｜hy_User｜>";
const ASSISTANT: &str = "<｜hy_Assistant｜>";
const END_OF_ANSWER: &str = "<｜hy_place▁holder▁no▁2｜>";

/// More lines cost memory and time but did not improve the translations.
const MAX_LINES: usize = 6;
/// Lines that are read again when the dialogue did not continue from the cache.
const CATCH_UP_LINES: usize = 2;
/// The positions of the model end at 8192. Starting over earlier is cheap.
const MAX_POSITION: i64 = 6_000;

/// The model sometimes answers with the last translation again. Shorter lines
/// such as "Yes." repeat in real dialogue.
const MIN_REPEATED: usize = 12;

/// A line of the dialogue and its translation.
type Line = (String, String);

/// A finished line in the memory of the model.
struct Turn {
    line: Line,
    tokens: usize,
}

/// The line that was translated last. It may still grow, or it is finished: that shows when a later
/// request has it in its context.
struct Open {
    original: String,
    /// `None` when the work was stopped.
    translation: Option<String>,
    context: Vec<Line>,
    prompt: Vec<i64>,
    /// The translation, or the part of it that was written.
    answer: Vec<i64>,
}

pub struct DialogueTranslator<M = TextModel> {
    model: M,
    tokenizer: Tokenizer,
    /// Language of the translations in the chat. A change starts a new chat.
    target: Option<String>,
    /// Start of the chat with the instruction.
    opening: Vec<i64>,
    /// The model remembers the opening, then these lines, and then what it has read for the open one.
    turns: VecDeque<Turn>,
    open: Option<Open>,
}

impl DialogueTranslator {
    pub fn load(folder: &Path, graph: &Graph) -> Result<Self> {
        let tokenizer = tokenizers::from_file(folder.join("tokenizer.json"))?;
        Ok(Self::new(TextModel::load(&folder.join("model.onnx"), graph, SHAPE)?, tokenizer))
    }
}

impl<M: LanguageModel> DialogueTranslator<M> {
    fn new(model: M, tokenizer: Tokenizer) -> Self {
        Self { model, tokenizer, target: None, opening: vec![], turns: VecDeque::new(), open: None }
    }

    /// Returns `None` when `stop` asked to give up. It is asked before every run of the model.
    /// `show` gets the unfinished translation after every run.
    pub fn translate(
        &mut self,
        request: &TranslationRequest,
        stop: &dyn Fn() -> bool,
        show: &dyn Fn(&str),
    ) -> Result<Option<String>> {
        let result = self.translate_line(request, stop, show);
        if result.is_err() {
            self.target = None;
        }
        result
    }

    fn translate_line(
        &mut self,
        request: &TranslationRequest,
        stop: &dyn Fn() -> bool,
        show: &dyn Fn(&str),
    ) -> Result<Option<String>> {
        if self.target.as_ref() != Some(&request.target_language) || self.model.position() > MAX_POSITION {
            self.start_over(&request.target_language)?;
        }
        let context = known_lines(&request.context);
        let draft = self.open.take_if(|open| {
            // The answer to the first words repeated the line before, and the other lines were forgotten. With
            // more words they are useful again.
            let has_lost_lines = self.turns.is_empty() && !context.is_empty() && open.original != request.text;
            open.context == context && has_lost_lines
        });
        let is_same_place = self.open.as_ref().is_some_and(|open| open.context == context);
        if !is_same_place && !self.follow(&context, stop)? {
            return Ok(None);
        }
        self.open = self.open.take().or(draft);
        let translation = self.answer(request, &context, stop, show)?;
        let is_wrong = |answer: &String| {
            let repeats_last = |last| repeats(last, &one_line(&request.text), answer);
            answer.is_empty() || context.last().is_some_and(repeats_last)
        };
        if !self.turns.is_empty() && translation.as_ref().is_some_and(is_wrong) {
            // Without the other lines there is nothing to repeat, and nothing that silences the model.
            self.turns.clear();
            self.open = None;
            return self.answer(request, &context, stop, show);
        }
        Ok(translation)
    }

    /// Translates the line behind the finished ones.
    fn answer(
        &mut self,
        request: &TranslationRequest,
        context: &[Line],
        stop: &dyn Fn() -> bool,
        show: &dyn Fn(&str),
    ) -> Result<Option<String>> {
        let line = one_line(&request.text);
        let terms = with_terms(&request.glossary, &instruction(&request.target_language), &line);
        let text = self.plain(terms.as_deref().unwrap_or(&line))?;
        // A translation is rarely more than twice as long as its original.
        let limit = text.len() * 3 + 24;
        let prompt = self.message(text, terms.is_some())?;
        if let Some(open) = &self.open
            && open.prompt == prompt
            && open.translation.is_some()
        {
            return Ok(open.translation.clone());
        }

        let draft = self.open.take().map_or(vec![], |open| open.answer);
        let (start, tokenizer) = (self.end_of_turns(), &self.tokenizer);
        let written = |answer: &[i64]| -> Result<String> {
            Ok(repaired(decoded(tokenizer, answer)?, &line, &request.target_language))
        };
        let mut show = |answer: &[i64]| {
            let text = written(answer)?;
            // A letter can consist of several tokens. Until the last one it is a replacement sign.
            if !text.is_empty() && !text.ends_with('\u{fffd}') {
                show(&text);
            }
            Ok(())
        };
        let (answer, translation) =
            match writer::answer(&mut self.model, start, &prompt, &draft, limit, stop, &mut show)? {
                Answer::Complete(answer) => {
                    let translation = written(&answer)?;
                    (answer, Some(translation))
                }
                Answer::Stopped(draft) => (draft, None),
                Answer::TooLong(answer) => {
                    // It would spoil the lines after it.
                    let translation = written(&answer)?;
                    self.start_over(&request.target_language)?;
                    return Ok(Some(translation));
                }
            };
        self.open = Some(Open {
            original: request.text.clone(),
            translation: translation.clone(),
            context: context.to_vec(),
            prompt,
            answer,
        });
        Ok(translation)
    }

    /// Makes the finished lines in the memory the ones that come before the current line.
    /// Returns false when it was stopped.
    fn follow(&mut self, context: &[Line], stop: &dyn Fn() -> bool) -> Result<bool> {
        if let Some(open) = self.open.take()
            && let Some(translation) = open.translation
        {
            let line = (open.original, translation);
            if context.iter().rev().take(CATCH_UP_LINES + 1).any(|known| *known == line) {
                self.add_turn(line);
            }
        }
        let cached: Vec<&Line> = self.turns.iter().map(|turn| &turn.line).collect();
        let (keep, missing) = overlap(&cached, &context.iter().collect::<Vec<_>>());
        let old: usize = self.turns.drain(..self.turns.len() - keep).map(|turn| turn.tokens).sum();
        if old > 0 {
            self.model.forget(self.opening.len()..self.opening.len() + old)?;
        }
        for (original, translation) in &context[context.len() - missing..] {
            let mut tokens = self.message(self.plain(original)?, false)?;
            tokens.extend(self.plain(translation)?);
            let known = self.model.recall(self.end_of_turns(), &tokens)?;
            for piece in tokens[known..].chunks(PIECE) {
                if stop() {
                    return Ok(false);
                }
                self.model.read(piece, 0)?;
            }
            self.add_turn((original.clone(), translation.clone()));
        }
        Ok(true)
    }

    /// Everything behind the finished lines belongs to this one.
    fn add_turn(&mut self, line: Line) {
        let tokens = self.model.memory().len() - self.end_of_turns().max(self.opening.len());
        self.turns.push_back(Turn { line, tokens });
    }

    /// Where the open line begins in the memory. The opening belongs to the first line.
    fn end_of_turns(&self) -> usize {
        let tokens: usize = self.turns.iter().map(|turn| turn.tokens).sum();
        if tokens == 0 { 0 } else { self.opening.len() + tokens }
    }

    fn start_over(&mut self, target: &str) -> Result<()> {
        self.turns.clear();
        (self.open, self.target) = (None, None);
        self.model.forget(0..self.model.memory().len())?;
        self.opening = self.special(&format!("{BEGIN}{USER}{}", instruction(target)))?;
        self.target = Some(target.into());
        Ok(())
    }

    /// The next message of the user with everything around it. The first one follows the instruction,
    /// unless it brings its own.
    fn message(&self, text: Vec<i64>, has_instruction: bool) -> Result<Vec<i64>> {
        let is_first = self.turns.is_empty();
        let mut message = if is_first { self.opening.clone() } else { vec![] };
        if !is_first || has_instruction {
            message.extend(self.special(&format!("{END_OF_ANSWER}{USER}"))?);
        }
        message.extend(text);
        message.extend(self.special(ASSISTANT)?);
        Ok(message)
    }

    /// Text with the control tokens of the chat.
    fn special(&self, text: &str) -> Result<Vec<i64>> {
        self.encode(text, EncodeOptions::no_specials())
    }

    /// Text of the dialogue. A control token inside it is only text.
    fn plain(&self, text: &str) -> Result<Vec<i64>> {
        self.encode(text, EncodeOptions::no_specials().with_encode_special_tokens(true))
    }

    fn encode(&self, text: &str, options: EncodeOptions) -> Result<Vec<i64>> {
        let encoded = self.tokenizer.encode(text, &options).wait()?;
        Ok(encoded.iter().flat_map(|e| e.ids()).map(|id| *id as i64).collect())
    }
}

fn decoded(tokenizer: &Tokenizer, answer: &[i64]) -> Result<String> {
    let ids: Vec<u32> = answer.iter().map(|token| *token as u32).collect();
    Ok(one_line(&tokenizer.decode(&ids, &DecodeOptions::default())?))
}

/// The last lines of the context that have a translation.
fn known_lines(context: &[ContextLine]) -> Vec<Line> {
    let known = context.iter().filter_map(|line| Some((line.original.clone(), line.translation.clone()?)));
    let mut lines: Vec<Line> = known.collect();
    lines.drain(..lines.len().saturating_sub(MAX_LINES));
    lines
}

/// Compares the lines in the memory with the wanted ones. Returns how many of them can stay
/// (the newest ones) and how many wanted lines have to be read.
fn overlap<T: PartialEq>(cached: &[T], wanted: &[T]) -> (usize, usize) {
    for missing in 0..=CATCH_UP_LINES.min(wanted.len()) {
        let known = &wanted[..wanted.len() - missing];
        let same = cached.iter().rev().zip(known.iter().rev()).take_while(|(a, b)| a == b).count();
        if same > 0 {
            return (same, missing);
        }
    }
    (0, CATCH_UP_LINES.min(wanted.len()))
}

fn language_name(code: &str) -> &str {
    match code {
        "zh-Hans" => "Simplified Chinese",
        "zh-Hant" => "Traditional Chinese",
        _ => find_language(code).map_or(code, |l| l.name),
    }
}

/// The wording follows the documentation of the model. The styles described there
/// made no difference in tests, so LINGUA does not offer any for this model.
fn instruction(target: &str) -> String {
    let language = language_name(target);
    format!(
        "Translate the following text into {language}. Note that you should only output the translated result without \
         any additional explanation:\n\n"
    )
}

/// True when the answer belongs to the line before. Often the model changes a few words of it.
fn repeats((original, translation): &Line, line: &str, answer: &str) -> bool {
    line.chars().count() >= MIN_REPEATED
        && original != line
        && !alike(original, line)
        && (translation == answer || alike(translation, answer))
}

/// True when most words of the shorter text stand in the same order in the other one, without a gap.
fn alike(a: &str, b: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
        words.map(str::to_lowercase).collect()
    };
    let (a, b) = (words(a), words(b));
    let same_from = |i: usize, j: usize| a[i..].iter().zip(&b[j..]).take_while(|(a, b)| a == b).count();
    let same = (0..a.len()).flat_map(|i| (0..b.len()).map(move |j| (i, j))).map(|(i, j)| same_from(i, j)).max();
    same.is_some_and(|same| same >= 3 && same * 3 >= a.len().min(b.len()) * 2)
}

/// A complete message with the terms the user defined, or `None` when there are none.
fn with_terms(glossary: &[GlossaryEntry], instruction: &str, line: &str) -> Option<String> {
    if glossary.is_empty() {
        return None;
    }
    let terms: String =
        glossary.iter().map(|e| format!("{} translates to {}\n", e.source_term, e.target_term)).collect();
    Some(format!("Reference the following translations:\n{terms}\n{instruction}{line}"))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translation::writer::{STOPS, Toy};
    use lingua_types::GlossaryKind;
    use serde_json::{Map, json};
    use std::cell::{Cell, RefCell};

    const USER_ID: i64 = 120_006;
    const ASSISTANT_ID: i64 = 120_007;

    /// A tokenizer that takes every letter as a token. Its number is its place in ASCII.
    fn letters() -> Tokenizer {
        let mut vocabulary: Map<_, _> = (0..127u8).map(|code| (char::from(code).to_string(), code.into())).collect();
        let special = [(120_000, BEGIN), (USER_ID, USER), (ASSISTANT_ID, ASSISTANT), (STOPS[0], END_OF_ANSWER)];
        let added = special.map(|(id, content)| {
            vocabulary.insert(content.into(), id.into());
            json!({"id": id, "content": content, "single_word": false, "lstrip": false, "rstrip": false,
                "normalized": false, "special": true})
        });
        let model = json!({"type": "BPE", "vocab": vocabulary, "merges": []});
        let tokenizer = json!({"version": "1.0", "added_tokens": added, "decoder": {"type": "Fuse"}, "model": model});
        tokenizers::from_str(&tokenizer.to_string()).unwrap()
    }

    /// Answers every message with the same text in capital letters.
    fn loud(chat: &[i64]) -> i64 {
        let behind = |marks: &[i64]| chat.iter().rposition(|token| marks.contains(token)).unwrap() + 1;
        let (message, answer) = (behind(&[USER_ID, 10]), behind(&[ASSISTANT_ID]));
        let letter = chat[message..answer - 1].get(chat.len() - answer);
        letter.map_or(STOPS[0], |letter| i64::from((*letter as u8).to_ascii_uppercase()))
    }

    fn translator(next: fn(&[i64]) -> i64) -> DialogueTranslator<Toy> {
        DialogueTranslator::new(Toy { next, memory: vec![], runs: vec![] }, letters())
    }

    fn request(text: &str, context: &[(&str, &str)]) -> TranslationRequest {
        let line = |(original, translation): &(&str, &str)| ContextLine {
            speaker: None,
            original: (*original).into(),
            translation: Some((*translation).into()),
        };
        TranslationRequest {
            text: text.into(),
            source_language: None,
            target_language: "vi".into(),
            style: Default::default(),
            speaker: None,
            context: context.iter().map(line).collect(),
            glossary: vec![],
        }
    }

    fn entry(source: &str, target: &str, kind: GlossaryKind) -> GlossaryEntry {
        GlossaryEntry {
            id: String::new(),
            source_term: source.into(),
            target_term: target.into(),
            source_language: None,
            target_language: None,
            kind,
            case_sensitive: false,
            note: None,
            enabled: true,
            created_at: 0,
            updated_at: 0,
        }
    }

    impl DialogueTranslator<Toy> {
        fn finish(&mut self, request: &TranslationRequest) -> String {
            self.model.runs.clear();
            self.translate(request, &|| false, &|_| ()).unwrap().unwrap()
        }

        fn stop_after(&mut self, runs: usize, request: &TranslationRequest) {
            let asked = Cell::new(0);
            let stop = || asked.replace(asked.get() + 1) == runs;
            assert_eq!(self.translate(request, &stop, &|_| ()).unwrap(), None);
        }

        /// What the model remembers behind the instruction, with `<` for the user, `>` for the assistant
        /// and `|` for the end of an answer.
        fn chat(&self) -> String {
            let sign = |token: &i64| match *token {
                USER_ID => '<',
                ASSISTANT_ID => '>',
                token if token == STOPS[0] => '|',
                letter => char::from(letter as u8),
            };
            self.model.memory.strip_prefix(&self.opening[..]).unwrap().iter().map(sign).collect()
        }
    }

    #[test]
    fn a_growing_line_is_read_only_once() {
        let mut translator = translator(loud);
        assert_eq!(translator.finish(&request("good mor", &[])), "GOOD MOR");
        let drafts = RefCell::new(vec![]);
        translator.model.runs.clear();
        let show = |draft: &str| drafts.borrow_mut().push(draft.to_owned());
        let answer = translator.translate(&request("good morning", &[]), &|| false, &show).unwrap();
        assert_eq!(answer.unwrap(), "GOOD MORNING");
        assert_eq!(translator.chat(), "good morning>GOOD MORNING");
        // Four new letters and the mark behind them, together with the first part of the last answer. Then the
        // rest of that answer, and the new letters one by one.
        assert_eq!(translator.model.runs, [4 + 1 + 5, 1 + 2, 1, 1, 1, 1]);
        assert_eq!(*drafts.borrow(), ["GOOD M", "GOOD MORN", "GOOD MORNI", "GOOD MORNIN", "GOOD MORNING"]);
        // Nothing has changed, so there is nothing to do.
        assert_eq!(translator.finish(&request("good morning", &[])), "GOOD MORNING");
        assert!(translator.model.runs.is_empty());
    }

    #[test]
    fn a_finished_line_is_the_context_of_the_next_one() {
        let mut translator = translator(loud);
        translator.finish(&request("hi", &[]));
        translator.finish(&request("how", &[("hi", "HI")]));
        translator.finish(&request("how are you", &[("hi", "HI")]));
        assert_eq!(translator.chat(), "hi>HI|<how are you>HOW ARE YOU");
        // The unfinished line was not kept, and the finished one was not read again.
        translator.finish(&request("ok", &[("hi", "HI"), ("how are you", "HOW ARE YOU")]));
        assert_eq!(translator.chat(), "hi>HI|<how are you>HOW ARE YOU|<ok>OK");
        assert_eq!(translator.model.runs[0], "|<ok>".len());
    }

    #[test]
    fn a_line_that_the_model_does_not_know_is_read() {
        let mut translator = translator(loud);
        translator.finish(&request("hi", &[]));
        translator.finish(&request("ok", &[("hi", "HI"), ("bye", "Tschau")]));
        assert_eq!(translator.chat(), "hi>HI|<bye>Tschau|<ok>OK");
        // The user corrected the last translation.
        translator.finish(&request("so", &[("hi", "HI"), ("bye", "Tschau"), ("ok", "Gut")]));
        assert_eq!(translator.chat(), "hi>HI|<bye>Tschau|<ok>Gut|<so>SO");
    }

    #[test]
    fn only_the_last_lines_are_kept() {
        let mut translator = translator(loud);
        let lines = [("a", "A"), ("b", "B"), ("c", "C"), ("d", "D"), ("e", "E"), ("f", "F"), ("g", "G"), ("h", "H")];
        for (i, (line, _)) in lines.iter().enumerate() {
            translator.finish(&request(line, &lines[..i]));
        }
        assert_eq!(translator.chat(), "|<b>B|<c>C|<d>D|<e>E|<f>F|<g>G|<h>H");
    }

    #[test]
    fn a_stopped_line_goes_on_where_it_was() {
        let mut translator = translator(loud);
        let context = [("a", "A"), ("b", "B")];
        // Before the model has seen the whole instruction.
        translator.stop_after(2, &request("good morning", &context));
        assert_eq!(translator.model.runs, [PIECE, PIECE]);
        // Before it has seen all lines.
        let first = translator.opening.len() + "a>A".len();
        translator.stop_after(first.div_ceil(PIECE) - 2, &request("good morning", &context));
        assert_eq!(translator.chat(), "a>A");
        assert_eq!(translator.model.runs.iter().sum::<usize>(), first);
        translator.stop_after(5, &request("good morning", &context));
        assert_eq!(translator.chat(), "a>A|<b>B|<good morning>GOO");
        assert_eq!(translator.finish(&request("good morning", &context)), "GOOD MORNING");
        assert_eq!(translator.model.runs, [1; 9]);
    }

    #[test]
    fn another_language_starts_another_chat() {
        let mut translator = translator(loud);
        translator.finish(&request("hi", &[]));
        let mut line = request("ok", &[("hi", "HI")]);
        line.target_language = "fr".into();
        translator.finish(&line);
        assert_eq!(translator.chat(), "hi>HI|<ok>OK");
        assert!(translator.model.runs.iter().sum::<usize>() > "Translate the following text into French.".len());
    }

    #[test]
    fn a_line_with_a_term_brings_its_own_instruction() {
        let mut translator = translator(loud);
        translator.finish(&request("hi", &[]));
        let mut line = request("ok", &[("hi", "HI")]);
        translator.finish(&line);
        // The user adds a term while the line is on the screen.
        line.glossary.push(entry("ok", "gut", GlossaryKind::Term));
        translator.finish(&line);
        let chat = translator.chat();
        assert!(
            chat.starts_with("hi>HI|<Reference the following translations:\nok translates to gut\n\nTrans"),
            "{chat}"
        );
        assert!(chat.ends_with(":\n\nok>OK"), "{chat}");
        translator.finish(&request("so", &[("hi", "HI"), ("ok", "OK")]));
        assert_eq!(translator.chat(), chat + "|<so>SO");
    }

    #[test]
    fn the_chat_is_right_after_every_mix_of_requests() {
        let mut translator = translator(loud);
        let mut seed = 1u64;
        let mut dice = |sides: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % sides
        };
        let mut finished: Vec<(String, String)> = vec![];
        for _ in 0..300 {
            let words: Vec<_> =
                (0..=dice(5)).map(|_| ["yes", "no", "so", "good", "morning"][dice(5) as usize]).collect();
            let has_term = dice(6) == 0;
            let target = if dice(20) == 0 { "fr" } else { "vi" };
            // The line grows, and most of the work on it is stopped.
            for end in 1..=words.len() {
                let context: Vec<_> = finished.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                let mut line = request(&words[..end].join(" "), &context);
                line.target_language = target.into();
                if has_term {
                    line.glossary.push(entry("so", "also", GlossaryKind::Term));
                }
                let (asked, runs) = (Cell::new(0), dice(12));
                let stop = || end < words.len() && asked.replace(asked.get() + 1) == runs;
                let answer = translator.translate(&line, &stop, &|_| ()).unwrap();
                assert!(answer.is_none_or(|answer| answer == line.text.to_uppercase()), "{}", line.text);
            }
            let text = words.join(" ");
            finished.push((text.clone(), text.to_uppercase()));
            let chat = translator.chat();
            let known = chat.split("|<").filter(|message| !message.is_empty()).map(|message| {
                let (line, answer) = message.split_once('>').unwrap();
                (line.rsplit('\n').next().unwrap().to_owned(), answer.to_owned())
            });
            let known: Vec<_> = known.collect();
            assert!(known.len() <= MAX_LINES + 1 && finished.ends_with(&known), "{known:?}");
            // The line before this one is always there.
            assert!(known.len() > 1.min(finished.len() - 1), "{known:?}");
            // The user corrects or deletes a line.
            let last = finished.len() - 1;
            match dice(10) {
                0 => finished[last].1 = "Gut".into(),
                1 => drop(finished.pop()),
                2 if last > 0 => drop(finished.remove(last - 1)),
                _ => {}
            }
        }
    }

    #[test]
    fn an_answer_that_belongs_to_the_line_before_is_not_taken() {
        fn parrot(chat: &[i64]) -> i64 {
            let answers: Vec<_> = chat.split(|token| *token == ASSISTANT_ID).skip(1).collect();
            match answers[..] {
                [first, .., last] => first.get(last.len()).copied().filter(|c| *c < 127).unwrap_or(STOPS[0]),
                _ => loud(chat),
            }
        }
        let mut translator = translator(parrot);
        translator.finish(&request("see you tomorrow", &[]));
        let line = request("the game starts", &[("see you tomorrow", "SEE YOU TOMORROW")]);
        assert_eq!(translator.finish(&line), "THE GAME STARTS");
        assert_eq!(translator.chat(), "the game starts>THE GAME STARTS");
    }

    #[test]
    fn a_silent_model_is_asked_again_without_the_other_lines() {
        fn shy(chat: &[i64]) -> i64 {
            let lines = chat.iter().filter(|token| **token == ASSISTANT_ID).count();
            if lines > 1 { STOPS[0] } else { loud(chat) }
        }
        let mut translator = translator(shy);
        let line = request("the game starts", &[("see you tomorrow", "SEE YOU TOMORROW")]);
        assert_eq!(translator.finish(&line), "THE GAME STARTS");
        // There are lines without words, for example "...".
        let mut translator = super::tests::translator(|_| STOPS[0]);
        assert_eq!(translator.finish(&line), "");
    }

    #[test]
    fn a_growing_line_gets_the_lines_before_it_back() {
        // Repeats the first answer when the last message is short.
        fn hasty(chat: &[i64]) -> i64 {
            let parts: Vec<_> = chat.split(|token| [USER_ID, ASSISTANT_ID].contains(token)).collect();
            match parts[..] {
                [_, _, first, .., line, answer] if line.len() < 17 => {
                    first.get(answer.len()).copied().filter(|c| *c < 127).unwrap_or(STOPS[0])
                }
                _ => loud(chat),
            }
        }
        let mut translator = translator(hasty);
        translator.finish(&request("see you tomorrow", &[]));
        let context = [("see you tomorrow", "SEE YOU TOMORROW")];
        assert_eq!(translator.finish(&request("the game starts", &context)), "THE GAME STARTS");
        // Nothing is read when the line is finished with the same words.
        assert_eq!(translator.finish(&request("the game starts", &context)), "THE GAME STARTS");
        assert!(translator.model.runs.is_empty());
        // The work can be stopped before the lines are back.
        translator.stop_after(0, &request("the game starts now", &context));
        assert_eq!(translator.finish(&request("the game starts now", &context)), "THE GAME STARTS NOW");
        assert_eq!(translator.chat(), "see you tomorrow>SEE YOU TOMORROW|<the game starts now>THE GAME STARTS NOW");
    }

    #[test]
    fn an_answer_without_an_end_is_cut_and_forgotten() {
        let mut translator = translator(|_| b'x'.into());
        let answer = translator.finish(&request("hello", &[]));
        assert_eq!(answer, "x".repeat(5 * 3 + 24));
        assert!(translator.model.memory.is_empty());
    }

    #[test]
    fn the_cache_follows_the_dialogue() {
        let line = |n: usize| [("a", "A"), ("b", "B"), ("c", "C"), ("d", "D"), ("e", "E")][n];
        let lines = |r: std::ops::Range<usize>| r.map(line).collect::<Vec<_>>();
        // The normal case: everything is known already.
        assert_eq!(overlap(&lines(0..3), &lines(0..3)), (3, 0));
        // The window moved on, so the oldest line can go.
        assert_eq!(overlap(&lines(0..3), &lines(1..3)), (2, 0));
        // One line was added elsewhere, for example by a second translator.
        assert_eq!(overlap(&lines(0..3), &lines(1..4)), (2, 1));
        // Too much is missing: only the last lines are read.
        assert_eq!(overlap(&lines(0..1), &lines(0..5)), (0, 2));
        assert_eq!(overlap(&[], &lines(0..1)), (0, 1));
        assert_eq!(overlap(&lines(0..2), &[]), (0, 0));
        // The user corrected the last translation.
        assert_eq!(overlap(&[line(0), ("b", "wrong")], &lines(0..2)), (0, 2));
    }

    #[test]
    fn terms_come_before_the_instruction() {
        let terms = [
            entry("Winterfell", "Lâu đài Mùa Đông", GlossaryKind::Term),
            entry("Python", "Python", GlossaryKind::KeepOriginal),
        ];
        let message = with_terms(&terms, &instruction("vi"), "Go to Winterfell.").unwrap();
        assert!(message.starts_with(
            "Reference the following translations:\nWinterfell translates to Lâu đài Mùa Đông\nPython translates to \
             Python\n\nTranslate the following text into Vietnamese."
        ));
        assert!(message.ends_with(":\n\nGo to Winterfell."));
        assert_eq!(with_terms(&[], "x", "y"), None);
    }

    #[test]
    fn a_repeated_answer_is_noticed() {
        let line = |original: &str, translation: &str| (original.to_owned(), translation.to_owned());
        let last = line("Je ne sais pas.", "I don't know.");
        assert!(repeats(&last, "Das Spiel beginnt gleich.", "I don't know."));
        assert!(!repeats(&last, "Das Spiel beginnt gleich.", "The game starts soon."));
        assert!(repeats(&last, "Das Spiel beginnt gleich.", "Well, I don't know."));
        // Somebody says the same again, or something short that means the same.
        assert!(!repeats(&last, "Non, je ne sais pas.", "No, I don't know."));
        assert!(!repeats(&last, "Je ne sais pas.", "I don't know."));
        assert!(!repeats(&line("Oui.", "Yes."), "Ouais.", "Yes."));
        // There are no spaces between Chinese words.
        assert!(repeats(&line("I don't know.", "我不知道。"), "The game starts.", "我不知道。"));
        let last = line("Tôi không biết phải làm gì.", "I don't know what to do.");
        assert!(!repeats(&last, "Tôi không biết phải nói gì.", "I don't know what to say."));
        assert!(!repeats(&last, "Mai tôi phải đi làm sớm.", "I have to go to work early tomorrow."));
        let last = line("Nhà mình tối nay ăn gì thế?", "Dad, I'm back! What are we having tonight at home?");
        assert!(repeats(&last, "Mày làm cái gì mà lâu thế?", "Dad, I'm back! What are we having tonight?"));
    }

    #[test]
    fn both_chinese_scripts_have_their_own_name() {
        assert_eq!(language_name("zh-Hant"), "Traditional Chinese");
        assert_eq!(language_name("vi"), "Vietnamese");
    }
}
