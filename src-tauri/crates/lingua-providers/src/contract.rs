//! What the engine expects from a provider. Everything behind these traits can
//! be exchanged without touching the engine or the interface.

use async_trait::async_trait;
use lingua_types::{
    AppResult, Capabilities, GlossaryEntry, LanguageGuess, TranslationStyle, Voice, VoiceTuning, Word,
};
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// One line of dialogue to transcribe.
#[derive(Debug, Clone)]
pub struct RecognitionRequest {
    /// 16 kHz mono, -1 to 1.
    pub samples: Arc<[f32]>,
    /// LINGUA language code, or `None` to detect it.
    pub language: Option<String>,
    /// Text of the previous lines. Helps with names and running sentences.
    pub prompt: Option<String>,
    /// Ask for word times if the service has them.
    pub words: bool,
    /// The line is still being spoken. Speed matters more than polish.
    pub preview: bool,
}

/// An empty text means that nobody spoke.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recognition {
    pub text: String,
    pub language: Option<LanguageGuess>,
    /// Times count from the start of the request audio.
    pub words: Vec<Word>,
}

/// Speech to text.
#[async_trait]
pub trait SpeechRecognizer: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    /// Loads models or checks the setup, so that the first line is not slow.
    async fn prepare(&self) -> AppResult<()> {
        Ok(())
    }

    async fn transcribe(&self, request: RecognitionRequest, cancel: &CancellationToken) -> AppResult<Recognition>;

    /// Frees memory. The next call to `prepare` or `transcribe` loads again.
    async fn release(&self) {}
}

/// Tells speech from everything else, frame by frame.
pub trait VoiceDetector: Send {
    /// `frame` has [`lingua_audio::dsp::FRAME_LEN`] samples of 16 kHz mono audio.
    fn is_speech(&mut self, frame: &[f32]) -> bool;

    /// Forgets the past, for example after a gap in the audio.
    fn reset(&mut self);
}

/// Computes voice prints. Two prints of one person are similar, see
/// `lingua_engine::speakers`.
#[async_trait]
pub trait SpeakerIdentifier: Send + Sync {
    async fn prepare(&self) -> AppResult<()> {
        Ok(())
    }

    /// `samples` is 16 kHz mono. `None` when the line is too short to tell.
    async fn voice_print(&self, samples: Arc<[f32]>) -> AppResult<Option<Vec<f32>>>;

    async fn release(&self) {}
}

/// An earlier line of the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextLine {
    pub speaker: Option<String>,
    pub original: String,
    pub translation: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TranslationRequest {
    pub text: String,
    /// LINGUA language code. `None` when the recogniser could not tell.
    pub source_language: Option<String>,
    pub target_language: String,
    pub style: TranslationStyle,
    /// Name of the person speaking, when known.
    pub speaker: Option<String>,
    /// Oldest line first.
    pub context: Vec<ContextLine>,
    /// Only entries whose term occurs in `text` or `context`.
    pub glossary: Vec<GlossaryEntry>,
}

/// Text to text.
#[async_trait]
pub trait Translator: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    async fn prepare(&self) -> AppResult<()> {
        Ok(())
    }

    /// Returns only the translation, without quotes, notes or speaker names.
    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String>;

    async fn release(&self) {}
}

#[derive(Debug, Clone)]
pub struct SpeechRequest {
    pub text: String,
    /// LINGUA language code of `text`.
    pub language: String,
    pub voice_id: String,
    pub tuning: VoiceTuning,
}

/// Mono audio that arrives while it is generated. The stream is complete when
/// the channel closes. An `Err` item ends it early. Dropping the receiver stops
/// the generation.
pub struct SpeechStream {
    pub rate: u32,
    pub chunks: mpsc::Receiver<AppResult<Vec<f32>>>,
}

impl SpeechStream {
    /// Chunks that may wait between generation and playback.
    pub const CAPACITY: usize = 64;

    /// Wraps audio that is already complete.
    pub fn complete(samples: Vec<f32>, rate: u32) -> Self {
        let (tx, chunks) = mpsc::channel(1);
        let _ = tx.try_send(Ok(samples));
        Self { rate, chunks }
    }

    /// Waits for the whole line.
    pub async fn collect(mut self) -> AppResult<(Vec<f32>, u32)> {
        let mut all = vec![];
        while let Some(chunk) = self.chunks.recv().await {
            all.extend(chunk?);
        }
        Ok((all, self.rate))
    }
}

/// Text to speech.
#[async_trait]
pub trait SpeechSynthesizer: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    async fn voices(&self) -> AppResult<Vec<Voice>>;

    /// Loads a voice, so that the first line is not slow.
    async fn prepare(&self, _voice_id: &str) -> AppResult<()> {
        Ok(())
    }

    /// Returns as soon as the first audio exists, or the request failed.
    /// Volume is applied during playback and is not the job of the provider.
    async fn synthesize(&self, request: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream>;

    async fn release(&self) {}
}
