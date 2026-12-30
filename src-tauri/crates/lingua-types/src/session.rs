use crate::OutputFeatures;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One run from START to STOP.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Session {
    pub id: String,
    pub title: String,
    /// `None` means automatic detection.
    pub source_language: Option<String>,
    pub target_language: String,
    /// What was captured, for example "All applications" or "VLC media player".
    pub capture_label: String,
    pub features: OutputFeatures,
    pub recognition_name: Option<String>,
    pub translation_name: Option<String>,
    pub speech_name: Option<String>,
    #[ts(type = "number")]
    pub started_at: i64,
    /// `None` while running, or after a crash.
    #[ts(type = "number | null")]
    pub ended_at: Option<i64>,
    #[ts(type = "number")]
    pub duration_ms: i64,
    pub segment_count: u32,
    pub word_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, optional_fields)]
pub struct SessionQuery {
    /// Matches the title and the text of the lines.
    pub text: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionPage {
    pub sessions: Vec<Session>,
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DailyUsage {
    /// Local date, `YYYY-MM-DD`.
    pub date: String,
    #[ts(type = "number")]
    pub listening_ms: i64,
    pub lines: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UsageStatistics {
    pub sessions: u32,
    #[ts(type = "number")]
    pub listening_ms: i64,
    pub lines: u32,
    pub words: u32,
    pub voiced_lines: u32,
    /// Average over all lines that have the measurement.
    pub average_subtitle_delay_ms: Option<u32>,
    /// The last 14 days, oldest first, without gaps.
    pub daily: Vec<DailyUsage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExportFormat {
    Srt,
    Vtt,
    Txt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExportContent {
    Original,
    Translated,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub content: ExportContent,
    pub include_speakers: bool,
    /// Text format only. SRT and VTT always have times.
    pub include_timestamps: bool,
    /// Shifts every time, to line the file up with a video.
    #[ts(type = "number")]
    pub offset_ms: i64,
    /// What a speaker without a name is called in the language of the interface, with `{number}` in it.
    pub unnamed_speaker: String,
}
