//! Writes a session as subtitles or as plain text.

use crate::text;
use lingua_types::{
    ExportContent, ExportFormat, ExportOptions, Session, SessionDetail, SpeakerProfile, TranscriptSegment,
    TranscriptionStatus,
};
use std::fmt::Write;

/// Widest row that is still comfortable to read, in Latin letters.
const ROW_WIDTH: usize = 42;
/// Shorter subtitles only flash up.
const MIN_ON_SCREEN_MS: i64 = 1_000;
const MAX_TITLE: usize = 80;

struct Cue {
    start: i64,
    end: i64,
    /// One entry per language, each on a single line.
    texts: Vec<String>,
}

/// The whole file. Lines end with a line feed.
pub fn render(detail: &SessionDetail, options: &ExportOptions) -> String {
    let timed = options.format != ExportFormat::Txt || options.include_timestamps;
    let mut cues: Vec<Cue> = detail.segments.iter().filter_map(|line| cue(line, detail, options)).collect();
    if timed {
        shift(&mut cues, options.offset_ms);
    }
    match options.format {
        ExportFormat::Srt => {
            separate(&mut cues);
            srt(&cues)
        }
        ExportFormat::Vtt => {
            separate(&mut cues);
            vtt(&cues)
        }
        ExportFormat::Txt => txt(&cues, timed, options.content == ExportContent::Both),
    }
}

/// `None` for a line that has nothing to show.
fn cue(line: &TranscriptSegment, detail: &SessionDetail, options: &ExportOptions) -> Option<Cue> {
    if matches!(line.transcription_status, TranscriptionStatus::Partial | TranscriptionStatus::Failed) {
        return None;
    }
    let original = text::single_line(&line.original_text);
    let translated = text::single_line(line.translated_text.as_deref().unwrap_or_default());
    let mut texts = match options.content {
        ExportContent::Original => vec![original],
        ExportContent::Translated if translated.is_empty() => vec![original],
        ExportContent::Translated => vec![translated],
        // The same text twice helps nobody.
        ExportContent::Both if translated == original => vec![original],
        ExportContent::Both => vec![translated, original],
    };
    texts.retain(|t| !t.is_empty());
    let first = texts.first_mut()?;
    if options.include_speakers
        && let Some(speaker) = detail.speakers.iter().find(|s| Some(&s.id) == line.speaker_id.as_ref())
    {
        *first = format!("{}: {first}", speaker_name(speaker, &options.unnamed_speaker));
    }
    Some(Cue { start: line.start_ms, end: line.end_ms, texts })
}

fn speaker_name(speaker: &SpeakerProfile, unnamed: &str) -> String {
    match text::single_line(speaker.name.as_deref().unwrap_or_default()) {
        name if name.is_empty() => unnamed.replace("{number}", &speaker.number.to_string()),
        name => name,
    }
}

/// Moves everything in time. What lies before zero is dropped or cut.
fn shift(cues: &mut Vec<Cue>, offset_ms: i64) {
    cues.retain_mut(|cue| {
        cue.start = cue.start.saturating_add(offset_ms).max(0);
        cue.end = cue.end.saturating_add(offset_ms);
        cue.end > 0
    });
    cues.sort_by_key(|cue| cue.start);
}

/// Gives every cue its minimum time and removes overlaps. A cue ends when the next one
/// begins, and the next one waits only as long as this cue needs its minimum.
fn separate(cues: &mut [Cue]) {
    let mut previous: Option<&mut Cue> = None;
    for cue in cues {
        if let Some(previous) = previous {
            cue.start = cue.start.max(previous.end.min(previous.start.saturating_add(MIN_ON_SCREEN_MS)));
            previous.end = previous.end.min(cue.start);
        }
        cue.end = cue.end.max(cue.start.saturating_add(MIN_ON_SCREEN_MS));
        previous = Some(cue);
    }
}

