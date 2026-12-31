//! Cleans up recognised text and cuts it into subtitle lines.

use lingua_types::{Word, is_dense_script};

/// Reading effort: a dense character counts like two Latin letters.
fn weight(text: &str) -> usize {
    text.chars().map(|c| if is_dense_script(c) { 2 } else { 1 }).sum()
}

fn ends_sentence(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？' | '｡' | '।' | '؟' | '۔')
}

/// Signs for the end of a sentence that says something. Translators and recognisers also put them
/// where a text only stops.
const PERIODS: [char; 5] = ['.', '。', '｡', '।', '۔'];

/// True when the last sentence has its sign.
pub fn is_complete(text: &str) -> bool {
    text.trim_end().ends_with(ends_sentence)
}

/// A translator takes the first words of a sentence for a whole one and ends them with a period.
pub fn draft_of<'a>(words: &str, translated: &'a str) -> &'a str {
    let translated = translated.trim();
    if is_complete(words) { translated } else { translated.trim_end_matches(PERIODS).trim_end() }
}

/// Removes everything that was not said: sound descriptions, music notes, and
/// loops that recognisers produce on noise. An empty result means "nobody spoke".
pub fn clean(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for c in raw.chars() {
        match c {
            '[' | '【' | '(' | '（' | '<' => depth += 1,
            ']' | '】' | ')' | '）' | '>' if depth > 0 => depth -= 1,
            '♪' | '♫' | '🎵' | '🎶' => {}
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    // An unclosed bracket is a typing error of the recogniser, not a description.
    if depth > 0 {
        text = raw.chars().filter(|c| !matches!(c, '[' | '(' | '（' | '【' | '<' | '♪' | '♫')).collect();
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = from_first_word(&text);
    if !text.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    collapse_loops(text)
}

/// Drops the signs before the first word. Whoever writes along often puts the period of a sentence only
/// when the next one begins, and by then it is another line. In ".NET" it is a part of the word.
fn from_first_word(text: &str) -> &str {
    let mut text = text;
    loop {
        text = text.trim_start_matches(['-', '–', '—', ' ', ',', '、', '，']);
        let rest = text.trim_start_matches(ends_sentence);
        let is_apart = rest.starts_with(|c: char| c == ' ' || is_dense_script(c));
        if rest.len() == text.len() || !is_apart {
            return text;
        }
        text = rest;
    }
}

/// "no no no no no no no" becomes "no no no". Works on words and on dense scripts.
fn collapse_loops(text: &str) -> String {
    const KEEP: usize = 3;
    const LOOP: usize = 6;
    let dense = text.chars().filter(|c| is_dense_script(*c)).count() * 2 > text.chars().count();
    let units: Vec<String> =
        if dense { text.chars().map(String::from).collect() } else { text.split(' ').map(String::from).collect() };
    let mut out: Vec<&str> = vec![];
    let mut i = 0;
    'outer: while i < units.len() {
        for size in 1..=8.min((units.len() - i) / 2) {
            let pattern = &units[i..i + size];
            let count = units[i..].chunks_exact(size).take_while(|c| *c == pattern).count();
            if count >= LOOP {
                units[i..i + size * KEEP].iter().for_each(|u| out.push(u));
                i += size * count;
                continue 'outer;
            }
        }
        out.push(&units[i]);
        i += 1;
    }
    out.join(if dense { "" } else { " " })
}

/// Lines that recognisers invent over music and silence. They were part of the
/// subtitles the models were trained on.
const PHANTOMS: &[&str] = &[
    "thank you for watching",
    "thanks for watching",
    "thank you so much for watching",
    "please subscribe",
    "please subscribe to my channel",
    "like and subscribe",
    "subtitles by the amara org community",
    "ご視聴ありがとうございました",
    "ご視聴ありがとうございます",
    "チャンネル登録お願いします",
    "시청해주셔서 감사합니다",
    "시청해 주셔서 감사합니다",
    "구독과 좋아요 부탁드립니다",
    "谢谢观看",
    "謝謝觀看",
    "感谢观看",
    "感謝觀看",
    "請不吝點贊 訂閱 轉發 打賞支持明鏡與點點欄目",
    "请不吝点赞 订阅 转发 打赏支持明镜与点点栏目",
    "字幕by索兰娅",
    "字幕by索蘭婭",
    "cảm ơn các bạn đã theo dõi",
    "cảm ơn các bạn đã theo dõi và hẹn gặp lại",
    "hãy subscribe cho kênh ghiền mì gõ để không bỏ lỡ những video hấp dẫn",
    "hãy đăng ký kênh để ủng hộ kênh của mình nhé",
];

/// What recognisers write for a breath or a click. People say these words as well, but louder.
const BREATHS: &[&str] = &["thank you", "thank you very much", "thank you so much", "thanks", "you", "bye"];

fn comparable(text: &str) -> String {
    let kept: String = text.chars().map(|c| if c.is_alphanumeric() || is_dense_script(c) { c } else { ' ' }).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// True for text that cannot be what was said in `duration_ms`.
///
/// `speech_level` is the loudness of the line before any gain, and `usual_level` that of the lines
/// before it. A phantom phrase is accepted when it was clearly spoken, because people do say these
/// words.
pub fn is_implausible(text: &str, duration_ms: i64, speech_level: f32, usual_level: f32) -> bool {
    let plain = comparable(text);
    if PHANTOMS.contains(&plain.as_str()) && (speech_level < 0.004 || duration_ms < 900) {
        return true;
    }
    if BREATHS.contains(&plain.as_str()) && speech_level < usual_level * 0.1 {
        return true;
    }
    // Nobody says 40 letters per second.
    let per_second = weight(text) as f32 * 1000.0 / duration_ms.max(300) as f32;
    weight(text) > 60 && per_second > 45.0
}

/// Most of what recognisers invent is no longer than this, such as "Thank you so much".
const SHORT_TEXT: usize = 20;

/// True for words that a recogniser has heard in music or noise. `evidence` are the log odds that somebody
/// spoke, added up over all who have listened.
///
/// A long text is seldom an invention, and songs have long texts as well. Singing sounds little like speech,
/// so it takes more to doubt them. The limits leave out 79 of 95 lines that were invented in music and noises,
/// and none of 139 that films have a subtitle for (see `ARCHITECTURE.md`).
pub fn is_invented(text: &str, evidence: f32) -> bool {
    evidence < if weight(text) <= SHORT_TEXT { -2.0 } else { -3.5 }
}

/// Evidence from which the words of a line that is still being spoken are shown.
const SPEAKS: f32 = 1.0;

/// True when somebody clearly speaks in a line so far. `evidence` as for [`is_invented`].
///
/// This asks for much more than a finished line has to show, because little is lost here: the words come a
/// moment later, or with the finished line. Music gets a new chance to pass for speech with every look at an
/// open line, and words that appear and vanish again disturb more than words that come late. Judged as whole
/// lines, 92 of the 95 invented lines are below this limit, and 6 of the 139 lines of film dialogue.
/// `ARCHITECTURE.md` has the numbers for lines that are judged while they are spoken.
pub fn is_spoken(evidence: f32) -> bool {
    evidence >= SPEAKS
}

/// True when two lines say the same, apart from case and punctuation.
pub fn same_words(a: &str, b: &str) -> bool {
    comparable(a) == comparable(b)
}

/// The words of a text, without case and punctuation. In a script without spaces, every letter is one.
fn words(text: &str) -> Vec<String> {
    let mut spaced = String::new();
    for c in comparable(text).chars() {
        if is_dense_script(c) { spaced.extend([' ', c, ' ']) } else { spaced.push(c) }
    }
    spaced.split_whitespace().map(Into::into).collect()
}

/// True when somebody has said more since `before` was written. A recogniser that hears a line again also
/// changes what it wrote, and a word that it finds in the middle is not a new one.
pub fn goes_further(before: &str, text: &str) -> bool {
    let (before, words) = (words(before), words(text));
    words.len() > before.len() && words.last() != before.last()
}

/// A piece of a line with its share of the time.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// More than this does not fit two comfortable subtitle rows.
const LONG_LINE: usize = 110;
/// Shorter pieces would only flash up.
const SHORT_PIECE: usize = 18;

/// Byte offsets right after every sentence end inside `text`.
fn sentence_ends(text: &str) -> Vec<usize> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut ends = vec![];
    for (i, (at, c)) in chars.iter().enumerate() {
        if !ends_sentence(*c) {
            continue;
        }
        let next = chars.get(i + 1).map(|n| n.1);
        let after = chars.get(i + 2).map(|n| n.1);
        let full_width = !c.is_ascii() && *c != '…';
        let word_start = text[..*at].rfind(' ').map_or(0, |s| s + 1);
        let goes_on = *c == '.' && is_shortened(&text[word_start..*at]);
        let closed = match next {
            None => true,
            Some(' ') => !goes_on && after.is_none_or(|a| !a.is_lowercase()),
            Some('"' | '”' | '\'' | '’' | '」' | '』') => false,
            Some(n) => full_width && !ends_sentence(n),
        };
        if closed {
            ends.push(at + c.len_utf8());
        }
    }
    ends
}

/// Whether a full stop after this word belongs to the word, as in "Mr. Smith", "J. K. Rowling", "z. B.",
/// "TP. Hồ Chí Minh", "e.g. this" and "3. Oktober". The number of a year is a word like any other.
fn is_shortened(word: &str) -> bool {
    const SHORT: &[&str] = &[
        "mr", "mrs", "ms", "mme", "dr", "st", "lt", "prof", "jr", "sr", "sra", "srta", "vs", "etc", "no", "ts", "ths",
        "gs", "pgs", "tp", "ee", "uu",
    ];
    let mut signs = word.chars();
    // "I", the Russian "Я" and letters with signs like the Vietnamese "ạ" are words.
    let is_letter = matches!(
        (signs.next(), signs.next()),
        (Some('A'..='H' | 'J'..='Z' | 'a'..='z' | '\u{0391}'..='\u{03A9}' | '\u{0410}'..='\u{042E}'), None)
    );
    let is_place = (1..=2).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_digit());
    is_letter || is_place || word.contains('.') || SHORT.contains(&word.to_lowercase().as_str())
}

/// True when another word has begun after `at`.
fn goes_on(text: &str, at: usize) -> bool {
    text[at..].chars().any(char::is_alphanumeric)
}

/// End of the first sentence in a text that goes on, in bytes. Very short sentences are taken
/// together with the next one.
pub fn first_sentence(text: &str) -> Option<usize> {
    sentence_ends(text).into_iter().find(|at| weight(&text[..*at]) >= SHORT_PIECE && goes_on(text, *at))
}

/// The same for the last part that ends with a comma.
pub fn last_clause(text: &str) -> Option<usize> {
    let spaced = |at: usize| text[at..].starts_with(' ');
    let end = |(at, c): (usize, char)| {
        let at = at + c.len_utf8();
        let closes = matches!(c, '、' | '，' | '；' | '،' | '؛') || matches!(c, ',' | ';' | ':') && spaced(at);
        (closes && weight(&text[..at]) >= SHORT_PIECE && goes_on(text, at)).then_some(at)
    };
    text.char_indices().rev().find_map(end)
}

/// Splits a long line at sentence ends, close to its middle, until every piece
/// is comfortable to read. The time is shared out by reading effort.
pub fn split_long(text: &str, start_ms: i64, end_ms: i64) -> Vec<Piece> {
    let total = weight(text);
    let whole = || vec![Piece { text: text.trim().to_owned(), start_ms, end_ms }];
    if total <= LONG_LINE {
        return whole();
    }
    let best = sentence_ends(text)
        .into_iter()
        .filter(|at| weight(&text[..*at]) >= SHORT_PIECE && weight(&text[*at..]) >= SHORT_PIECE)
        .min_by_key(|at| (weight(&text[..*at]) * 2).abs_diff(total));
    let Some(at) = best else { return whole() };
    let middle = moment_after(&text[..at], text, start_ms, end_ms);
    let mut pieces = split_long(&text[..at], start_ms, middle);
    pieces.extend(split_long(&text[at..], middle, end_ms));
    pieces
}

/// Estimates when the beginning of a text had been said, by reading effort.
pub fn moment_after(beginning: &str, text: &str, start_ms: i64, end_ms: i64) -> i64 {
    start_ms + (end_ms - start_ms) * weight(beginning) as i64 / weight(text).max(1) as i64
}

/// Shares the words out between the pieces of a line by counting letters. The
/// times of the words replace the estimated times of the pieces.
pub fn with_words(pieces: Vec<Piece>, words: Vec<Word>) -> Vec<(Piece, Vec<Word>)> {
    let letters = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).count();
    let mut words = words.into_iter();
    let (mut said, mut wanted) = (0, 0);
    let mut share = |piece: &Piece| {
        wanted += letters(&piece.text);
        let mut own = vec![];
        while said < wanted
            && let Some(word) = words.next()
        {
            said += letters(&word.text);
            own.push(word);
        }
        own
    };
    pieces
        .into_iter()
        .map(|mut piece| {
            let own = share(&piece);
            if let [first, .., last] = own.as_slice()
                && first.start_ms < last.end_ms
            {
                (piece.start_ms, piece.end_ms) = (first.start_ms, last.end_ms);
            }
            (piece, own)
        })
        .collect()
}

