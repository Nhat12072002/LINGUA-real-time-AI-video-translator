use crate::AppError;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LocalModelKind {
    Recognition,
    /// Writes along while somebody speaks. A model for recognition still writes the finished lines.
    InstantText,
    /// One model for all languages. It knows the conversation.
    Translation,
    /// Small models for English and one other language.
    QuickTranslation,
    Voice,
    SpeakerIdentification,
}

/// A model that can be downloaded and run on this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalModel {
    pub id: String,
    pub kind: LocalModelKind,
    pub name: String,
    pub description: String,
    /// LINGUA language codes. Empty means multilingual.
    pub languages: Vec<String>,
    /// Tells by itself which of its languages is spoken. False for everything but speech recognition.
    pub detects_language: bool,
    #[ts(type = "number")]
    pub download_bytes: u64,
    pub license: String,
    pub license_url: Option<String>,
    pub source_url: String,
    /// 1 to 5, measured on a 6-core laptop CPU.
    pub speed: u8,
    /// 1 to 5.
    pub quality: u8,
    pub recommended: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DownloadState {
    Queued,
    Downloading,
    Verifying,
    Unpacking,
    Installed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadProgress {
    pub model_id: String,
    pub state: DownloadState,
    #[ts(type = "number")]
    pub downloaded_bytes: u64,
    #[ts(type = "number")]
    pub total_bytes: u64,
    #[ts(type = "number")]
    pub bytes_per_second: u64,
    pub error: Option<AppError>,
}
