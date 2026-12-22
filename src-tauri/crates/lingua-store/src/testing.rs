//! Helpers for the tests of this crate.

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
