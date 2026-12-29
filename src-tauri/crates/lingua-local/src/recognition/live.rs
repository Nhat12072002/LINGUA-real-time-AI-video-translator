//! Keeps the model that writes along, and lets it write for one session after the other.

use super::nemotron::{self, Memory, Nemotron, Written};
use crate::onnx::{Result, failed, hurry};
use lingua_providers::{LiveRecognizer, Token};
use lingua_types::{AppError, AppResult, ErrorCode, LanguageGuess};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// What was said before so long a silence does not help to understand what comes.
const FORGET_AFTER: Duration = Duration::from_secs(2);

/// Shows the words of a line until it is finished. Loads on first use or in `prepare`, frees its
/// memory in `release`.
pub struct LiveModel {
    load: Arc<Load>,
    slot: Slot,
}

type Load = dyn Fn() -> Result<Nemotron> + Send + Sync;
type Slot = Arc<Mutex<Option<Nemotron>>>;

fn lock(slot: &Slot) -> MutexGuard<'_, Option<Nemotron>> {
    slot.lock().unwrap_or_else(|e| e.into_inner())
}

impl LiveModel {
    pub const ID: &'static str = "nemotron-streaming-0.6b";

    /// `folder` holds the files of the model.
    pub fn new(folder: PathBuf, threads: usize) -> Self {
        Self::with_loader(move || {
            let mut model = Nemotron::load(&folder, threads)?;
            // The first steps are slow because memory is reserved.
            let mut memory = model.start(None)?;
            model.finish(&mut memory, &mut vec![])?;
            Ok(model)
        })
    }

    pub(super) fn with_loader(load: impl Fn() -> Result<Nemotron> + Send + Sync + 'static) -> Self {
        Self { load: Arc::new(load), slot: Slot::default() }
    }

    /// True when it writes this language. `None` stands for a language that is not known yet.
    pub fn supports(language: Option<&str>) -> bool {
        language.is_none_or(nemotron::supports)
    }

    pub async fn prepare(&self) -> AppResult<()> {
        let (slot, load) = (self.slot.clone(), self.load.clone());
        let job = move || {
            let mut slot = lock(&slot);
            if slot.is_none() {
                let started = Instant::now();
                *slot = Some(load()?);
                tracing::info!(took_ms = started.elapsed().as_millis() as u64, "loaded the model that writes along");
            }
            Result::Ok(())
        };
        // For the user, a model that crashes is as broken as one that cannot be read.
        let loaded = tokio::task::spawn_blocking(job).await.unwrap_or_else(|error| Err(failed(error)));
        loaded.map_err(|failure| {
            tracing::error!(reason = failure.0, "the model that writes along could not be loaded");
            AppError::new(ErrorCode::ModelLoadFailed, "The model for instant text could not be loaded.").with_hint(
                "Close other programs to free memory. If that does not help, delete the model in Settings, \
                 under Advanced, and download it again.",
            )
        })
    }

    pub async fn listen(&self) -> AppResult<Box<dyn LiveRecognizer>> {
        self.prepare().await?;
        Ok(Box::new(Writer { model: self.slot.clone(), memory: None, language: None, line: Line::default() }))
    }

    /// Whoever still writes gets no more words.
    pub async fn release(&self) {
        let slot = self.slot.clone();
        let _ = tokio::task::spawn_blocking(move || *lock(&slot) = None).await;
    }
}

/// Writes along for one session.
struct Writer {
    model: Slot,
    /// `None` when the model does not know the language.
    memory: Option<Memory>,
    /// The language that the memory was made for.
    language: Option<String>,
    line: Line,
}

/// The text since `begin`.
#[derive(Default)]
struct Line {
    began_ms: i64,
    written: Vec<Token>,
    language: Option<&'static str>,
}

impl Writer {
    fn work(&mut self, job: impl FnOnce(&mut Nemotron, &mut Memory, &mut Vec<Written>) -> Result<()>) -> AppResult<()> {
        let Some(memory) = &mut self.memory else { return Ok(()) };
        let mut news = vec![];
        let result = match &mut *lock(&self.model) {
            Some(model) => job(model, memory, &mut news),
            None => Ok(()),
        };
        for new in news {
            match new {
                // The end of something that nobody wanted to know.
                Written::Text { at_ms, .. } if at_ms < self.line.began_ms => {}
                Written::Text { text, at_ms } => {
                    self.line.written.push(Token { text, at_ms: at_ms - self.line.began_ms });
                }
                Written::Language(code) => self.line.language = Some(code),
            }
        }
        result.map_err(|failure| {
            // What the model remembers may be half done.
            self.memory = None;
            tracing::error!(reason = failure.0, "the model that writes along failed");
            AppError::new(ErrorCode::ProviderFailed, "The model for instant text could not process the audio.")
        })
    }
}

impl LiveRecognizer for Writer {
    fn begin(&mut self, language: Option<&str>, silence: Option<Duration>) {
        // This thread works along with those of the model.
        hurry();
        // The model understands more when it remembers the lines before.
        let goes_on = self.language.as_deref() == language && silence.is_some_and(|s| s < FORGET_AFTER);
        if !goes_on {
            self.memory = None;
        }
        if self.memory.is_none() && LiveModel::supports(language) {
            self.language = language.map(Into::into);
            let started = lock(&self.model).as_mut().map(|model| model.start(language)).transpose();
            self.memory = started.unwrap_or_else(|failure| {
                tracing::error!(reason = failure.0, "the model that writes along could not start");
                None
            });
        }
        self.line = Line { began_ms: self.memory.as_ref().map_or(0, Memory::now_ms), ..Line::default() };
    }

    fn hear(&mut self, samples: &[f32]) -> AppResult<()> {
        self.work(|model, memory, news| model.hear(memory, samples, news))
    }

    fn finish(&mut self) -> AppResult<()> {
        self.work(|model, memory, news| model.finish(memory, news))
    }

    fn written(&self) -> &[Token] {
        &self.line.written
    }

    fn language(&self) -> Option<LanguageGuess> {
        self.line.language.map(|code| LanguageGuess { code: code.into(), confidence: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_model_that_cannot_be_loaded_says_what_helps() {
        let broken: [fn() -> Result<Nemotron>; 2] = [|| Err(failed("no memory")), || panic!("a damaged file")];
        for load in broken {
            let error = LiveModel::with_loader(load).listen().await.err().unwrap();
            assert_eq!(error.code, ErrorCode::ModelLoadFailed);
            assert_eq!(error.message, "The model for instant text could not be loaded.");
            assert!(error.hint.unwrap().starts_with("Close other programs to free memory."));
        }
    }
}
