//! Helpers for the tests of this crate.

use crate::Store;
use lingua_types::{
    Gender, OutputFeatures, Session, SpeakerProfile, TranscriptSegment, TranscriptionStatus, TranslationStatus,
    VoiceStatus,
};
use std::path::{Path, PathBuf};

/// A folder that is removed with the value, also when the test fails.
pub struct TempFolder(PathBuf);

impl TempFolder {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!("lingua-store-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// True when any file in the folder contains the bytes.
    pub fn contains(&self, needle: &str) -> bool {
        let files: Vec<_> = std::fs::read_dir(&self.0).unwrap().map(|f| f.unwrap().path()).collect();
        assert!(!files.is_empty());
        let first = needle.as_bytes()[0];
        files.iter().any(|file| {
            let bytes = std::fs::read(file).unwrap();
            bytes.iter().enumerate().any(|(i, b)| *b == first && bytes[i..].starts_with(needle.as_bytes()))
        })
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn sample_session(id: &str) -> Session {
    Session {
        id: id.into(),
        title: "Untitled".into(),
        source_language: None,
        target_language: "vi".into(),
        capture_label: "All applications".into(),
        features: OutputFeatures::default(),
        recognition_name: None,
        translation_name: None,
        speech_name: None,
        started_at: 1_000,
        ended_at: None,
        duration_ms: 0,
        segment_count: 0,
        word_count: 0,
    }
}

pub fn store_with(sessions: &[&str]) -> Store {
    let store = Store::in_memory().unwrap();
    for id in sessions {
        store.save_session(&sample_session(id)).unwrap();
    }
    store
}

/// Two words, one second long, starting `n` seconds after the session.
pub fn line(session_id: &str, n: i64) -> TranscriptSegment {
    TranscriptSegment {
        id: format!("{session_id}/line {n}"),
        session_id: session_id.into(),
        sequence: n,
        revision: 1,
        start_ms: n * 1_000,
        end_ms: (n + 1) * 1_000,
        original_text: format!("Hello {n}"),
        translated_text: Some(format!("Xin chào {n}")),
        source_language: None,
        target_language: "vi".into(),
        speaker_id: None,
        transcription_status: TranscriptionStatus::Final,
        translation_status: TranslationStatus::Done,
        voice_status: VoiceStatus::Off,
        words: vec![],
        error: None,
        latency: Default::default(),
        created_at: 1,
        updated_at: 2,
    }
}

pub fn speaker(session_id: &str, number: u32) -> SpeakerProfile {
    SpeakerProfile {
        id: format!("{session_id}/speaker {number}"),
        session_id: session_id.into(),
        number,
        name: None,
        voice_type: Gender::Unknown,
        voice: None,
        voice_locked: false,
        speech_ms: 1_000,
    }
}