/// Splits a text that is too long for one row into two rows of similar width.
fn wrap(text: &str) -> String {
    if text::width(text) <= ROW_WIDTH {
        return text.to_owned();
    }
    let rows = |at: usize| (text[..at].trim_end(), text[at..].trim_start());
    let widest = |at: &usize| {
        let (top, bottom) = rows(*at);
        text::width(top).max(text::width(bottom))
    };
    match text::row_breaks(text).into_iter().min_by_key(widest).map(rows) {
        Some((top, bottom)) => format!("{top}\n{bottom}"),
        None => text.to_owned(),
    }
}

fn rows(cue: &Cue) -> String {
    cue.texts.iter().map(|t| wrap(t)).collect::<Vec<_>>().join("\n")
}

fn srt(cues: &[Cue]) -> String {
    let blocks =
        cues.iter().enumerate().map(|(index, cue)| format!("{}\n{}\n{}\n", index + 1, span(cue, ','), rows(cue)));
    blocks.collect::<Vec<_>>().join("\n")
}

fn vtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n");
    for cue in cues {
        let rows = rows(cue).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        // Writing to a string cannot fail.
        let _ = write!(out, "\n{}\n{rows}\n", span(cue, '.'));
    }
    out
}

fn txt(cues: &[Cue], timed: bool, spaced: bool) -> String {
    let blocks = cues.iter().map(|cue| {
        let time = if timed { format!("[{}] ", clock(cue.start)) } else { String::new() };
        format!("{time}{}\n", cue.texts.join("\n"))
    });
    blocks.collect::<Vec<_>>().join(if spaced { "\n" } else { "" })
}

fn clock(ms: i64) -> String {
    format!("{:02}:{:02}:{:02}", ms / 3_600_000, ms / 60_000 % 60, ms / 1_000 % 60)
}

/// The time line of a subtitle. SRT has a comma before the milliseconds and WebVTT a dot.
fn span(cue: &Cue, sign: char) -> String {
    let time = |ms| format!("{}{sign}{:03}", clock(ms), ms % 1_000);
    format!("{} --> {}", time(cue.start), time(cue.end))
}

/// A valid Windows file name such as `2026-03-10 Film night.srt`. The date comes first,
/// which sorts the files and keeps reserved names such as `CON.srt` impossible.
pub fn file_name(session: &Session, format: ExportFormat) -> String {
    let extension = match format {
        ExportFormat::Srt => "srt",
        ExportFormat::Vtt => "vtt",
        ExportFormat::Txt => "txt",
    };
    let allowed = session.title.replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], " ");
    let short: String = text::single_line(&allowed).chars().take(MAX_TITLE).collect();
    let title = match short.trim_matches([' ', '.']) {
        "" => "Transcript",
        title => title,
    };
    match local_date(session.started_at) {
        Some(date) => format!("{date} {title}.{extension}"),
        None => format!("LINGUA {title}.{extension}"),
    }
}

