use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Gender {
    Male,
    Female,
    Neutral,
    #[default]
    Unknown,
}

/// Identifies a voice across providers.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VoiceRef {
    pub connection_id: String,
    pub voice_id: String,
}

/// A voice as described by its provider. Fields the provider does not document stay empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Voice {
    pub connection_id: String,
    pub voice_id: String,
    pub name: String,
    pub provider_name: String,
    /// LINGUA language codes this voice can speak. Empty means any language of the model.
    pub languages: Vec<String>,
    pub accent: Option<String>,
    pub gender: Gender,
    pub age: Option<String>,
    pub description: Option<String>,
    /// Lower-case traits such as `deep`, `soft`, `narrator`, `conversational`. [`Self::FAST`] is one of them.
    pub tags: Vec<String>,
    /// Speaking styles that can be requested, exactly as the provider names them.
    pub styles: Vec<String>,
    /// False for a local voice that has to be downloaded first.
    pub installed: bool,
    /// Local model that provides this voice.
    pub model_id: Option<String>,
    pub license: Option<String>,
    pub favorite: bool,
}

impl Voice {
    /// The trait of voices that speak nearly at once.
    pub const FAST: &str = "fast";

    pub fn is_fast(&self) -> bool {
        self.tags.iter().any(|tag| tag == Self::FAST)
    }

    pub fn reference(&self) -> VoiceRef {
        VoiceRef { connection_id: self.connection_id.clone(), voice_id: self.voice_id.clone() }
    }

    pub fn speaks(&self, language: &str) -> bool {
        self.languages.is_empty() || self.languages.iter().any(|l| l.eq_ignore_ascii_case(language))
    }
}

/// Voice controls. Speed, pitch and volume work with every provider, because LINGUA
/// applies them itself where the provider cannot. The other controls are hidden
/// unless the capabilities of the provider list them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct VoiceTuning {
    /// 1.0 is the natural speed. 0.5 to 2.0.
    pub speed: f32,
    /// Semitones, -6 to 6. Applied by LINGUA.
    pub pitch: f32,
    /// 0 to 1.5. Applied by LINGUA.
    pub volume: f32,
    /// 0 to 1.
    pub stability: f32,
    /// 0 to 1.
    pub similarity: f32,
    /// One of [`Voice::styles`], or free text for providers that accept instructions.
    pub style: Option<String>,
}

impl Default for VoiceTuning {
    fn default() -> Self {
        Self { speed: 1.0, pitch: 0.0, volume: 1.0, stability: 0.5, similarity: 0.75, style: None }
    }
}
