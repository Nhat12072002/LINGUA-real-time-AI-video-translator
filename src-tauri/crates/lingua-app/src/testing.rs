//! Helpers for the tests of this crate.

use crate::{App, Paths, Surroundings, Windows};
use lingua_engine::ports::WindowsSound;
use lingua_store::MemoryKeyStore;
use lingua_types::{AppEvent, AudioLevels};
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
        let folder = std::env::temp_dir().join(format!("lingua-app-{}", uuid::Uuid::now_v7()));
        let app = App::open(Surroundings {
            paths: Paths { data: folder.join("data"), local: folder.join("local") },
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