/// For a line that was cut in the middle of speech: separates the unfinished
/// last sentence, so that it can be completed by the next line.
/// Returns nothing to carry when that would hold back too much text.
pub fn split_unfinished(text: &str) -> (&str, &str) {
    let text = text.trim();
    match sentence_ends(text).into_iter().rfind(|at| *at < text.len()) {
        Some(at) if weight(&text[at..]) * 5 <= weight(text) * 2 => (text[..at].trim_end(), text[at..].trim_start()),
        _ => (text, ""),
    }
}

/// Joins a carried beginning with its continuation.
pub fn join(carried: &str, text: &str) -> String {
    if carried.is_empty() {
        return text.to_owned();
    }
    let carried = carried.trim_end_matches(|c| matches!(c, '…' | ' ' | '-') || PERIODS.contains(&c));
    let is_dense = carried.ends_with(is_dense_script) || text.starts_with(is_dense_script);
    format!("{carried}{}{text}", if is_dense { "" } else { " " })
}

/// Adds a word that somebody wrote along after a careful text. A small letter shows that the
/// sentence had not ended.
pub fn append(text: &str, word: &str) -> String {
    if word.starts_with(char::is_lowercase) || text.is_empty() {
        return join(text, word);
    }
    let space = if word.starts_with(is_dense_script) { "" } else { " " };
    format!("{text}{space}{word}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_ends_only_where_the_sentence_ends() {
        assert_eq!(draft_of("Where are", " Ở đâu. "), "Ở đâu");
        assert_eq!(draft_of("東京", "Tokyo。"), "Tokyo");
        assert_eq!(draft_of("Where are you?", "Bạn ở đâu?"), "Bạn ở đâu?");
        assert_eq!(draft_of("I waited.", "Tôi đã đợi."), "Tôi đã đợi.");
        assert_eq!(draft_of("Hm", "..."), "");
    }

    #[test]
    fn removes_what_was_not_said() {
        for (raw, want) in [
            ("[Music]", ""),
            ("(applause) Welcome back.", "Welcome back."),
            ("♪ la la ♪", "la la"),
            (" - Where are you? ", "Where are you?"),
            ("...", ""),
            ("【音楽】こんにちは", "こんにちは"),
            ("What (is this", "What is this"),
            ("<|en|> Hello", "Hello"),
            (". The UN hopes so.", "The UN hopes so."),
            ("? - Yes.", "Yes."),
            ("。今日は", "今日は"),
            (".NET is a name", ".NET is a name"),
            ("...and then?", "...and then?"),
            ("¿Dónde estás?", "¿Dónde estás?"),
        ] {
            assert_eq!(clean(raw), want, "{raw}");
        }
    }

    #[test]
    fn breaks_recogniser_loops_but_keeps_normal_repetition() {
        assert_eq!(clean("no no no no no no no no stop"), "no no no stop");
        assert_eq!(clean("No, no, no!"), "No, no, no!");
        assert_eq!(clean(&"I don't know. ".repeat(12)), "I don't know. I don't know. I don't know.");
        assert_eq!(clean("はははははははははは"), "ははは");
    }

    #[test]
    fn phantom_phrases_need_a_real_voice() {
        assert!(is_implausible("Thank you for watching!", 3000, 0.001, 0.0));
        assert!(is_implausible("謝謝觀看！", 3000, 0.001, 0.0));
        assert!(!is_implausible("Thank you for watching!", 2000, 0.05, 0.05));
        assert!(!is_implausible("What are you doing here?", 1500, 0.001, 0.05));
        assert!(is_implausible(&"word ".repeat(40), 1000, 0.05, 0.05));
        // A breath between two lines.
        assert!(is_implausible("Thank you.", 800, 0.005, 0.09));
        assert!(!is_implausible("Thank you.", 800, 0.02, 0.09), "somebody says it softly");
        assert!(!is_implausible("Thank you.", 800, 0.005, 0.0), "nothing is known about the first line");
    }

    #[test]
    fn it_takes_more_to_doubt_a_long_text() {
        for short in ["Yeah.", "Thank you so much.", "谢谢大家", "Cảm ơn bạn."] {
            assert!(is_invented(short, -2.5) && !is_invented(short, -1.5), "{short}");
        }
        for long in
            ["I have been waiting all this time.", "I'm gonna put this on my head.", "我们一起去看那片美丽的大海吧"]
        {
            assert!(is_invented(long, -4.0) && !is_invented(long, -2.5), "{long}");
        }
    }

    #[test]
    fn the_words_of_an_open_line_need_clear_speech() {
        assert!(is_spoken(1.0) && !is_spoken(0.9));
        // The same evidence is enough for a finished line.
        assert!(!is_invented("Yeah.", 0.9));
    }

    #[test]
    fn sentences_are_not_cut_inside_abbreviations_or_numbers() {
        let count = |t: &str| sentence_ends(t).len();
        assert_eq!(count("Mr. Smith paid 3.5 million. Really?"), 2);
        assert_eq!(count("J. K. Rowling wrote it."), 1);
        assert_eq!(count("何してるの？早く来て。"), 2);
        assert_eq!(count("Wait... what?"), 1);
        assert_eq!(count("no end"), 0);
        for whole in [
            "Am 3. Oktober treffen wir z. B. Peter.",
            "Prof. Smith met Srta. López in the EE. UU.",
            "TS. Nguyễn Văn An đến TP. Hồ Chí Minh.",
            "Это А. С. Пушкин.",
        ] {
            assert_eq!(count(whole), 1, "{whole}");
        }
        assert_eq!(count("In 1999. So am I. Vâng ạ. Кто? Я. Открой."), 6);
    }

    #[test]
    fn a_text_that_goes_on_can_be_cut_after_a_sentence_or_a_comma() {
        let sentence = |t: &'static str| first_sentence(t).map(|at| &t[..at]);
        assert_eq!(sentence("Where have you been? I was"), Some("Where have you been?"));
        assert_eq!(sentence("Where have you been?"), None, "nothing follows yet");
        assert_eq!(sentence("Yes. I know. But that is not all. We"), Some("Yes. I know. But that is not all."));
        assert_eq!(sentence("Yes. I know. We"), None, "too short for a line");
        assert_eq!(sentence("昨日はどこに行っていたの？ずっと"), Some("昨日はどこに行っていたの？"));

        let clause = |t: &'static str| last_clause(t).map(|at| &t[..at]);
        assert_eq!(
            clause("If I had known that, I would not have come, but"),
            Some("If I had known that, I would not have come,")
        );
        assert_eq!(clause("If I had known that,"), None);
        assert_eq!(clause("They paid us 10,000 dollars for"), None);
        assert_eq!(clause("昨日は雨が降っていたので、家に"), Some("昨日は雨が降っていたので、"));
    }

    #[test]
    fn long_lines_split_at_sentences_and_share_the_time() {
        let text = "I have been looking for you everywhere since this morning. Your mother called me three times \
                    and I did not know what to tell her. Where have you been?";
        let pieces = split_long(text, 1000, 9000);
        assert!(pieces.len() >= 2);
        assert_eq!((pieces[0].start_ms, pieces.last().unwrap().end_ms), (1000, 9000));
        assert!(pieces.windows(2).all(|p| p[0].end_ms == p[1].start_ms && p[0].start_ms < p[0].end_ms));
        assert_eq!(pieces.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" "), text);
        assert_eq!(split_long("Short line.", 0, 10).len(), 1);
        assert_eq!(split_long(&"x".repeat(300), 0, 10).len(), 1, "nothing to split at");
    }

    #[test]
    fn word_times_replace_estimates() {
        let word = |text: &str, start_ms| Word { text: text.into(), start_ms, end_ms: start_ms + 200 };
        let piece = |text: &str| Piece { text: text.into(), start_ms: 0, end_ms: 9_000 };
        let words = vec![word(" Where", 100), word("are you?", 400), word("I'm", 3_000), word("here.", 3_300)];
        let lines = with_words(vec![piece("Where are you?"), piece("I'm here.")], words);
        assert_eq!((lines[0].0.start_ms, lines[0].0.end_ms, lines[0].1.len()), (100, 600, 2));
        assert_eq!((lines[1].0.start_ms, lines[1].0.end_ms, lines[1].1.len()), (3_000, 3_500, 2));
        // Without words the estimate stays.
        assert_eq!(with_words(vec![piece("Hi")], vec![])[0].0.end_ms, 9_000);
    }

    #[test]
    fn an_unfinished_sentence_is_carried_over_only_when_short() {
        assert_eq!(
            split_unfinished("I told you not to come here again. But you"),
            ("I told you not to come here again.", "But you")
        );
        let long = "Stop. I was going to tell you that we have to leave before";
        assert_eq!(split_unfinished(long), (long, ""));
        assert_eq!(split_unfinished("Complete. Sentence."), ("Complete. Sentence.", ""));
        assert_eq!(join("But you", "never listen."), "But you never listen.");
        assert_eq!(join("私は。", "行きます。"), "私は行きます。");
        assert_eq!(join("昨日、", "東京に行きました。"), "昨日、東京に行きました。");
        assert_eq!(join("नहीं।", "मैं"), "नहीं मैं");
        assert_eq!(join("", "Hi"), "Hi");
    }

    #[test]
    fn words_go_on_after_a_text_that_seemed_complete() {
        assert_eq!(append("I was going.", "to"), "I was going to");
        assert_eq!(append("I was going.", "Then"), "I was going. Then");
        assert_eq!(append("I paid", "10"), "I paid 10");
        assert_eq!(append("私は行きます。", "明日"), "私は行きます。明日");
        assert_eq!(append("", "Hi"), "Hi");
    }

    #[test]
    fn comparison_ignores_case_and_punctuation() {
        assert!(same_words("Hello, there!", "hello there"));
        assert!(!same_words("Hello", "Help"));
    }

    #[test]
    fn a_text_goes_further_only_with_a_new_word_at_its_end() {
        for (before, text, want) in [
            ("", "Where", true),
            ("Where", "Where have you", true),
            ("where are you", "Where are you?", false),
            ("Where you been", "Where have you been?", false),
            ("Where have you bean", "Where have you been?", false),
            ("Where have you been", "Where have you", false),
            ("昨日は", "昨日は、東京", true),
            ("昨日は東京に行った", "昨日は、東京に行きました。", false),
        ] {
            assert_eq!(goes_further(before, text), want, "{before} | {text}");
        }
    }
}
