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
pub struct Graph {
    pub threads: usize,
}

impl Graph {
    pub fn open(&self, file: &Path) -> Result<Session> {
        Ok(self.builder()?.commit_from_file(file)?)
    }

    /// For small models that are part of the program.
    pub fn open_bytes(&self, model: &[u8]) -> Result<Session> {
        Ok(self.builder()?.commit_from_memory(model)?)
    }

    fn builder(&self) -> Result<SessionBuilder> {
        Ok(Session::builder(environment()?)?
            .with_intra_threads(self.threads)?
            .with_inter_threads(1)?
            // Waiting threads must not burn CPU time that the video needs.
            .with_intra_op_spinning(false)?)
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
