//! What the engine expects from a provider. Everything behind these traits can
//! be exchanged without touching the engine or the interface.

use crate::http::{Http, missing_key};
use async_trait::async_trait;
use lingua_types::{
    AppError, AppResult, Capabilities, Connection, ErrorCode, GlossaryEntry, LanguageGuess, ModelOption,
    ProviderDescriptor, Secret, ServiceKind, TranslationStyle, Voice, VoiceTuning, Word,
};
use reqwest::header::HeaderValue;
use std::sync::Arc;
use std::time::Duration;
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
    /// Ask for word times if the service has them. They may also come unasked, where they cost nothing.
    pub words: bool,
    /// The line is still being spoken. Speed matters more than polish.
    pub preview: bool,
    /// Words that a live recogniser has already written for this sound. The model checks them instead
    /// of writing from the beginning. Wrong words cost time, but they never get into the text.
    pub draft: Option<String>,
    /// The line before, when this one goes on from it. A model that can listen to both understands this
    /// one better. Only the text of this one is wanted.
    pub before: Option<Said>,
}

/// A line that was recognised.
#[derive(Debug, Clone)]
pub struct Said {
    /// 16 kHz mono, -1 to 1.
    pub samples: Arc<[f32]>,
    pub text: String,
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

    /// Frees what only other recognisers of the same provider need. Call this when they get no more lines,
    /// because with the next one they would load it again.
    async fn free_others(&self) {}

    async fn transcribe(&self, request: RecognitionRequest, cancel: &CancellationToken) -> AppResult<Recognition>;

    /// Writes along while somebody speaks. An error means that nothing can be recognised. Whoever only
    /// misses a draft answers [`Listening::WithoutDraft`].
    async fn listen(&self) -> AppResult<Listening> {
        Ok(Listening::WholeLines)
    }

    /// Frees memory. The next call to `prepare` or `transcribe` loads again.
    async fn release(&self) {}
}

/// The answer to [`SpeechRecognizer::listen`].
pub enum Listening {
    /// The service needs the whole line first.
    WholeLines,
    Live(Live),
    /// There should be a draft, but it cannot be written for this reason. The finished lines do not need it.
    WithoutDraft(AppError),
}

/// A recogniser that writes along.
pub struct Live {
    pub writer: Box<dyn LiveRecognizer>,
    /// The text is only for the eyes while somebody speaks. [`SpeechRecognizer::transcribe`]
    /// understands more and writes the finished line.
    pub is_draft: bool,
}

/// Takes the sound as it comes. The calls block while the model works.
pub trait LiveRecognizer: Send {
    /// Somebody starts to speak. `written` and its times count from here. `language` is the spoken
    /// one, when it is known. `silence` is the time since the last sound, `None` for the first one.
    fn begin(&mut self, language: Option<&str>, silence: Option<Duration>);

    /// The next sound, 16 kHz mono and of any length.
    fn hear(&mut self, samples: &[f32]) -> AppResult<()>;

    /// Writes the last words, which a model holds back until it knows what follows them.
    fn finish(&mut self) -> AppResult<()>;

    /// Everything that was written since `begin`. New text comes at the end, the rest stays as it is.
    fn written(&self) -> &[Token];

    /// The language, when the model can tell.
    fn language(&self) -> Option<LanguageGuess> {
        None
    }
}

/// A piece of text as a model writes it: a word or a part of one, with the space before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    /// When it was said, counted from [`LiveRecognizer::begin`].
    pub at_ms: i64,
}

/// Tells speech from everything else, frame by frame.
pub trait VoiceDetector: Send {
    /// `frame` has [`lingua_audio::dsp::FRAME_LEN`] samples of 16 kHz mono audio.
    fn is_speech(&mut self, frame: &[f32]) -> bool;

