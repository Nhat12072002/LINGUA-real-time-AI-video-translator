//! Finds glossary terms in a text, and applies the glossary to services that do not know it. There
//! every term travels inside a tag that the service must not translate, and the wanted translation
//! replaces the tag in the answer.

use lingua_types::{GlossaryEntry, GlossaryKind, is_dense_script};
use std::ops::Range;

/// True when the term of the entry stands somewhere in the text as a word of its own.
pub fn occurs(text: &str, entry: &GlossaryEntry) -> bool {
    !occurrences(text, entry).is_empty()
}

/// The element whose content a service leaves alone.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tag {
    pub name: &'static str,
    /// Extra attributes with a space in front, or nothing.
    pub attributes: &'static str,
}

/// A line with its glossary terms wrapped in tags.
#[derive(Debug)]
pub(crate) struct Marked {
    /// Well-formed markup. Everything outside the tags is escaped.
    pub text: String,
    tag: Tag,
    /// In the order of the tag numbers.
    terms: Vec<Term>,
}

#[derive(Debug)]
struct Term {
    /// As it stands in the line.
    source: String,
    target: String,
    kind: GlossaryKind,
}

/// Wraps every term that occurs in `text`. Earlier entries win where terms overlap, and the
/// engine sorts the longest term first. `None` when there is nothing to wrap.
pub(crate) fn mark(text: &str, glossary: &[GlossaryEntry], tag: Tag) -> Option<Marked> {
    let mut found: Vec<(Range<usize>, &GlossaryEntry)> = vec![];
    for entry in glossary {
        for range in occurrences(text, entry) {
            if found.iter().all(|(taken, _)| range.end <= taken.start || taken.end <= range.start) {
                found.push((range, entry));
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort_by_key(|(range, _)| range.start);

    let mut marked = Marked { text: String::new(), tag, terms: vec![] };
    let mut end = 0;
    for (index, (range, entry)) in found.into_iter().enumerate() {
        let source = &text[range.clone()];
        marked.text += &escape(&text[end..range.start]);
        marked.text += &format!("<{}{} id=\"{index}\">{}</{}>", tag.name, tag.attributes, escape(source), tag.name);
        marked.terms.push(Term {
            source: source.to_owned(),
            target: entry.target_term.trim().to_owned(),
            kind: entry.kind,
        });
        end = range.end;
    }
    marked.text += &escape(&text[end..]);
    Some(marked)
}

impl Marked {
    /// Puts the wanted terms into the answer of the service and removes all markup. A term whose
    /// tag did not survive stays the way the service wrote it.
    pub fn restore(&self, answer: &str) -> String {
        let mut out = String::with_capacity(answer.len());
        let mut used = vec![false; self.terms.len()];
        let mut rest = answer;
        while let Some(at) = self.find_tag(rest) {
            append(&mut out, &unescape(&rest[..at]));
            let end = rest[at..].find('>').map_or(rest.len(), |e| at + e + 1);
            let tag = &rest[at..end];
            rest = &rest[end..];
            let Some(index) = self.term_number(tag) else { continue };
            let content = if tag.ends_with("/>") {
                ""
            } else {
                match self.find_tag(rest) {
                    Some(close) if rest[close..].starts_with("</") => {
                        let content = &rest[..close];
                        rest = &rest[close..];
                        content
                    }
                    // Nobody knows where the term ends, so the text stays as it is.
                    _ => continue,
                }
            };
            self.place(&mut out, index, &unescape(content), &mut used[index]);
        }
        append(&mut out, &unescape(rest));
        let lost = used.iter().filter(|u| !**u).count();
        if lost > 0 {
            tracing::debug!(lost, "the service dropped glossary tags");
        }
        out.trim().to_owned()
    }

    /// Offset of the next opening or closing tag. Any other `<` is text.
    fn find_tag(&self, text: &str) -> Option<usize> {
        text.match_indices('<').map(|(at, _)| at).find(|at| {
            let name = text[at + 1..].trim_start_matches('/').strip_prefix(self.tag.name);
            name.is_some_and(|after| after.starts_with(['>', '/', ' ']) && after.contains('>'))
        })
    }

    fn term_number(&self, tag: &str) -> Option<usize> {
        let (_, id) = tag.split_once(" id=")?;
        let digits = id.trim_start_matches(['"', '\'']);
        let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
        digits[..end].parse().ok().filter(|index| *index < self.terms.len())
    }

    fn place(&self, out: &mut String, index: usize, content: &str, used: &mut bool) {
        let term = &self.terms[index];
        if content == term.source {
            append(out, &term.in_sentence(out));
        } else {
            // Services move punctuation and spaces into a tag, and split one tag into several.
            let start = content.find(char::is_alphanumeric).unwrap_or(content.len());
            let end = content
                .rfind(char::is_alphanumeric)
                .map_or(start, |at| at + content[at..].chars().next().map_or(0, char::len_utf8));
            append(out, &content[..start]);
            if !*used {
                append(out, &term.in_sentence(out));
            }
            append(out, &content[end..]);
        }
        *used = true;
    }
}

impl Term {
    /// The wanted translation, with a capital letter where a sentence begins.
    fn in_sentence(&self, before: &str) -> String {
        let ordinary_word = self.kind == GlossaryKind::Term
            && !self.target.chars().any(char::is_uppercase)
            && self.target.to_lowercase() != self.source.to_lowercase();
        let mut chars = self.target.chars();
        match chars.next() {
            Some(first) if ordinary_word && begins_sentence(before) => first.to_uppercase().chain(chars).collect(),
            _ => self.target.clone(),
        }
    }
}

fn begins_sentence(before: &str) -> bool {
    let text = before.trim_end_matches(['"', '\'', '“', '‘', '«', '(', '¿', '¡']);
    let words = text.trim_end();
    words.is_empty() || (words.len() < text.len() && words.ends_with(['.', '!', '?']) && !words.ends_with(".."))
}

/// Appends text without doubling a space. Services put a space around tags even in Chinese and
/// Japanese, where no space belongs between two characters.
fn append(out: &mut String, text: &str) {
    let gap_before = out.len() - out.trim_end_matches(' ').len();
    let gap_after = text.len() - text.trim_start_matches(' ').len();
    let left = out[..out.len() - gap_before].chars().next_back();
    let right = text[gap_after..].chars().next();
    if left.is_some_and(is_ideographic) && right.is_some_and(is_ideographic) {
        out.truncate(out.len() - gap_before);
        out.push_str(&text[gap_after..]);
    } else if gap_before > 0 {
        out.push_str(&text[gap_after..]);
    } else {
        out.push_str(text);
    }
}

/// Every place where the term stands on its own.
fn occurrences(text: &str, entry: &GlossaryEntry) -> Vec<Range<usize>> {
    let term = entry.source_term.trim();
    let mut found = vec![];
    let mut free_from = 0;
    if term.is_empty() || entry.target_term.trim().is_empty() {
        return found;
    }
    for (at, _) in text.char_indices() {
        if at < free_from {
            continue;
        }
        if let Some(len) = match_length(&text[at..], term, entry.case_sensitive)
            && stands_alone(text, at..at + len)
        {
            free_from = at + len;
            found.push(at..free_from);
        }
    }
    found
}

/// Bytes of `text` that spell `term`. The lengths can differ when the case is ignored.
fn match_length(text: &str, term: &str, case_sensitive: bool) -> Option<usize> {
    if case_sensitive {
        return text.starts_with(term).then_some(term.len());
    }
    let mut wanted = term.chars().flat_map(char::to_lowercase).peekable();
    let mut len = 0;
    for c in text.chars() {
        if wanted.peek().is_none() {
            break;
        }
        for lower in c.to_lowercase() {
            wanted.next_if_eq(&lower)?;
        }
        len += c.len_utf8();
    }
    wanted.peek().is_none().then_some(len)
}

/// Whole words only, except in scripts that do not separate words. Korean separates them, but
/// attaches particles to the end of a word.
fn stands_alone(text: &str, range: Range<usize>) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| is_word_part(c) && !is_dense_script(c));
    let hangul = |c: Option<char>| c.is_some_and(|c| matches!(c, '가'..='힣'));
    let inside = &text[range.clone()];
    let next = text[range.end..].chars().next();
    let glued_before = word(text[..range.start].chars().next_back()) && word(inside.chars().next());
    let glued_after = word(inside.chars().next_back()) && word(next) && !hangul(next);
    !glued_before && !glued_after
}

/// Letters, digits, and the marks that change a letter.
fn is_word_part(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '\u{0300}'..='\u{036F}')
        || (matches!(c, '\u{0900}'..='\u{0DFF}') && !matches!(c, '।' | '॥'))
}

