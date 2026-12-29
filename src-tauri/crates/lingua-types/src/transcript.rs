use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TranscriptionStatus {
    /// Still being spoken. The text will change and is not stored.
    Partial,
    Final,
    /// Corrected by the user.
    Edited,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TranslationStatus {
    Pending,
    /// A quick translation is visible. More words or a better translation will change it.
    Draft,
    Translating,
    Done,
    Edited,
    /// The original is kept and shown as "translation unavailable".
    Failed,
    /// Source and target language are the same, or translation is off.
    Skipped,
}

impl TranslationStatus {
    /// Whether the translation is still to come, or can still change by itself.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Pending | Self::Draft | Self::Translating)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VoiceStatus {
    /// Dubbing was off for this line.
    Off,
    Pending,
    Generating,
    Ready,
    Playing,
    Played,
    /// Dropped because it was too late to be useful.
    Skipped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Word {
    pub text: String,
    #[ts(type = "number")]
    pub start_ms: i64,
    #[ts(type = "number")]
    pub end_ms: i64,
}

/// Measured processing time of one line. `None` means the stage did not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SegmentLatency {
    pub recognition_ms: Option<u32>,
    pub translation_ms: Option<u32>,
    /// Until the first audio of the voice was available.
    pub voice_ms: Option<u32>,
    /// From the end of the spoken line to the translated subtitle.
    pub subtitle_delay_ms: Option<u32>,
    /// From the end of the spoken line to the start of the translated voice.
    pub voice_delay_ms: Option<u32>,
}

/// One subtitle line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TranscriptSegment {
    pub id: String,
    pub session_id: String,
    /// Position in the dialogue. Display order never depends on arrival order.
    #[ts(type = "number")]
    pub sequence: i64,
    /// Grows with every change. A receiver ignores a revision older than the one it has.
    pub revision: u32,
    #[ts(type = "number")]
    pub start_ms: i64,
    #[ts(type = "number")]
    pub end_ms: i64,
    pub original_text: String,
    pub translated_text: Option<String>,
    pub source_language: Option<String>,
    pub target_language: String,
    pub speaker_id: Option<String>,
    pub transcription_status: TranscriptionStatus,
    pub translation_status: TranslationStatus,
    pub voice_status: VoiceStatus,
    pub words: Vec<Word>,
    /// Sentence for the user about the stage that failed.
    pub error: Option<String>,
    pub latency: SegmentLatency,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub updated_at: i64,
}

impl TranscriptSegment {
    /// Takes the translation of a line that looked like `asked` when the translator got it. When the
    /// user has written something since then, these words stay and the answer is false. Counting the
    /// revision is up to the caller.
    pub fn accept_translation(&mut self, asked: &Self, translation: &str) -> bool {
        if self.original_text != asked.original_text || self.translated_text != asked.translated_text {
            return false;
        }
        self.translated_text = Some(translation.to_owned());
        self.translation_status = TranslationStatus::Done;
        self.error = None;
        true
    }
}

/// User correction of a stored line. `None` leaves a field alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, optional_fields)]
pub struct SegmentPatch {
    pub original_text: Option<String>,
    pub translated_text: Option<String>,
    pub speaker_id: Option<String>,
}

impl SegmentPatch {
    /// Carries the correction into a line. Counting the revision is up to the caller.
    pub fn apply(&self, line: &mut TranscriptSegment) {
        if let Some(text) = self.original_text.as_ref().filter(|t| **t != line.original_text) {
            line.original_text = text.clone();
            line.transcription_status = TranscriptionStatus::Edited;
            // The times belong to the old words.
            line.words.clear();
        }
        if let Some(text) = self.translated_text.as_ref().filter(|t| line.translated_text.as_ref() != Some(*t)) {
            line.translated_text = Some(text.clone());
            line.translation_status = TranslationStatus::Edited;
            line.error = None;
        }
        if let Some(speaker) = &self.speaker_id {
            line.speaker_id = Some(speaker.clone());
        }
    }
}