    /// How sure it was that somebody spoke in the last frame, from 0 to 1.
    fn certainty(&self) -> f32;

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

/// What a line sounds like. The numbers are log odds, so those of several witnesses can be added up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Impression {
    /// Above 0 when it is likely that somebody speaks. Singing is no speech.
    pub speech: f32,
    /// Above 0 when the voice is rather that of a man, below 0 when it is rather that of a woman or a child.
    pub man: f32,
}

/// Natural logarithm of the odds of something that has this probability, 0 for one half. The limits keep
/// a single number from weighing more than all others together.
pub fn log_odds(probability: f32) -> f32 {
    let p = probability.clamp(1e-5, 1.0 - 1e-5);
    (p / (1.0 - p)).ln()
}

/// Judges a whole line by its sound alone, without its words.
#[async_trait]
pub trait SoundJudge: Send + Sync {
    async fn prepare(&self) -> AppResult<()> {
        Ok(())
    }

    /// `samples` is 16 kHz mono.
    async fn judge(&self, samples: Arc<[f32]>) -> AppResult<Impression>;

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

/// Receives a translation as far as it is known.
pub type ShowDraft = Arc<dyn Fn(&str) + Send + Sync>;

/// Text to text.
#[async_trait]
pub trait Translator: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    async fn prepare(&self) -> AppResult<()> {
        Ok(())
    }

    /// Whether [`Self::translate`] would use the quick translation of this computer, which has
    /// already been shown while the line was spoken. Then the last draft is the translation.
    fn accepts_drafts(&self, _request: &TranslationRequest) -> bool {
        false
    }

    /// Returns only the translation, without quotes, notes or speaker names.
    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String>;

    /// The same, and `show` gets the translation as far as it is known while it is
    /// written. Services that answer in one piece never call it.
    async fn translate_live(
        &self,
        request: &TranslationRequest,
        cancel: &CancellationToken,
        _show: ShowDraft,
    ) -> AppResult<String> {
        self.translate(request, cancel).await
    }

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

/// A configured account or server, ready for use.
#[derive(Clone)]
pub struct ConnectionConfig {
    pub connection: Connection,
    pub key: Option<Secret>,
    /// Shared by all connections, see [`crate::http::shared_client`].
    pub client: reqwest::Client,
}

impl ConnectionConfig {
    /// HTTP access with the timeout and the retry policy of the connection.
    pub fn http(&self) -> Http {
        let c = &self.connection;
        Http::new(self.client.clone(), c.name.clone(), c.timeout_ms, c.max_retries)
    }

    /// The key, or the error that asks the user for one.
    pub fn require_key(&self) -> AppResult<&Secret> {
        self.key.as_ref().filter(|k| !k.is_empty()).ok_or_else(|| missing_key(&self.connection.name))
    }

    /// The key as a header value that debug output never shows. `scheme` stands before
    /// the key, for example "Bearer ".
    pub fn key_header(&self, scheme: &str) -> AppResult<HeaderValue> {
        let text = format!("{scheme}{}", self.require_key()?.expose());
        let mut value = HeaderValue::try_from(text).map_err(|_| {
            let message = format!("The API key of {} contains characters that no key has.", self.connection.name);
            AppError::new(ErrorCode::InvalidApiKey, message).with_hint("Copy the key again and paste only the key.")
        })?;
        value.set_sensitive(true);
        Ok(value)
    }

    /// Address of the server without a slash at the end.
    pub fn endpoint(&self, default: &str) -> String {
        let custom = self.connection.endpoint.as_deref().map(str::trim).filter(|e| !e.is_empty());
        custom.unwrap_or(default).trim_end_matches('/').to_owned()
    }

    /// The requested model, else the one chosen on the connection, else `default`.
    pub fn model(&self, service: ServiceKind, requested: Option<&str>, default: &str) -> String {
        requested.or(self.connection.models.get(service)).filter(|m| !m.is_empty()).unwrap_or(default).to_owned()
    }
}

/// One kind of provider. Implementations hold no state: everything that belongs
/// to an account is in the [`ConnectionConfig`].
#[async_trait]
pub trait Provider: Send + Sync {
    fn descriptor(&self) -> ProviderDescriptor;