/// Han, Kana and their punctuation.
fn is_ideographic(c: char) -> bool {
    matches!(c, '\u{3001}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
        | '\u{FF01}'..='\u{FF9D}' | '\u{20000}'..='\u{3FFFF}')
}

/// Makes text safe inside XML, HTML and SSML.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' | '\t' => out.push(c),
            // XML has no way to write these.
            '\u{FFFE}' | '\u{FFFF}' => {}
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Turns entities back into characters, once. Unknown ones stay as they are.
fn unescape(text: &str) -> String {
    /// Longer than every entity that [`decode_entity`] knows.
    const LONGEST: usize = 10;
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = rest.find(';').filter(|end| *end <= LONGEST);
        match entity.and_then(|end| Some((decode_entity(&rest[1..end])?, end))) {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn decode_entity(name: &str) -> Option<char> {
    let code = match name {
        "amp" => return Some('&'),
        "lt" => return Some('<'),
        "gt" => return Some('>'),
        "quot" => return Some('"'),
        "apos" => return Some('\''),
        "nbsp" => return Some(' '),
        _ => name.strip_prefix('#')?,
    };
    let number = match code.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => code.parse(),
    };
    char::from_u32(number.ok()?).filter(|c| !c.is_control())
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub fn entry(source: &str, target: &str, kind: GlossaryKind) -> GlossaryEntry {
        GlossaryEntry {
            id: source.into(),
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

    pub fn term(source: &str, target: &str) -> GlossaryEntry {
        entry(source, target, GlossaryKind::Term)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{entry, term};
    use super::*;

    const TAG: Tag = Tag { name: "x", attributes: "" };

    fn marked(text: &str, glossary: &[GlossaryEntry]) -> String {
        mark(text, glossary, TAG).map_or_else(|| "nothing".into(), |m| m.text)
    }

    fn restored(text: &str, glossary: &[GlossaryEntry], answer: &str) -> String {
        mark(text, glossary, TAG).unwrap().restore(answer)
    }

    #[test]
    fn every_occurrence_is_wrapped_in_any_case() {
        let glossary = [term("dragon", "rồng")];
        assert_eq!(
            marked("A dragon, two DRAGONS and the Dragon.", &glossary),
            r#"A <x id="0">dragon</x>, two DRAGONS and the <x id="1">Dragon</x>."#
        );
        assert_eq!(marked("Dragonfly", &glossary), "nothing");

        let mut exact = term("May", "Mây");
        exact.case_sensitive = true;
        assert_eq!(marked("May, you may go", &[exact]), r#"<x id="0">May</x>, you may go"#);
    }

    #[test]
    fn the_longest_of_overlapping_terms_wins() {
        let glossary = [term("New York Times", "Thời báo New York"), term("New York", "Nữu Ước"), term("York", "Y")];
        assert_eq!(
            marked("The New York Times is in New York.", &glossary),
            r#"The <x id="0">New York Times</x> is in <x id="1">New York</x>."#
        );
    }

    #[test]
    fn special_characters_survive_the_round_trip() {
        let glossary = [term("R&D", "nghiên cứu & phát triển")];
        assert_eq!(
            marked("If a < b && c > d, ask R&D", &glossary),
            r#"If a &lt; b &amp;&amp; c &gt; d, ask <x id="0">R&amp;D</x>"#
        );
        let answer = r#"Nếu a &lt; b &amp;&amp; c &gt; d, hỏi <x id="0">R&amp;D</x>"#;
        assert_eq!(
            restored("If a < b && c > d, ask R&D", &glossary, answer),
            "Nếu a < b && c > d, hỏi nghiên cứu & phát triển"
        );
        assert_eq!(escape("bell\u{7} line\n"), "bell  line\n");
    }

    #[test]
    fn terms_are_found_in_scripts_without_spaces() {
        assert_eq!(marked("你好李雷先生", &[term("李雷", "Lý Lôi")]), r#"你好<x id="0">李雷</x>先生"#);
        assert_eq!(marked("ผมรักกรุงเทพมาก", &[term("กรุงเทพ", "Bangkok")]), r#"ผมรัก<x id="0">กรุงเทพ</x>มาก"#);
        assert_eq!(marked("我们用AI技术", &[term("AI", "trí tuệ nhân tạo")]), r#"我们用<x id="0">AI</x>技术"#);
    }

    #[test]
    fn korean_particles_do_not_hide_a_name() {
        let glossary = [term("철수", "Chul-soo")];
        assert_eq!(marked("철수는 어디 있어?", &glossary), r#"<x id="0">철수</x>는 어디 있어?"#);
        assert_eq!(marked("김철수", &glossary), "nothing");
    }

    #[test]
    fn letters_that_change_length_with_their_case_do_not_break_the_line() {
        assert_eq!(marked("İstanbul güzel", &[term("güzel", "đẹp")]), r#"İstanbul <x id="0">güzel</x>"#);
        assert_eq!(marked("İ", &[term("i", "x")]), "nothing");
        assert_eq!(marked("la\u{300} ai", &[term("la", "x")]), "nothing", "a tone mark belongs to the letter");
    }

    #[test]
    fn terms_can_move_and_repeat_in_the_answer() {
        let glossary =
            [entry("Winterfell", "Lâm Đông Thành", GlossaryKind::CharacterName), term("raven", "quạ đưa thư")];
        assert_eq!(
            restored(
                "Winterfell sent a raven",
                &glossary,
                r#"Một con <x id="1">raven</x> từ <x id="0">Winterfell</x>. <x id="1">raven</x>!"#
            ),
            "Một con quạ đưa thư từ Lâm Đông Thành. Quạ đưa thư!"
        );
    }

    #[test]
    fn a_term_gets_a_capital_letter_only_at_the_start_of_a_sentence() {
        let start = |entry: GlossaryEntry, answer: &str| {
            let source = entry.source_term.clone();
            restored(&source, &[entry], answer)
        };
        assert_eq!(start(term("dragon", "rồng"), r#"<x id="0">dragon</x> bay"#), "Rồng bay");
        assert_eq!(start(term("dragon", "rồng"), r#"Wait... <x id="0">dragon</x>"#), "Wait... rồng");
        assert_eq!(start(term("phone", "iPhone"), r#"<x id="0">phone</x>"#), "iPhone");
        assert_eq!(start(entry("npm", "npm", GlossaryKind::KeepOriginal), r#"<x id="0">npm</x>"#), "npm");
    }

    #[test]
    fn a_damaged_answer_still_becomes_clean_text() {
        let glossary = [term("Hanoi", "Hà Nội"), term("Hue", "Huế")];
        let text = "Hanoi and Hue";
        for (answer, want) in [
            ("Hanoi và Hue", "Hanoi và Hue"),
            (r#"<x id="0">Hanoi và Hue"#, "Hanoi và Hue"),
            (r#"Hanoi</x> và <x id="1">Hue</x>"#, "Hanoi và Huế"),
            (r#"<x id="0"/> và <x id="1"></x>"#, "Hà Nội và Huế"),
            (r#"<x id="0">Hanoi</x> và <x id="0"></x><x id='1'>Huế,</x> nhé"#, "Hà Nội và Huế, nhé"),
            (r#"<x id="0">Ha</x><x id="0">noi</x> và <x id="1"> Hue </x>"#, "Hà Nội và Huế"),
            (r#"<x id="7">Hanoi</x> và <x>Hue</x>"#, "Hanoi và Hue"),
            (r#"<x id="0">Hanoi <x id="1">Hue</x>"#, "Hanoi Huế"),
            ("1 < 2 & <xml>", "1 < 2 & <xml>"),
            ("Hanoi <x", "Hanoi <x"),
        ] {
            assert_eq!(restored(text, &glossary, answer), want, "{answer}");
        }
    }

    #[test]
    fn no_space_is_left_between_chinese_characters() {
        let glossary = [term("Shanghai", "上海")];
        assert_eq!(restored("I love Shanghai.", &glossary, r#"我喜欢 <x id="0">Shanghai</x> 。"#), "我喜欢上海。");
        assert_eq!(restored("Shanghai", &glossary, r#"Tom 说 <x id="0">Shanghai</x> OK"#), "Tom 说上海 OK");
    }

    #[test]
    fn entities_are_decoded_once() {
        assert_eq!(
            unescape("Tom &amp; Jerry&#39;s &quot;R&amp;amp;D&quot; &#x27;ok&#x27;"),
            "Tom & Jerry's \"R&amp;D\" 'ok'"
        );
        assert_eq!(unescape("AT&T; &unknown; &#0; & end &"), "AT&T; &unknown; &#0; & end &");
        assert_eq!(unescape("&ééééé;"), "&ééééé;");
    }
}