/// SQLite knows the time zone rules, and the statistics use the same days.
fn local_date(unix_ms: i64) -> Option<String> {
    let date = rusqlite::Connection::open_in_memory()
        .and_then(|db| db.query_row("SELECT date(?1 / 1000, 'unixepoch', 'localtime')", [unix_ms], |row| row.get(0)));
    date.unwrap_or_else(|e| {
        tracing::warn!("the date of a session could not be computed: {e}");
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{line, sample_session, speaker};

    fn options(format: ExportFormat, content: ExportContent) -> ExportOptions {
        ExportOptions {
            format,
            content,
            include_speakers: false,
            include_timestamps: false,
            offset_ms: 0,
            unnamed_speaker: "Người nói {number}".into(),
        }
    }

    fn said(n: i64, start_ms: i64, end_ms: i64, original: &str, translated: Option<&str>) -> TranscriptSegment {
        TranscriptSegment {
            start_ms,
            end_ms,
            original_text: original.into(),
            translated_text: translated.map(Into::into),
            ..line("s", n)
        }
    }

    fn detail(segments: Vec<TranscriptSegment>) -> SessionDetail {
        SessionDetail { session: sample_session("s"), segments, speakers: vec![speaker("s", 1), speaker("s", 2)] }
    }

    /// A short scene with two people, one of them named, and all kinds of special lines.
    fn scene() -> SessionDetail {
        let by = |number, line| TranscriptSegment { speaker_id: Some(speaker("s", number).id), ..line };
        let mut scene = detail(vec![
            by(1, said(1, 1_000, 3_500, "Where are you?", Some("Anh đang ở đâu?"))),
            by(2, said(2, 4_000, 6_000, "At R&D, <now>", None)),
            TranscriptSegment {
                transcription_status: TranscriptionStatus::Failed,
                ..said(3, 6_000, 7_000, "noise", None)
            },
            said(4, 3_661_001, 3_663_000, "Goodbye.", Some("Tạm biệt.")),
            TranscriptSegment {
                transcription_status: TranscriptionStatus::Partial,
                ..said(5, 3_664_000, 3_665_000, "And th", None)
            },
        ]);
        scene.speakers[0].name = Some(" Mai ".into());
        scene
    }

    #[test]
    fn srt_is_numbered_and_has_commas_in_its_times() {
        let both = ExportOptions { include_speakers: true, ..options(ExportFormat::Srt, ExportContent::Both) };
        let want = "\
1
00:00:01,000 --> 00:00:03,500
Mai: Anh đang ở đâu?
Where are you?

2
00:00:04,000 --> 00:00:06,000
Người nói 2: At R&D, <now>

3
01:01:01,001 --> 01:01:03,000
Tạm biệt.
Goodbye.
";
        assert_eq!(render(&scene(), &both), want);
    }

    #[test]
    fn vtt_has_a_header_dots_and_escaped_signs() {
        let want = "\
WEBVTT

00:00:01.000 --> 00:00:03.500
Anh đang ở đâu?

00:00:04.000 --> 00:00:06.000
At R&amp;D, &lt;now&gt;

01:01:01.001 --> 01:01:03.000
Tạm biệt.
";
        assert_eq!(render(&scene(), &options(ExportFormat::Vtt, ExportContent::Translated)), want);
    }

    #[test]
    fn text_can_have_times_and_names() {
        let plain = options(ExportFormat::Txt, ExportContent::Original);
        assert_eq!(render(&scene(), &plain), "Where are you?\nAt R&D, <now>\nGoodbye.\n");

        let full = ExportOptions {
            include_speakers: true,
            include_timestamps: true,
            ..options(ExportFormat::Txt, ExportContent::Both)
        };
        let want = "\
[00:00:01] Mai: Anh đang ở đâu?
Where are you?

[00:00:04] Người nói 2: At R&D, <now>

[01:01:01] Tạm biệt.
Goodbye.
";
        assert_eq!(render(&scene(), &full), want);
    }

    #[test]
    fn an_empty_session_is_still_a_valid_file() {
        for (format, want) in [(ExportFormat::Srt, ""), (ExportFormat::Vtt, "WEBVTT\n"), (ExportFormat::Txt, "")] {
            assert_eq!(render(&detail(vec![]), &options(format, ExportContent::Both)), want);
        }
    }

    #[test]
    fn empty_and_repeated_texts_are_not_shown() {
        let scene = detail(vec![
            said(1, 0, 2_000, " ", Some("")),
            said(2, 2_000, 4_000, "OK", Some("OK")),
            said(3, 4_000, 6_000, "one\n\ntwo", Some(" ")),
        ]);
        let text = render(&scene, &options(ExportFormat::Txt, ExportContent::Both));
        assert_eq!(text, "OK\n\none two\n");
    }

    fn times(segments: &[(i64, i64)], offset_ms: i64) -> Vec<(i64, i64)> {
        let mut cues: Vec<_> =
            segments.iter().map(|(start, end)| Cue { start: *start, end: *end, texts: vec![] }).collect();
        shift(&mut cues, offset_ms);
        separate(&mut cues);
        cues.iter().map(|c| (c.start, c.end)).collect()
    }

    #[test]
    fn cues_never_overlap_and_stay_long_enough_to_read() {
        // A short line gets more time when nobody speaks after it.
        assert_eq!(times(&[(500, 600), (5_000, 8_000)], 0), [(500, 1_500), (5_000, 8_000)]);
        // Two people at once: the first line ends when the second begins.
        assert_eq!(times(&[(0, 5_000), (3_000, 6_000)], 0), [(0, 3_000), (3_000, 6_000)]);
        // The next line waits until a short one could be read.
        assert_eq!(times(&[(0, 200), (200, 3_000)], 0), [(0, 1_000), (1_000, 3_000)]);
        assert_eq!(times(&[(9, 9), (9, 9), (9, 9)], 0), [(9, 1_009), (1_009, 2_009), (2_009, 3_009)]);
        // Lines that were stored out of order in time.
        assert_eq!(times(&[(4_000, 6_000), (1_000, 3_000)], 0), [(1_000, 3_000), (4_000, 6_000)]);
    }

    #[test]
    fn an_offset_moves_cuts_and_drops_cues() {
        let lines = [(1_000, 2_000), (2_000, 4_000), (5_000, 7_000)];
        assert_eq!(times(&lines, 1_500), [(2_500, 3_500), (3_500, 5_500), (6_500, 8_500)]);
        assert_eq!(times(&lines, -2_000), [(0, 2_000), (3_000, 5_000)]);
        assert_eq!(times(&lines, -2_500), [(0, 1_500), (2_500, 4_500)]);
        assert_eq!(times(&lines, i64::MIN), []);
        assert_eq!(times(&lines, i64::MAX).len(), 3);
    }

    #[test]
    fn an_offset_does_not_remove_lines_from_a_text_without_times() {
        let late = ExportOptions { offset_ms: -10_000, ..options(ExportFormat::Txt, ExportContent::Original) };
        assert_eq!(render(&scene(), &late).lines().count(), 3);
        assert_eq!(render(&scene(), &ExportOptions { include_timestamps: true, ..late }), "[01:00:51] Goodbye.\n");
    }

    #[test]
    fn long_lines_become_two_even_rows() {
        for (text, want) in [
            ("This line has exactly forty-two characters", "This line has exactly forty-two characters"),
            (
                "I have been looking for you everywhere since this morning.",
                "I have been looking for you\neverywhere since this morning.",
            ),
            (
                "https://example.com/a/very/long/address/without/any/space",
                "https://example.com/a/very/long/address/without/any/space",
            ),
            // 24 wide characters need 48 columns.
            ("我们明天早上八点在北京见面，请你们千万不要迟到。", "我们明天早上八点在北京\n见面，请你们千万不要迟到。"),
        ] {
            assert_eq!(wrap(text), want);
        }
        let thai = "ฉันไม่รู้ว่าจะพูดอะไรกับเขาอีกแล้วเพราะเขาไม่เคยฟังฉันเลยสักครั้งเดียวในชีวิต";
        let rows = wrap(thai);
        assert_eq!(rows.lines().count(), 2);
        assert_eq!(rows.replace('\n', ""), thai);
    }

    #[test]
    fn file_names_are_valid_on_windows() {
        let noon = 1_773_144_000_000; // 2026-03-10 12:00 UTC
        let name = |title: &str| {
            file_name(&Session { title: title.into(), started_at: noon, ..sample_session("s") }, ExportFormat::Srt)
        };
        let date = name("x").split(' ').next().unwrap().to_owned();
        assert!(["2026-03-10", "2026-03-11"].contains(&date.as_str()), "{date}");
        for (title, want) in [
            ("Phim tối: tập 1/2?", "Phim tối tập 1 2"),
            ("CON", "CON"),
            (" ..\\\n* ", "Transcript"),
            ("The end...", "The end"),
        ] {
            assert_eq!(name(title), format!("{date} {want}.srt"));
        }
        assert!(name(&"🎬".repeat(300)).encode_utf16().count() < 255);
        let vtt = file_name(&sample_session("s"), ExportFormat::Vtt);
        assert!(vtt.ends_with(" Untitled.vtt"), "{vtt}");
        let folder = crate::testing::TempFolder::new();
        for title in ["CON.a", "NUL", "a|b<c>\"d\"", "đêm 夜 🎬"] {
            std::fs::write(folder.path().join(name(title)), "x").unwrap();
            assert!(folder.path().join(name(title)).is_file(), "{title}");
        }
    }
}
