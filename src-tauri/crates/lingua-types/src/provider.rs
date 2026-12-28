use crate::AppError;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The three jobs a provider can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ServiceKind {
    Recognition,
    Translation,
    Speech,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProviderKind {
    /// Models that run on this computer. Always present.
    Local,
    /// Voices that come with Windows. Always present.
    Windows,
    OpenAi,
    /// Any server that speaks the OpenAI protocol: Groq, Ollama, LM Studio, faster-whisper servers.
    OpenAiCompatible,
    DeepL,
    GoogleCloud,
    ElevenLabs,
    AzureSpeech,
}

/// What a service really supports. The interface shows only what is true here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Capabilities {
    pub streaming: bool,
    // Recognition
    pub language_detection: bool,
    pub word_timestamps: bool,
    // Translation
    pub context: bool,
    pub glossary: bool,
    pub styles: bool,
    // Speech
    /// Native speed control. Without it LINGUA changes the tempo itself.
    pub speed: bool,
    pub stability: bool,
    pub similarity: bool,
    pub speaking_style: bool,
    pub voice_cloning: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModelOption {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ServiceDescriptor {
    pub service: ServiceKind,
    pub capabilities: Capabilities,
    pub models: Vec<ModelOption>,
    pub default_model: Option<String>,
    /// LINGUA language codes. Empty means that the list depends on the model.
    pub languages: Vec<String>,
}

/// Static description of a provider, used to build the setup screens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderDescriptor {
    pub kind: ProviderKind,
    pub name: String,
    pub summary: String,
    pub services: Vec<ServiceDescriptor>,
    pub needs_key: bool,
    pub needs_region: bool,
    pub custom_endpoint: bool,
    pub default_endpoint: Option<String>,
    /// Page where the user creates a key.
    pub key_url: Option<String>,
    /// True when nothing leaves this computer.
    pub is_local: bool,
    /// Plain sentence about what is sent where.
    pub privacy_note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct ServiceModels {
    pub recognition: Option<String>,
    pub translation: Option<String>,
    pub speech: Option<String>,
}

impl ServiceModels {
    pub fn get(&self, service: ServiceKind) -> Option<&str> {
        match service {
            ServiceKind::Recognition => self.recognition.as_deref(),
            ServiceKind::Translation => self.translation.as_deref(),
            ServiceKind::Speech => self.speech.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConnectionStatus {
    /// Never tested.
    #[default]
    Unknown,
    Ready,
    /// A key, a region or a model is missing.
    NeedsSetup,
    Failed,
}

/// One configured account or server. A single OpenAI connection serves
/// recognition, translation and speech, so a key is entered once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Connection {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    pub endpoint: Option<String>,
    pub region: Option<String>,
    pub timeout_ms: u32,
    pub max_retries: u8,
    pub models: ServiceModels,
    /// The key itself stays in Windows Credential Manager and never reaches the frontend.
    pub has_key: bool,
    /// Built-in connections cannot be deleted.
    pub builtin: bool,
    pub status: ConnectionStatus,
    pub status_message: Option<String>,
    #[ts(type = "number | null")]
    pub checked_at: Option<i64>,
}

/// Id of the built-in connection for models on this computer.
pub const LOCAL_CONNECTION_ID: &str = "local";
/// Id of the built-in connection for Windows voices.
pub const WINDOWS_CONNECTION_ID: &str = "windows";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConnectionInput {
    /// `None` creates a connection.
    pub id: Option<String>,
    pub kind: ProviderKind,
    pub name: String,
    pub endpoint: Option<String>,
    pub region: Option<String>,
    pub timeout_ms: u32,
    pub max_retries: u8,
    pub models: ServiceModels,
    /// Write only. `None` keeps the stored key, unless the address now leads to another server. An
    /// empty text takes the stored key away.
    pub api_key: Option<String>,
}

// Written by hand so that a key can never end up in a log line.
impl std::fmt::Debug for ConnectionInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionInput")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("models", &self.models)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConnectionTest {
    pub ok: bool,
    pub latency_ms: u32,
    /// Sentence for the user, for example "Connected. 12 voices available."
    pub message: String,
    pub error: Option<AppError>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_the_key() {
        let input = ConnectionInput {
            id: None,
            kind: ProviderKind::OpenAi,
            name: "OpenAI".into(),
            endpoint: None,
            region: None,
            timeout_ms: 1,
            max_retries: 0,
            models: ServiceModels::default(),
            api_key: Some("sk-very-secret".into()),
        };
        let text = format!("{input:?}");
        assert!(!text.contains("very-secret"), "{text}");
        assert!(text.contains("<redacted>"));
    }
}
