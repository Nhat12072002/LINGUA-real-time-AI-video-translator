//! Access to ONNX Runtime for the models that sherpa-onnx cannot run.
//!
//! LINGUA ships one `onnxruntime.dll`. sherpa-onnx links against it, and this
//! module loads the same file, so both share one runtime.

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::SessionBuilder;
use std::fmt::Display;
use std::path::Path;
use std::sync::OnceLock;

/// Technical failure of a model. [`crate`] turns it into a sentence for the user.
#[derive(Debug)]
pub struct Failure(pub String);

pub type Result<T> = std::result::Result<T, Failure>;

pub fn failed(reason: impl Display) -> Failure {
    Failure(reason.to_string())
}

impl<T> From<ort::Error<T>> for Failure {
    fn from(error: ort::Error<T>) -> Self {
        Self(error.message().to_owned())
    }
}

/// Settings for the sessions of one model.
#[derive(Debug, Clone)]
pub struct Graph {
    threads: usize,
    entries: Vec<(&'static str, String)>,
}

impl Graph {
    pub fn new(threads: usize) -> Self {
        // Waiting threads must not burn CPU time that the video needs.
        Self { threads: threads.max(1), entries: vec![] }.with("session.intra_op.allow_spinning", "0")
    }

    /// Adds an entry from `onnxruntime_session_options_config_keys.h`. The last one with a key counts.
    pub fn with(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.entries.push((key, value.into()));
        self
    }

    /// For a model that makes many short runs one after the other: threads wait awake for the next
    /// piece of work, and sleep as soon as the run is over.
    pub fn eager(self) -> Self {
        self.with("session.intra_op.allow_spinning", "1").with("session.force_spinning_stop", "1")
    }

    pub fn open(&self, file: &Path) -> Result<Session> {
        Ok(self.builder()?.commit_from_file(file)?)
    }

    /// For models that are part of the program, or that were changed after reading. ONNX Runtime
    /// makes its own copy.
    pub fn open_bytes(&self, model: &[u8]) -> Result<Session> {
        Ok(self.builder()?.commit_from_memory(model)?)
    }

    fn builder(&self) -> Result<SessionBuilder> {
        let mut builder = Session::builder(environment()?)?.with_intra_threads(self.threads)?.with_inter_threads(1)?;
        for (key, value) in &self.entries {
            builder = builder.with_config_entry(key, value)?;
        }
        Ok(builder)
    }
}

fn environment() -> Result<&'static Environment> {
    static ENVIRONMENT: OnceLock<std::result::Result<Environment, String>> = OnceLock::new();
    ENVIRONMENT
        .get_or_init(|| {
            // Windows has an older onnxruntime.dll of its own, so the full path matters.
            // The program has it in its own folder. Cargo puts tests up to four folders deeper.
            let library = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.ancestors().skip(1).take(5).map(|d| d.join("onnxruntime.dll")).find(|f| f.exists()))
                .ok_or("onnxruntime.dll is missing next to the program")?;
            ort::init_from(library)
                .map_err(|e| e.to_string())?
                .with_name("lingua")
                .with_telemetry(false)
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(failed)
}

/// Position of the largest value.
pub fn largest(values: &[f32]) -> usize {
    let mut best = (0, f32::MIN);
    for (i, v) in values.iter().enumerate() {
        if *v > best.1 {
            best = (i, *v);
        }
    }
    best.0
}
