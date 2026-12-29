use crate::{
    AppError, CaptureSource, Connection, DownloadProgress, ErrorCode, OutputFeatures, Settings, SpeakerProfile,
    TranscriptSegment, VoiceRef,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EngineState {
    #[default]
    Idle,
    /// Opening the device and loading models.
    Starting,
    Listening,
    Stopping,
    /// The last session ended because of `EngineStatus::error`.
    Failed,
}

/// How the sound is captured right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CaptureInfo {
    pub source: CaptureSource,
    /// "All applications", the device name or the application name.
    pub label: String,
    /// True when LINGUA's own voice cannot reach the recogniser.
    pub excludes_own_voice: bool,
    /// Limitation the user should know about.
    pub warning: Option<String>,
}

/// One provider in use, with the plain sentence about where the data goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActiveService {
    pub connection_id: String,
    pub name: String,
    pub model: Option<String>,
    pub is_local: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EngineStatus {
    pub state: EngineState,
    pub session_id: Option<String>,
    #[ts(type = "number | null")]
    pub started_at: Option<i64>,
    pub capture: Option<CaptureInfo>,
    /// Progress text while starting, for example "Loading the speech model".
    pub detail: Option<String>,
    pub error: Option<AppError>,
    /// Cloud work is paused until the connection returns.
    pub offline: bool,
    pub features: OutputFeatures,
    pub detected_language: Option<String>,
    pub recognition: Option<ActiveService>,
    pub translation: Option<ActiveService>,
    pub speech: Option<ActiveService>,
}

/// What the pipeline is doing at this moment. Every field reflects real work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PipelineActivity {
    pub hearing_speech: bool,
    pub transcribing: u32,
    pub translating: u32,
    pub generating_voice: u32,
    pub playing_voice: bool,
}

/// Measured times of one stage over the last 50 runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StageLatency {
    pub last_ms: Option<u32>,
    pub average_ms: Option<u32>,
    pub p95_ms: Option<u32>,
    pub samples: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NetworkState {
    /// Nothing in use needs the internet.
    #[default]
    NotNeeded,
    Online,
    Offline,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EngineMetrics {
    pub recognition: StageLatency,
    pub translation: StageLatency,
    /// Until the first audio of a voice line.
    pub voice: StageLatency,
    /// From a spoken word to its text, while its line is still being spoken. Whenever a text with new words
    /// appears, this is the time since the newest of them was said. A recogniser that does not know when that
    /// was counts from the end of the sound that it has heard.
    pub live_text: StageLatency,
    /// End of the spoken line to translated subtitle.
    pub subtitle_delay: StageLatency,
    /// End of the spoken line to start of the translated voice.
    pub voice_delay: StageLatency,
    /// Captured audio that waits for processing.
    pub audio_buffer_ms: u32,
    pub waiting_recognition: u32,
    pub waiting_translation: u32,
    pub waiting_voice: u32,
    /// Work given up because the computer or the provider was too slow.
    pub dropped_lines: u32,
    pub dropped_voices: u32,
    /// Share of all cores used by LINGUA and the browser engine of its window, 0 to 100.
    pub cpu_percent: f32,
    pub memory_mb: u32,
    pub network: NetworkState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NoticeLevel {
    Info,
    Success,
    Warning,
    Error,
}

/// A message that deserves a toast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Notice {
    pub level: NoticeLevel,
    pub title: String,
    pub message: Option<String>,
    pub code: Option<ErrorCode>,
}

impl Notice {
    pub fn new(level: NoticeLevel, title: impl Into<String>) -> Self {
        Self { level, title: title.into(), message: None, code: None }
    }

    pub fn from_error(title: impl Into<String>, error: &AppError) -> Self {
        Self {
            level: NoticeLevel::Error,
            title: title.into(),
            message: Some(error.full_text()),
            code: Some(error.code),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PreviewState {
    Loading,
    Playing,
    Stopped,
}

/// Everything the backend tells the windows, sent as Tauri event `lingua:event`.
/// Meter data travels separately as `lingua:levels` ([`crate::AudioLevels`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
#[ts(export)]
#[allow(clippy::large_enum_variant)]
pub enum AppEvent {
    Status {
        status: EngineStatus,
    },
    Activity {
        activity: PipelineActivity,
    },
    /// Insert or update by id.
    Segment {
        segment: TranscriptSegment,
    },
    /// A partial line turned out to be empty.
    SegmentRemoved {
        segment_id: String,
    },
    /// All speakers of the running session.
    Speakers {
        speakers: Vec<SpeakerProfile>,
    },
    /// Once per second while a session runs.
    Metrics {
        metrics: EngineMetrics,
    },
    Settings {
        settings: Settings,
    },
    Connections {
        connections: Vec<Connection>,
    },
    Download {
        progress: DownloadProgress,
    },
    /// A voice sample, or the voice of one line that is played again.
    VoicePreview {
        voice: VoiceRef,
        segment_id: Option<String>,
        state: PreviewState,
    },
    Notice {
        notice: Notice,
    },
}

pub const EVENT_NAME: &str = "lingua:event";
pub const LEVELS_EVENT_NAME: &str = "lingua:levels";
