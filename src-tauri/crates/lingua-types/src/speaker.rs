use crate::{Gender, VoiceRef};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A voice that was told apart from the others within one session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SpeakerProfile {
    pub id: String,
    pub session_id: String,
    /// 1-based. Shown as "Speaker 1" until the user picks a name.
    pub number: u32,
    pub name: Option<String>,
    /// Estimated from the pitch of the voice. A hint for voice assignment, nothing more.
    pub voice_type: Gender,
    /// Assigned automatically or by the user.
    pub voice: Option<VoiceRef>,
    /// True once the user picked the voice, so automatic assignment leaves it alone.
    pub voice_locked: bool,
    #[ts(type = "number")]
    pub speech_ms: i64,
}

/// `None` leaves a field alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, optional_fields)]
pub struct SpeakerPatch {
    pub name: Option<String>,
    pub voice: Option<VoiceRef>,
    /// Takes a chosen voice away again, so that LINGUA chooses.
    pub automatic_voice: Option<bool>,
}

impl SpeakerPatch {
    /// An empty name takes the name away again. A chosen voice is never changed automatically.
    pub fn apply(&self, speaker: &mut SpeakerProfile) {
        if let Some(name) = &self.name {
            speaker.name = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
        }
        if let Some(voice) = &self.voice {
            (speaker.voice, speaker.voice_locked) = (Some(voice.clone()), true);
        } else if self.automatic_voice == Some(true) {
            (speaker.voice, speaker.voice_locked) = (None, false);
        }
    }
}
