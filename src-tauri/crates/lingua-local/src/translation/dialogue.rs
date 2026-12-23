//! Hy-MT3 as a translator of dialogue.
//!
//! The whole dialogue is one chat with the model. The instruction stands in the
//! first message, every line is a message and every translation an answer. The
//! model therefore sees the last lines as context at no extra cost, and a line
//! takes one to two seconds on a laptop processor.

use super::text_model::{Shape, TextModel};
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
/// Every token that ends an answer.
const STOPS: [i64; 3] = [120_020, 120_001, 120_008];

/// More lines cost memory and time but did not improve the translations.
const MAX_LINES: usize = 6;
/// Lines that are read again when the dialogue did not continue from the cache.
const CATCH_UP_LINES: usize = 2;
/// The positions of the model end at 8192. Starting over earlier is cheap.
const MAX_POSITION: usize = 6_000;

/// The model sometimes answers with the last translation again. Shorter lines
/// such as "Yes." repeat in real dialogue.
const MIN_REPEATED: usize = 12;

struct Turn {
    original: String,
    translation: String,
    tokens: usize,
}

pub struct DialogueTranslator {
    model: TextModel,
    tokenizer: Tokenizer,
    /// Language of the translations in the chat. A change starts a new chat.
    target: Option<String>,
    /// Tokens of the instruction at the start of the cache.
    head: usize,
    turns: VecDeque<Turn>,
}

impl DialogueTranslator {
    pub fn load(folder: &Path, graph: &Graph) -> Result<Self> {
        Ok(Self {
            tokenizer: tokenizers::from_file(folder.join("tokenizer.json"))?,
            model: TextModel::load(&folder.join("model.onnx"), graph, SHAPE)?,
            target: None,
            head: 0,
            turns: VecDeque::new(),
        })
    }

    /// Returns `None` when `stop` asked to give up. It is asked before every token.
    /// `show` gets the unfinished translation after every token.
    pub fn translate(
        &mut self,
        request: &TranslationRequest,
        stop: &dyn Fn() -> bool,
        show: &dyn Fn(&str),
    ) -> Result<Option<String>> {
        let context: Vec<(&str, &str)> = known_lines(&request.context).collect();
        let mut result = self.answer(request, &context, stop, show);
        if let (Ok(Some(answer)), Some(last)) = (&result, context.last())
            && repeats(last, &one_line(&request.text), answer)
        {
            self.start_over()?;
            result = self.answer(request, &[], stop, show);
        }
        if result.is_err() {
            self.start_over()?;
        }
        result
    }

    fn answer(
        &mut self,
        request: &TranslationRequest,
        context: &[(&str, &str)],
        stop: &dyn Fn() -> bool,
        show: &dyn Fn(&str),
    ) -> Result<Option<String>> {
        let instruction = instruction(&request.target_language);
        if self.target.as_ref() != Some(&request.target_language) || self.model.position() > MAX_POSITION {
            self.start_over()?;
        }
        self.follow(context, &instruction)?;
        if stop() {
            return Ok(None);
        }

        let before = self.model.length();
        let line = one_line(&request.text);
        let message = with_terms(&request.glossary, &instruction, &line);
        let opening = before == 0;
        let mut tokens = match (opening, &message) {
            (true, None) => self.opening(&instruction)?,
            // The terms come before the instruction, so this message brings its own.
            (true, Some(_)) => self.special(&format!("{BEGIN}{USER}"))?,
            (false, _) => self.special(&format!("{END_OF_ANSWER}{USER}"))?,
        };
        if opening && message.is_none() {
            self.head = tokens.len();
        }
        let text = self.plain(message.as_deref().unwrap_or(&line))?;
        // A translation is rarely more than twice as long as its original.
        let limit = text.len() * 3 + 24;
        tokens.extend(text);
        tokens.extend(self.special(ASSISTANT)?);

        let mut next = self.model.read(&tokens)?;
        let mut answer = vec![];
        while !STOPS.contains(&next) && answer.len() < limit {
            if stop() {
                self.model.forget(before..self.model.length())?;
                return Ok(None);
            }
            answer.push(next as u32);
            let text = one_line(&self.tokenizer.decode(&answer, &DecodeOptions::default())?);
            // A letter can consist of several tokens. Until the last one it is a replacement sign.
            if !text.is_empty() && !text.ends_with('\u{fffd}') {
                show(&text);
            }
            next = self.model.read(&[next])?;
        }
        let translation = one_line(&self.tokenizer.decode(&answer, &DecodeOptions::default())?);
        self.target = Some(request.target_language.clone());
        if answer.len() >= limit || message.is_some() && opening {
            // A runaway answer would spoil the lines after it.
            self.start_over()?;
        } else {
            let tokens = self.model.length() - before.max(self.head);
            self.turns.push_back(Turn { original: line, translation: translation.clone(), tokens });
        }
        Ok(Some(translation))
    }