    /// Creates the service without any network access. `model` overrides the connection.
    fn recognizer(&self, _config: &ConnectionConfig, _model: Option<&str>) -> AppResult<Arc<dyn SpeechRecognizer>> {
        Err(self.not_offered("recognise speech"))
    }

    fn translator(&self, _config: &ConnectionConfig, _model: Option<&str>) -> AppResult<Arc<dyn Translator>> {
        Err(self.not_offered("translate"))
    }

    fn synthesizer(&self, _config: &ConnectionConfig, _model: Option<&str>) -> AppResult<Arc<dyn SpeechSynthesizer>> {
        Err(self.not_offered("speak"))
    }

    /// Proves that the connection works, with the cheapest request there is.
    /// Returns a sentence for the user, for example "Connected. 12 voices available."
    async fn test(&self, config: &ConnectionConfig, cancel: &CancellationToken) -> AppResult<String>;

    /// Models the account can use for a service. By default the ones from the descriptor.
    async fn models(
        &self,
        _config: &ConnectionConfig,
        service: ServiceKind,
        _cancel: &CancellationToken,
    ) -> AppResult<Vec<ModelOption>> {
        let services = self.descriptor().services;
        Ok(services.into_iter().find(|s| s.service == service).map(|s| s.models).unwrap_or_default())
    }

    #[doc(hidden)]
    fn not_offered(&self, job: &str) -> AppError {
        AppError::new(ErrorCode::UnsupportedFeature, format!("{} cannot {job}.", self.descriptor().name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::shared_client;
    use lingua_types::{ConnectionStatus, ProviderKind, ServiceModels};

    fn config(endpoint: Option<&str>, key: Option<&str>, speech: Option<&str>) -> ConnectionConfig {
        ConnectionConfig {
            connection: Connection {
                id: "c".into(),
                kind: ProviderKind::OpenAi,
                name: "My server".into(),
                endpoint: endpoint.map(Into::into),
                region: None,
                timeout_ms: 5_000,
                max_retries: 0,
                models: ServiceModels { speech: speech.map(Into::into), ..Default::default() },
                has_key: key.is_some(),
                builtin: false,
                status: ConnectionStatus::Unknown,
                status_message: None,
                checked_at: None,
            },
            key: key.map(Secret::new),
            client: shared_client().unwrap(),
        }
    }

    #[test]
    fn a_connection_falls_back_to_defaults() {
        let plain = config(None, None, None);
        assert_eq!(plain.endpoint("https://api.example.com/v1/"), "https://api.example.com/v1");
        assert_eq!(plain.model(ServiceKind::Speech, None, "standard"), "standard");
        assert_eq!(plain.require_key().unwrap_err().code, ErrorCode::MissingApiKey);

        let custom = config(Some(" http://localhost:8000/ "), Some("k"), Some("mine"));
        assert_eq!(custom.endpoint("https://api.example.com/v1"), "http://localhost:8000");
        assert_eq!(custom.model(ServiceKind::Speech, None, "standard"), "mine");
        assert_eq!(custom.model(ServiceKind::Speech, Some("other"), "standard"), "other");
        assert_eq!(custom.model(ServiceKind::Translation, None, "standard"), "standard");
        assert_eq!(custom.require_key().unwrap().expose(), "k");
    }

    #[test]
    fn a_damaged_key_is_reported_without_showing_it() {
        let header = |key| config(None, Some(key), None).key_header("Bearer ");
        let good = header("test-key").unwrap();
        assert_eq!(good, "Bearer test-key");
        assert!(!format!("{good:?}").contains("test-key"));
        for damaged in ["first\nsecond", "first\u{200b}second", "first…"] {
            let error = header(damaged).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidApiKey);
            assert!(!format!("{error:?}").contains("first"));
        }
        assert_eq!(header("").unwrap_err().code, ErrorCode::MissingApiKey);
    }
}
