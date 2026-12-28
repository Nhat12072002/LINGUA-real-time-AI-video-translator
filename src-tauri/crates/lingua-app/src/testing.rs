//! Helpers for the tests of this crate.

use crate::desk::Account;
use crate::journal::unix_ms;
use crate::{App, Paths, Surroundings, Windows};
use lingua_engine::ports::WindowsSound;
use lingua_store::{MemoryKeyStore, Store};
use lingua_types::{
    AppEvent, AudioLevels, Connection, ConnectionStatus, Gender, OutputFeatures, ProviderKind, Secret, ServiceModels,
    Session, SpeakerProfile, TranscriptSegment, TranscriptionStatus, TranslationStatus, Voice, VoiceStatus,
};
use std::path::PathBuf;
use std::sync::Arc;

/// Nobody looks.
pub struct NoWindows;

impl Windows for NoWindows {
    fn event(&self, _: AppEvent) {}
    fn levels(&self, _: AudioLevels) {}
}

/// LINGUA with a folder of its own, which disappears together with the value.
pub struct TestApp {
    pub app: App,
    folder: PathBuf,
}

impl TestApp {
    pub fn open() -> Self {
        Self::open_with(|_| {})
    }

    /// Opens LINGUA with what an earlier one has stored.
    pub fn open_with(earlier: impl FnOnce(&Store)) -> Self {
        let folder = std::env::temp_dir().join(format!("lingua-app-{}", uuid::Uuid::now_v7()));
        let paths = Paths { data: folder.join("data"), local: folder.join("local") };
        earlier(&Store::open(&paths.database()).unwrap().store);
        let app = App::open(Surroundings {
            paths,
            keys: Arc::new(MemoryKeyStore::default()),
            sound: Arc::new(WindowsSound { volume_journal: folder.join("volumes.json") }),
            windows: Arc::new(NoWindows),
        });
        Self { app: app.unwrap(), folder }
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A connection to a provider on the internet.
pub(crate) fn account(id: &str, kind: ProviderKind) -> Account {
    Account {
        connection: Connection {
            id: id.into(),
            kind,
            name: "Online".into(),
            endpoint: None,
            region: Some("westeurope".into()),
            timeout_ms: 5_000,
            max_retries: 0,
            models: ServiceModels::default(),
            has_key: true,
            builtin: false,
            status: ConnectionStatus::Ready,
            status_message: None,
            checked_at: None,
        },
        key: Some(Secret::new("sk-mine")),
    }
}

/// A voice that speaks every language.
pub fn voice(connection_id: &str, id: &str) -> Voice {
    Voice {
        connection_id: connection_id.into(),
        voice_id: id.into(),
        name: id.into(),
        provider_name: "Online".into(),
        languages: vec![],
        accent: None,
        gender: Gender::Unknown,
        age: None,
        description: None,
        tags: vec![],
        styles: vec![],
        installed: true,
        model_id: None,
        license: None,
        favorite: false,
    }
}

pub fn session(id: &str) -> Session {
    Session {
        id: id.into(),
        title: "All applications".into(),
        source_language: None,
        target_language: "vi".into(),
        capture_label: "All applications".into(),
        features: OutputFeatures::default(),
        recognition_name: None,
        translation_name: None,
        speech_name: None,
        started_at: unix_ms(),
        ended_at: None,
        duration_ms: 0,
        segment_count: 0,
        word_count: 0,
    }
}

pub fn line(session_id: &str, revision: u32, text: &str) -> TranscriptSegment {
    TranscriptSegment {
        id: format!("{session_id}/line"),
        session_id: session_id.into(),
        sequence: 1,
        revision,
        start_ms: 0,
        end_ms: 1_000,
        original_text: text.into(),
        translated_text: None,
        source_language: None,
        target_language: "vi".into(),
        speaker_id: None,
        transcription_status: TranscriptionStatus::Final,
        translation_status: TranslationStatus::Skipped,
        voice_status: VoiceStatus::Off,
        words: vec![],
        error: None,
        latency: Default::default(),
        created_at: 1,
        updated_at: 1,
    }
}

pub fn speaker(session_id: &str, name: &str) -> SpeakerProfile {
    SpeakerProfile {
        id: format!("{session_id}/speaker"),
        session_id: session_id.into(),
        number: 1,
        name: Some(name.into()),
        voice_type: Gender::Unknown,
        voice: None,
        voice_locked: false,
        speech_ms: 1_000,
    }
}