    /// Makes the cache end with the lines that came before the current one.
    fn follow(&mut self, context: &[(&str, &str)], instruction: &str) -> Result<()> {
        let context = &context[context.len().saturating_sub(MAX_LINES)..];
        let cached: Vec<(&str, &str)> =
            self.turns.iter().map(|t| (t.original.as_str(), t.translation.as_str())).collect();
        let (keep, missing) = overlap(&cached, context);
        if keep == 0 && !self.turns.is_empty() {
            self.model.forget(self.head..self.model.length())?;
            self.turns.clear();
        }
        while self.turns.len() > keep {
            let Some(oldest) = self.turns.pop_front() else { break };
            self.model.forget(self.head..self.head + oldest.tokens)?;
        }
        for (original, translation) in &context[context.len() - missing..] {
            let before = self.model.length();
            let mut tokens = if before == 0 {
                let opening = self.opening(instruction)?;
                self.head = opening.len();
                opening
            } else {
                self.special(&format!("{END_OF_ANSWER}{USER}"))?
            };
            tokens.extend(self.plain(original)?);
            tokens.extend(self.special(ASSISTANT)?);
            tokens.extend(self.plain(translation)?);
            self.model.read(&tokens)?;
            let tokens = self.model.length() - before.max(self.head);
            self.turns.push_back(Turn { original: (*original).into(), translation: (*translation).into(), tokens });
        }
        Ok(())
    }

    fn start_over(&mut self) -> Result<()> {
        self.turns.clear();
        (self.target, self.head) = (None, 0);
        self.model.clear()
    }

    fn opening(&self, instruction: &str) -> Result<Vec<i64>> {
        self.special(&format!("{BEGIN}{USER}{instruction}"))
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

fn known_lines(context: &[ContextLine]) -> impl Iterator<Item = (&str, &str)> {
    context.iter().filter_map(|l| Some((l.original.as_str(), l.translation.as_deref()?)))
}

/// Compares the cached lines with the wanted ones. Returns how many cached lines
/// can stay (the newest ones) and how many wanted lines have to be read.
fn overlap(cached: &[(&str, &str)], wanted: &[(&str, &str)]) -> (usize, usize) {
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

/// True when the answer belongs to the line before.
fn repeats((original, translation): &(&str, &str), line: &str, answer: &str) -> bool {
    *translation == answer && *original != line && line.chars().count() >= MIN_REPEATED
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
    use lingua_types::GlossaryKind;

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
        let entry = |source: &str, target: &str, kind| GlossaryEntry {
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
        };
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
        let last = ("Je ne sais pas.", "I don't know.");
        assert!(repeats(&last, "Das Spiel beginnt gleich.", "I don't know."));
        assert!(!repeats(&last, "Das Spiel beginnt gleich.", "The game starts soon."));
        // Somebody says the same again, or something short that means the same.
        assert!(!repeats(&last, "Je ne sais pas.", "I don't know."));
        assert!(!repeats(&("Oui.", "Yes."), "Ouais.", "Yes."));
    }

    #[test]
    fn both_chinese_scripts_have_their_own_name() {
        assert_eq!(language_name("zh-Hant"), "Traditional Chinese");
        assert_eq!(language_name("vi"), "Vietnamese");
    }
}
