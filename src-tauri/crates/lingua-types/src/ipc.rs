//! Payloads that exist only between the backend and the windows.

use crate::{
    ActiveService, AppError, Connection, EngineStatus, Language, ProviderDescriptor, ServiceKind, Session, Settings,
    SpeakerProfile, TranscriptSegment,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Everything a window needs to draw its first frame.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Bootstrap {
    pub version: String,
    pub settings: Settings,
    pub languages: Vec<Language>,
    pub providers: Vec<ProviderDescriptor>,
    pub connections: Vec<Connection>,
    pub status: EngineStatus,
    /// Lines of the running session, or of the last one since LINGUA started.
    pub segments: Vec<TranscriptSegment>,
    pub speakers: Vec<SpeakerProfile>,
}

/// Whether one job could be done right now with the current settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ServiceState {
    pub service: ServiceKind,
    pub ready: bool,
    /// The selected provider, also when it is not ready.
    pub provider: Option<ActiveService>,
    /// Why it is not ready.
    pub problem: Option<AppError>,
    /// Ids of local models without which it cannot work.
    pub missing_models: Vec<String>,
    /// Ids of local models that are not there either, and would make it faster or better.
    pub optional_models: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SetupStatus {
    pub recognition: ServiceState,
    pub translation: ServiceState,
    pub speech: ServiceState,
}

/// A stored session with everything that belongs to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionDetail {
    pub session: Session,
    /// In the order of the dialogue.
    pub segments: Vec<TranscriptSegment>,
    pub speakers: Vec<SpeakerProfile>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LANGUAGES;

    /// The tests of the interface start from the real defaults, so they cannot drift.
    #[test]
    fn defaults_are_written_for_the_interface_tests() {
        let defaults = serde_json::json!({
            "settings": Settings::default(),
            "languages": LANGUAGES,
            "status": EngineStatus::default(),
        });
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src/test/defaults.json");
        std::fs::write(file, format!("{}\n", serde_json::to_string_pretty(&defaults).unwrap())).unwrap();
    }
}
