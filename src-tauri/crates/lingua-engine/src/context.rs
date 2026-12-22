//! Rolling memory of the conversation for the translator.

use lingua_providers::ContextLine;
use lingua_types::GlossaryEntry;
use std::collections::BTreeMap;

/// Lines older than this belong to another scene.
const MAX_AGE_MS: i64 = 180_000;
const MAX_LINES: usize = 40;
/// Keeps requests to small local models short.
const MAX_CHARS: usize = 1_200;

#[derive(Debug, Clone)]
struct Line {
    end_ms: i64,
    line: ContextLine,
}

#[derive(Debug, Default)]
pub struct Conversation {
    lines: BTreeMap<i64, Line>,
}

impl Conversation {
    pub fn add(&mut self, sequence: i64, end_ms: i64, speaker: Option<String>, original: &str) {
        let line = ContextLine { speaker, original: original.to_owned(), translation: None };
        self.lines.insert(sequence, Line { end_ms, line });
        while self.lines.len() > MAX_LINES {
            self.lines.pop_first();
        }
    }

    pub fn set_translation(&mut self, sequence: i64, translation: &str) {
        if let Some(l) = self.lines.get_mut(&sequence) {
            l.line.translation = Some(translation.to_owned());
        }
    }

    /// The user corrected a line, so later translations should follow the correction.
    pub fn correct(&mut self, sequence: i64, original: &str, translation: Option<&str>) {
        if let Some(l) = self.lines.get_mut(&sequence) {
            l.line.original = original.to_owned();
            l.line.translation = translation.map(str::to_owned);
        }
    }

    /// The target language changed, so the old translations would mislead the translator.
    pub fn forget_translations(&mut self) {
        self.lines.values_mut().for_each(|l| l.line.translation = None);
    }

    /// Up to `count` lines before `sequence`, oldest first.
    pub fn before(&self, sequence: i64, start_ms: i64, count: usize) -> Vec<ContextLine> {
        let mut chars = 0;
        let mut lines: Vec<_> = self
            .lines
            .range(..sequence)
            .rev()
            .take(count)
            .take_while(|(_, l)| start_ms - l.end_ms <= MAX_AGE_MS)
            .take_while(|(_, l)| {
                chars += l.line.original.chars().count() + l.line.translation.as_ref().map_or(0, |t| t.chars().count());
                chars <= MAX_CHARS
            })
            .map(|(_, l)| l.line.clone())
            .collect();
        lines.reverse();
        lines
    }

    /// Text of the last lines, as a hint for the recogniser.
    pub fn recent_text(&self, max_chars: usize) -> Option<String> {
        let mut text = String::new();
        for l in self.lines.values().rev().take(4) {
            if text.chars().count() + l.line.original.chars().count() > max_chars {
                break;
            }
            text = format!("{} {text}", l.line.original);
        }
        let text = text.trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
}

/// Glossary entries that apply to this text and language pair, longest term first,
/// so that "New York Times" wins over "New York".
pub fn matching_glossary(
    entries: &[GlossaryEntry],
    text: &str,
    source: Option<&str>,
    target: &str,
) -> Vec<GlossaryEntry> {
    let lower = text.to_lowercase();
    let language_fits = |wanted: &Option<String>, actual: Option<&str>| match (wanted, actual) {
        (None, _) | (_, None) => true,
        (Some(w), Some(a)) => w.eq_ignore_ascii_case(a),
    };
    let mut found: Vec<GlossaryEntry> = entries
        .iter()
        .filter(|e| e.enabled)
        .filter(|e| language_fits(&e.source_language, source) && language_fits(&e.target_language, Some(target)))
        .filter(|e| {
            if e.case_sensitive {
                contains_term(text, &e.source_term)
            } else {
                contains_term(&lower, &e.source_term.to_lowercase())
            }
        })
        .cloned()
        .collect();
    found.sort_by_key(|e| std::cmp::Reverse(e.source_term.chars().count()));
    found
}

/// Whole words only, except in scripts that do not separate words.
fn contains_term(text: &str, term: &str) -> bool {
    let term = term.trim();
    if term.is_empty() {
        return false;
    }
    let open = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() || crate::text::is_dense_script(c));
    let dense_start = term.chars().next().is_some_and(crate::text::is_dense_script);
    let dense_end = term.chars().next_back().is_some_and(crate::text::is_dense_script);
    text.match_indices(term).any(|(at, _)| {
        (dense_start || open(text[..at].chars().next_back()))
            && (dense_end || open(text[at + term.len()..].chars().next()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::GlossaryKind;

    fn entry(source: &str, from: Option<&str>, to: Option<&str>) -> GlossaryEntry {
        GlossaryEntry {
            id: source.into(),
            source_term: source.into(),
            target_term: "x".into(),
            source_language: from.map(Into::into),
            target_language: to.map(Into::into),
            kind: GlossaryKind::Term,
            case_sensitive: false,
            note: None,
            enabled: true,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn context_is_ordered_recent_and_never_contains_the_line_itself() {
        let mut c = Conversation::default();
        for i in 0..5 {
            c.add(i, i * 1000, None, &format!("line {i}"));
        }
        c.set_translation(3, "dòng 3");
        let before = c.before(4, 4000, 2);
        assert_eq!(before.iter().map(|l| l.original.as_str()).collect::<Vec<_>>(), ["line 2", "line 3"]);
        assert_eq!(before[1].translation.as_deref(), Some("dòng 3"));
        assert!(c.before(4, 4000 + MAX_AGE_MS * 2, 5).is_empty(), "an old scene is no context");
    }

    #[test]
    fn memory_and_request_size_are_limited() {
        let mut c = Conversation::default();
        (0..500).for_each(|i| c.add(i, i, None, &"word ".repeat(50)));
        assert_eq!(c.lines.len(), MAX_LINES);
        assert!(c.before(499, 499, 40).len() <= MAX_CHARS / 250);
        assert!(c.recent_text(200).is_none_or(|t| t.chars().count() <= 200));
    }

    #[test]
    fn corrections_reach_later_lines() {
        let mut c = Conversation::default();
        c.add(1, 0, None, "Hello Jon");
        c.correct(1, "Hello John", Some("Chào John"));
        assert_eq!(c.before(2, 0, 5)[0].original, "Hello John");
    }

    #[test]
    fn glossary_matches_whole_words_in_the_right_languages() {
        let entries = [
            entry("York", None, None),
            entry("New York", Some("en"), Some("vi")),
            entry("art", None, None),
            entry("李雷", None, None),
            entry("Seoul", Some("ko"), None),
        ];
        let terms = |text: &str, from| {
            matching_glossary(&entries, text, from, "vi").into_iter().map(|e| e.source_term).collect::<Vec<_>>()
        };
        assert_eq!(terms("We start in NEW YORK.", Some("en")), ["New York", "York"]);
        assert_eq!(terms("A party", Some("en")), Vec::<String>::new());
        assert_eq!(terms("你好李雷先生", Some("zh-Hans")), ["李雷"]);
        assert_eq!(terms("Seoul", Some("en")), Vec::<String>::new());
        assert_eq!(terms("Seoul", None), ["Seoul"], "unknown source language keeps the entry");
        assert_eq!(matching_glossary(&entries, "New York", Some("en"), "ja").len(), 1);
    }
}
