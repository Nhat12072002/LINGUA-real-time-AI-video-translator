//! ElevenLabs: voices with streamed audio, and the Scribe recogniser.

use crate::cloud_voice::{is_speakable, safe_endpoint, stream_pcm};
use crate::contract::{
    ConnectionConfig, Provider, Recognition, RecognitionRequest, SpeechRecognizer, SpeechRequest, SpeechStream,
    SpeechSynthesizer,
};
use crate::http::Http;
use async_trait::async_trait;
use lingua_types::{
    AppError, AppResult, Capabilities, ErrorCode, Gender, LANGUAGES, LanguageGuess, ModelOption, ProviderDescriptor,
    ProviderKind, ServiceDescriptor, ServiceKind, Voice, VoiceTuning, Word, find_language, normalize_language,
};
use reqwest::header::HeaderValue;
use reqwest::multipart::{Form, Part};
use reqwest::{Method, RequestBuilder, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const NAME: &str = "ElevenLabs";
const ENDPOINT: &str = "https://api.elevenlabs.io";
const DEFAULT_RECOGNITION: &str = "scribe_v3";
/// 24 kHz is the best PCM rate that needs no expensive plan.
const PCM_RATE: u32 = 24_000;
/// Native speed that the service documents. LINGUA adds the rest itself.
const SPEED: RangeInclusive<f32> = 0.7..=1.2;
/// Amounts offered for the style setting, which is a number and not a name.
const STYLE_AMOUNTS: [&str; 4] = ["25%", "50%", "75%", "100%"];
/// Recognition refuses shorter recordings, and nobody says a word in this time.
const MIN_SAMPLES: usize = 1_600;
/// A well-formed id that no voice has. The server checks the format before the key.
const NO_VOICE: &str = "00000000000000000000";

struct SpeechModel {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    /// `None` when the model speaks every language of LINGUA.
    languages: Option<&'static [&'static str]>,
    language_code: bool,
    speed: bool,
    style: bool,
}

const MULTILINGUAL_V2: &[&str] = &[
    "en", "zh-Hans", "zh-Hant", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar", "hi", "id", "ms", "nl", "pl",
    "tr", "uk", "cs", "sv", "da", "fi", "el", "ro", "bg", "sk", "hr", "ta", "tl",
];
const FLASH_V2_5: &[&str] = &[
    "vi", "en", "zh-Hans", "zh-Hant", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar", "hi", "id", "ms", "nl",
    "pl", "tr", "uk", "cs", "sv", "da", "fi", "no", "el", "hu", "ro", "bg", "sk", "hr", "ta", "tl",
];

/// The first one is the default.
const SPEECH_MODELS: &[SpeechModel] = &[
    SpeechModel {
        id: "eleven_flash_v2_5",
        name: "Flash v2.5",
        description: "Fast and inexpensive, best for live dubbing. 32 languages with Vietnamese, but without Thai.",
        languages: Some(FLASH_V2_5),
        language_code: true,
        speed: true,
        style: false,
    },
    SpeechModel {
        id: "eleven_v4",
        name: "Eleven v4",
        description: "The most expressive voices. Built for quality, not for the shortest delay. More than 90 languages.",
        languages: None,
        language_code: true,
        speed: false,
        style: false,
    },
    SpeechModel {
        id: "eleven_multilingual_v2",
        name: "Multilingual v2",
        description: "Calm and even voices, slower to start. 29 languages, without Vietnamese.",
        languages: Some(MULTILINGUAL_V2),
        language_code: false,
        speed: true,
        style: true,
    },
];

impl SpeechModel {
    fn speaks(&self, language: &str) -> bool {
        self.languages.is_none_or(|known| known.contains(&language))
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            streaming: true,
            speed: self.speed,
            stability: true,
            similarity: true,
            speaking_style: self.style,
            // Voices that were cloned in the account are part of the list.
            voice_cloning: true,
            ..Default::default()
        }
    }

    fn voice_settings(&self, tuning: &VoiceTuning) -> Value {
        let mut settings = json!({
            "stability": tuning.stability.clamp(0.0, 1.0),
            "similarity_boost": tuning.similarity.clamp(0.0, 1.0),
        });
        if self.speed {
            settings["speed"] = json!(tuning.speed.clamp(*SPEED.start(), *SPEED.end()));
        }
        if let Some(amount) = tuning.style.as_deref().and_then(style_amount).filter(|_| self.style) {
            settings["style"] = json!(amount);
        }
        settings
    }
}

/// Reads "50%" as 0.5. Styles of other providers mean nothing here.
fn style_amount(style: &str) -> Option<f32> {
    let percent: f32 = style.trim().strip_suffix('%')?.trim().parse().ok()?;
    (0.0..=100.0).contains(&percent).then_some(percent / 100.0)
}

/// The code ElevenLabs uses for a LINGUA language.
fn service_code(language: &str) -> &str {
    match language {
        "zh-Hans" | "zh-Hant" => "zh",
        "tl" => "fil",
        other => other,
    }
}

/// Scribe reports three-letter codes. Those equal to the LINGUA code are left out.
const THREE_LETTERS: &[(&str, &str)] = &[
    ("vie", "vi"),
    ("eng", "en"),
    ("zho", "zh-Hans"),
    ("jpn", "ja"),
    ("kor", "ko"),
    ("tha", "th"),
    ("fra", "fr"),
    ("deu", "de"),
    ("spa", "es"),
    ("por", "pt"),
    ("ita", "it"),
    ("rus", "ru"),
    ("ara", "ar"),
    ("hin", "hi"),
    ("ind", "id"),
    ("msa", "ms"),
    ("nld", "nl"),
    ("pol", "pl"),
    ("tur", "tr"),
    ("ukr", "uk"),
    ("ces", "cs"),
    ("swe", "sv"),
    ("dan", "da"),
    ("fin", "fi"),
    ("nor", "no"),
    ("ell", "el"),
    ("hun", "hu"),
    ("ron", "ro"),
    ("bul", "bg"),
    ("slk", "sk"),
    ("hrv", "hr"),
    ("srp", "sr"),
    ("lit", "lt"),
    ("lav", "lv"),
    ("est", "et"),
    ("slv", "sl"),
    ("heb", "he"),
    ("fas", "fa"),
    ("urd", "ur"),
    ("ben", "bn"),
    ("tam", "ta"),
    ("tel", "te"),
    ("khm", "km"),
    ("lao", "lo"),
    ("mya", "my"),
];

fn lingua_code(reported: &str) -> Option<&'static str> {
    let three = THREE_LETTERS.iter().find(|(code, _)| code.eq_ignore_ascii_case(reported.trim()));
    three.map(|(_, code)| *code).or_else(|| normalize_language(reported))
}

/// What a key can be allowed to do, by the names of the ElevenLabs website.
mod permission {
    pub const SPEAK: &str = "Text to Speech";
    pub const RECOGNIZE: &str = "Speech to Text";
    pub const VOICES: &str = "Voices (read)";
}

/// Authorised requests to one account.
#[derive(Clone)]
struct Api {
    http: Http,
    endpoint: String,
    key: HeaderValue,
}

impl Api {
    fn new(config: &ConnectionConfig) -> AppResult<Self> {
        // The version belongs to the paths, but people copy it from the documentation.
        let endpoint = safe_endpoint(config, ENDPOINT)?;
        let endpoint = endpoint.as_str().trim_end_matches('/').trim_end_matches("/v1").to_owned();
        Ok(Self { http: config.http(), endpoint, key: config.key_header("")? })
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        permission: &str,
        cancel: &CancellationToken,
        build: impl Fn(RequestBuilder) -> RequestBuilder,
    ) -> AppResult<Response> {
        let url = format!("{}{path}", self.endpoint);
        let http = self.http.clone().with_key_advice(format!(
            "Check the key. If it is restricted, it needs the permission {permission}. You can change that on the API Keys page of ElevenLabs."
        ));
        http.send(method, &url, cancel, |r| build(r.header("xi-api-key", self.key.clone()))).await
    }

    async fn voice_page(&self, size: u32, after: Option<&str>, cancel: &CancellationToken) -> AppResult<VoicePage> {
        // The total is slow to compute, and only the connection test shows it.
        let count = if size == 1 { "true" } else { "false" };
        let response = self
            .send(Method::GET, "/v2/voices", permission::VOICES, cancel, |r| {
                let r = r.query(&[("page_size", size.to_string().as_str()), ("include_total_count", count)]);
                if let Some(token) = after { r.query(&[("next_page_token", token)]) } else { r }
            })
            .await?;
        self.http.json(response, cancel).await
    }

    async fn speech(&self, voice_id: &str, body: &Value, cancel: &CancellationToken) -> AppResult<Response> {
        self.send(Method::POST, &format!("/v1/text-to-speech/{voice_id}/stream"), permission::SPEAK, cancel, |r| {
            r.query(&[("output_format", format!("pcm_{PCM_RATE}"))]).json(body)
        })
        .await
    }

    async fn transcript(&self, form: impl Fn() -> Form, cancel: &CancellationToken) -> AppResult<Response> {
        self.send(Method::POST, "/v1/speech-to-text", permission::RECOGNIZE, cancel, |r| r.multipart(form())).await
    }

    /// Asks for a voice that does not exist. It costs nothing, and the answer
    /// differs between "not allowed" and "no such voice".
    async fn may_speak(&self, cancel: &CancellationToken) -> AppResult<bool> {
        let body = json!({ "text": "Test", "model_id": SPEECH_MODELS[0].id });
        accepted(self.speech(NO_VOICE, &body, cancel).await)
    }

    /// Sends no recording, which costs nothing either.
    async fn may_recognize(&self, cancel: &CancellationToken) -> AppResult<bool> {
        accepted(self.transcript(|| Form::new().text("model_id", DEFAULT_RECOGNITION), cancel).await)
    }
}

/// True when the server accepted the key and only disliked the request, false when the key
/// is not allowed to do this.
fn accepted<T>(answer: AppResult<T>) -> AppResult<bool> {
    match answer {
        Ok(_) => Ok(true),
        Err(e) if lacks_permission(&e) => Ok(false),
        Err(e) if e.code == ErrorCode::NotFound => Ok(true),
        Err(e) if e.code == ErrorCode::ProviderFailed && !e.retryable => Ok(true),
        Err(e) => Err(e),
    }
}

/// ElevenLabs refuses a key for many reasons, for example a blocked account. Its own code,
/// which the hint repeats, tells whether the key is only restricted.
fn lacks_permission(error: &AppError) -> bool {
    error.code == ErrorCode::InvalidApiKey && error.hint.as_ref().is_some_and(|h| h.contains("missing_permissions"))
}

#[derive(Deserialize)]
struct VoicePage {
    voices: Vec<ListedVoice>,
    #[serde(default)]
    has_more: bool,
    next_page_token: Option<String>,
    total_count: Option<u64>,
}

#[derive(Deserialize)]
struct ListedVoice {
    voice_id: String,
    name: String,
    category: Option<String>,
    description: Option<String>,
    labels: Option<HashMap<String, Value>>,
    verified_languages: Option<Vec<VerifiedLanguage>>,
}

#[derive(Deserialize)]
struct VerifiedLanguage {
    language: String,
}

impl ListedVoice {
    fn label(&self, name: &str) -> Option<&str> {
        self.labels.as_ref()?.get(name)?.as_str().map(str::trim).filter(|v| !v.is_empty())
    }

    fn describe(self, connection_id: &str, model: &SpeechModel) -> Voice {
        Voice {
            connection_id: connection_id.to_owned(),
            languages: self.languages(model),
            accent: self.label("accent").map(capitalized),
            gender: match self.label("gender").map(str::to_lowercase).as_deref() {
                Some("male") => Gender::Male,
                Some("female") => Gender::Female,
                Some("neutral" | "non-binary") => Gender::Neutral,
                _ => Gender::Unknown,
            },
            age: self.label("age").map(|a| a.to_lowercase().replace(['_', ' '], "-")),
            tags: self.tags(),
            styles: if model.style { STYLE_AMOUNTS.map(Into::into).to_vec() } else { vec![] },
            voice_id: self.voice_id,
            name: self.name.trim().to_owned(),
            provider_name: NAME.into(),
            description: self.description.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty()),
            installed: true,
            model_id: None,
            license: None,
            favorite: false,
        }
    }

    /// Every voice speaks every language of the model. The ones it was made or
    /// checked for come first.
    fn languages(&self, model: &SpeechModel) -> Vec<String> {
        let verified = self.verified_languages.iter().flatten().map(|v| v.language.as_str());
        let best = self.label("language").into_iter().chain(verified).filter_map(lingua_code);
        let mut languages: Vec<String> = vec![];
        for code in best.chain(LANGUAGES.iter().map(|l| l.code)) {
            if model.speaks(code) && !languages.iter().any(|l| l == code) {
                languages.push(code.to_owned());
            }
        }
        languages
    }

    fn tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = vec![];
        for label in ["descriptive", "description", "use_case", "use case"].iter().filter_map(|l| self.label(l)) {
            for word in label.split(',') {
                let word = word.trim().to_lowercase().replace('_', " ");
                let tag = match word.as_str() {
                    "narrative story" | "narration" | "narrative" | "audiobook" | "audiobooks" => "narrator",
                    "conversation" => "conversational",
                    "characters animation" | "characters" => "character",
                    "informative educational" => "educational",
                    "entertainment tv" => "entertainment",
                    other => other,
                };
                // Owners of cloned voices write free text into these labels.
                if (1..=24).contains(&tag.chars().count()) && !tags.iter().any(|t| t == tag) {
                    tags.push(tag.to_owned());
                }
            }
        }
        if self.category.as_deref() == Some("cloned") {
            tags.push("cloned".into());
        }
        tags
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

struct Speaker {
    api: Api,
    connection_id: String,
    model: &'static SpeechModel,
}

#[async_trait]
impl SpeechSynthesizer for Speaker {
    fn capabilities(&self) -> Capabilities {
        self.model.capabilities()
    }

    async fn voices(&self) -> AppResult<Vec<Voice>> {
        let cancel = CancellationToken::new();
        let (mut voices, mut known, mut after) = (vec![], HashSet::new(), None);
        loop {
            let page = self.api.voice_page(100, after.as_deref(), &cancel).await?;
            for voice in page.voices {
                if known.insert(voice.voice_id.clone()) {
                    voices.push(voice.describe(&self.connection_id, self.model));
                }
            }
            // A token that repeats would never end.
            match page.next_page_token.filter(|t| page.has_more && after.as_ref() != Some(t)) {
                Some(token) => after = Some(token),
                None => return Ok(voices),
            }
        }
    }

    async fn synthesize(&self, request: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream> {
        if !is_speakable(&request.text) {
            return Ok(SpeechStream::complete(vec![], PCM_RATE));
        }
        if !self.model.speaks(&request.language) {
            let language = find_language(&request.language).map_or(request.language.as_str(), |l| l.name);
            return Err(AppError::new(
                ErrorCode::UnsupportedLanguage,
                format!("The ElevenLabs model {} does not speak {language}.", self.model.name),
            )
            .with_hint("Choose the model Eleven v4 for this connection."));
        }
        let id = request.voice_id.as_str();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(AppError::new(ErrorCode::InvalidInput, "This is not a voice of ElevenLabs.")
                .with_hint("Choose a voice in the voice library."));
        }

        let mut body = json!({
            "text": request.text,
            "model_id": self.model.id,
            "voice_settings": self.model.voice_settings(&request.tuning),
        });
        if self.model.language_code {
            body["language_code"] = json!(service_code(&request.language));
        }
        let response = self.api.speech(id, &body, cancel).await.map_err(voice_may_be_gone)?;

        let speed = request.tuning.speed;
        let tempo = if self.model.speed { speed / speed.clamp(*SPEED.start(), *SPEED.end()) } else { 1.0 };
        stream_pcm(self.api.http.clone(), response, PCM_RATE, tempo, cancel).await
    }
}

/// The shared HTTP client cannot know that the address contains a voice.
fn voice_may_be_gone(error: AppError) -> AppError {
    match error.code {
        ErrorCode::NotFound => AppError::new(error.code, "ElevenLabs does not know this voice any more.")
            .with_hint("It may have been removed from your account. Choose another voice in the voice library."),
        _ => error,
    }
}

struct Scribe {
    api: Api,
    model: String,
}

#[derive(Deserialize)]
struct Transcript {
    text: String,
    language_code: Option<String>,
    language_probability: Option<f32>,
    #[serde(default)]
    words: Vec<Token>,
}

#[derive(Deserialize)]
struct Token {
    text: String,
    start: Option<f64>,
    end: Option<f64>,
    /// `word`, `spacing` or `audio_event`.
    #[serde(rename = "type")]
    kind: String,
}

impl Transcript {
    fn into_recognition(self) -> Recognition {
        let text = if self.words.iter().any(|t| t.kind == "audio_event") {
            let spoken: String =
                self.words.iter().filter(|t| t.kind != "audio_event").map(|t| t.text.as_str()).collect();
            spoken.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            self.text.trim().to_owned()
        };
        if !is_speakable(&text) {
            return Recognition::default();
        }
        let language = self
            .language_code
            .and_then(|c| lingua_code(&c))
            .map(|code| LanguageGuess { code: code.into(), confidence: self.language_probability });
        let ms = |seconds: f64| (seconds * 1000.0).round() as i64;
        let words = self.words.into_iter().filter(|t| t.kind == "word");
        let words =
            words.filter_map(|t| Some(Word { text: t.text, start_ms: ms(t.start?), end_ms: ms(t.end?) })).collect();
        Recognition { text, language, words }
    }
}

#[async_trait]
impl SpeechRecognizer for Scribe {
    fn capabilities(&self) -> Capabilities {
        recognition_capabilities()
    }

    async fn transcribe(&self, request: RecognitionRequest, cancel: &CancellationToken) -> AppResult<Recognition> {
        if request.samples.len() < MIN_SAMPLES {
            return Ok(Recognition::default());
        }
        let pcm: Vec<u8> =
            request.samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()).collect();
        let form = || {
            let form = Form::new()
                .text("model_id", self.model.clone())
                // Raw samples are answered faster than a file.
                .text("file_format", "pcm_s16le_16")
                .text("tag_audio_events", "false")
                // Always, because only the word list tells sounds from words. So the times cost nothing.
                .text("timestamps_granularity", "word")
                .part("file", Part::bytes(pcm.clone()).file_name("line.pcm"));
            match &request.language {
                Some(language) => form.text("language_code", service_code(language).to_owned()),
                None => form,
            }
        };
        let response = self.api.transcript(form, cancel).await?;
        let transcript: Transcript = self.api.http.json(response, cancel).await?;
        Ok(transcript.into_recognition())
    }
}

fn recognition_capabilities() -> Capabilities {
    Capabilities { language_detection: true, word_timestamps: true, ..Default::default() }
}

/// The `Provider` for an ElevenLabs account.
pub struct ElevenLabs;

#[async_trait]
impl Provider for ElevenLabs {
    fn descriptor(&self) -> ProviderDescriptor {
        let option = |id: &str, name: &str, description: &str| ModelOption {
            id: id.into(),
            name: name.into(),
            description: description.into(),
        };
        ProviderDescriptor {
            kind: ProviderKind::ElevenLabs,
            name: NAME.into(),
            summary: "Very natural voices, including your own cloned voices, and accurate speech recognition. Needs an account; both services use up its credits.".into(),
            services: vec![
                ServiceDescriptor {
                    service: ServiceKind::Speech,
                    capabilities: SPEECH_MODELS[0].capabilities(),
                    models: SPEECH_MODELS.iter().map(|m| option(m.id, m.name, m.description)).collect(),
                    default_model: Some(SPEECH_MODELS[0].id.into()),
                    languages: vec![],
                },
                ServiceDescriptor {
                    service: ServiceKind::Recognition,
                    capabilities: recognition_capabilities(),
                    models: vec![
                        option(DEFAULT_RECOGNITION, "Scribe v3", "The most accurate model. More than 90 languages."),
                        option("scribe_v2", "Scribe v2", "The previous generation. More than 90 languages."),
                    ],
                    default_model: Some(DEFAULT_RECOGNITION.into()),
                    languages: LANGUAGES.iter().map(|l| l.code.into()).collect(),
                },
            ],
            needs_key: true,
            needs_region: false,
            custom_endpoint: true,
            default_endpoint: Some(ENDPOINT.into()),
            key_url: Some("https://elevenlabs.io/app/developers/api-keys".into()),
            is_local: false,
            privacy_note: "The text of each line that the voice reads, and the audio of each line that is recognised, is sent to ElevenLabs.".into(),
        }
    }

    fn recognizer(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn SpeechRecognizer>> {
        let model = config.model(ServiceKind::Recognition, model, DEFAULT_RECOGNITION);
        Ok(Arc::new(Scribe { api: Api::new(config)?, model }))
    }

    fn synthesizer(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn SpeechSynthesizer>> {
        let id = config.model(ServiceKind::Speech, model, SPEECH_MODELS[0].id);
        let model = SPEECH_MODELS.iter().find(|m| m.id == id).ok_or_else(|| {
            AppError::new(ErrorCode::InvalidInput, format!("LINGUA does not know the ElevenLabs voice model {id}."))
                .with_hint("Choose another voice model for this connection.")
        })?;
        Ok(Arc::new(Speaker { api: Api::new(config)?, connection_id: config.connection.id.clone(), model }))
    }

    async fn test(&self, config: &ConnectionConfig, cancel: &CancellationToken) -> AppResult<String> {
        let api = Api::new(config)?;
        let (page, speaks, recognizes) =
            tokio::join!(api.voice_page(1, None, cancel), api.may_speak(cancel), api.may_recognize(cancel));
        let page = match page {
            Ok(page) => Some(page),
            Err(e) if lacks_permission(&e) => None,
            Err(e) => return Err(e),
        };
        let (speaks, recognizes) = (speaks?, recognizes?);

        if !speaks && !recognizes {
            let message = format!("The API key of {} may neither speak nor recognise speech.", config.connection.name);
            return Err(AppError::new(ErrorCode::InvalidApiKey, message).with_hint(format!(
                "Check the key on the API Keys page of ElevenLabs. LINGUA needs the permissions {} and {}, and {} for recognition.",
                permission::SPEAK,
                permission::VOICES,
                permission::RECOGNIZE
            )));
        }

        let mut message = "Connected.".to_owned();
        match page.as_ref().map(|p| p.total_count.unwrap_or(p.voices.len() as u64)) {
            Some(1) => message += " 1 voice available.",
            Some(n) => message += &format!(" {n} voices available."),
            None => {}
        }
        for (allowed, job, permission) in [
            (speaks, "speak", permission::SPEAK),
            (page.is_some(), "list voices", permission::VOICES),
            (recognizes, "recognise speech", permission::RECOGNIZE),
        ] {
            if !allowed {
                message += &format!(" The key may not {job}: it lacks the permission {permission}.");
            }
        }
        Ok(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud_voice::testing::{config, pcm};
    use lingua_types::ServiceModels;
    use wiremock::matchers::{body_json, header, method, path, query_param, query_param_is_missing};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn account(server: &MockServer) -> ConnectionConfig {
        config(ProviderKind::ElevenLabs, &format!("{}/v1/", server.uri()))
    }

    fn line(text: &str, language: &str) -> SpeechRequest {
        SpeechRequest {
            text: text.into(),
            language: language.into(),
            voice_id: "JBFqnCBsd6RMkjVDRZzb".into(),
            tuning: VoiceTuning::default(),
        }
    }

    fn refusal(status: u16, code: &str) -> ResponseTemplate {
        ResponseTemplate::new(status).set_body_json(json!({ "detail": { "status": code, "message": "No." } }))
    }

    async fn synthesize(server: &MockServer, model: &str, request: &SpeechRequest) -> AppResult<Vec<f32>> {
        let speaker = ElevenLabs.synthesizer(&account(server), Some(model))?;
        Ok(speaker.synthesize(request, &CancellationToken::new()).await?.collect().await?.0)
    }

    #[tokio::test]
    async fn speech_is_requested_in_the_documented_form() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/text-to-speech/JBFqnCBsd6RMkjVDRZzb/stream"))
            .and(query_param("output_format", "pcm_24000"))
            .and(header("xi-api-key", "test-key"))
            .and(body_json(json!({
                "text": "Xin chào!",
                "model_id": "eleven_flash_v2_5",
                "language_code": "vi",
                "voice_settings": { "stability": 0.5, "similarity_boost": 0.75, "speed": 1.0 },
            })))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(pcm(&[0, 16_384, -16_384])))
            .expect(1)
            .mount(&server)
            .await;
        let audio = synthesize(&server, "eleven_flash_v2_5", &line("Xin chào!", "vi")).await.unwrap();
        assert_eq!(audio, [0.0, 0.5, -0.5]);
    }

    #[test]
    fn every_model_gets_only_the_settings_it_knows() {
        let tuning = VoiceTuning {
            speed: 2.0,
            stability: -1.0,
            similarity: 7.0,
            style: Some("50%".into()),
            ..Default::default()
        };
        for (id, expected) in [
            ("eleven_flash_v2_5", json!({ "stability": 0.0, "similarity_boost": 1.0, "speed": 1.2_f32 })),
            ("eleven_v4", json!({ "stability": 0.0, "similarity_boost": 1.0 })),
            (
                "eleven_multilingual_v2",
                json!({ "stability": 0.0, "similarity_boost": 1.0, "speed": 1.2_f32, "style": 0.5 }),
            ),
        ] {
            let model = SPEECH_MODELS.iter().find(|m| m.id == id).unwrap();
            let settings = model.voice_settings(&tuning);
            assert_eq!(settings, expected, "{id}");
            assert_eq!(model.capabilities().speed, settings.get("speed").is_some(), "{id}");
            assert_eq!(model.capabilities().speaking_style, settings.get("style").is_some(), "{id}");
        }
    }

    #[test]
    fn styles_of_other_providers_are_ignored() {
        for amount in STYLE_AMOUNTS {
            assert!(style_amount(amount).is_some(), "{amount}");
        }
        for style in ["cheerful", "120%", "-5%", "NaN%", "%", ""] {
            assert_eq!(style_amount(style), None, "{style}");
        }
    }

    #[tokio::test]
    async fn the_speed_that_the_service_lacks_is_added() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(pcm(&[500; 24_000])))
            .mount(&server)
            .await;
        let mut request = line("Hello", "en");
        request.tuning.speed = 1.8;
        // 1.2 is native, so 1.5 is left. Eleven v4 has no speed, and the capability says so.
        let audio = synthesize(&server, "eleven_flash_v2_5", &request).await.unwrap();
        assert!((14_500..17_500).contains(&audio.len()), "{}", audio.len());
        assert_eq!(synthesize(&server, "eleven_v4", &request).await.unwrap().len(), 24_000);
    }

    #[tokio::test]
    async fn lines_that_cannot_be_spoken_cost_no_request() {
        let server = MockServer::start().await;
        assert!(synthesize(&server, "eleven_flash_v2_5", &line("... ♪", "vi")).await.unwrap().is_empty());
        for (model, language) in [("eleven_flash_v2_5", "th"), ("eleven_multilingual_v2", "vi")] {
            let error = synthesize(&server, model, &line("Hello", language)).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
        }
        let stranger = SpeechRequest { voice_id: "../../v1/user".into(), ..line("Hello", "en") };
        let error = synthesize(&server, "eleven_v4", &stranger).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_failed_line_says_what_to_do() {
        for (status, code, hint) in
            [(401, ErrorCode::InvalidApiKey, "Text to Speech"), (404, ErrorCode::NotFound, "may have been removed")]
        {
            let server = MockServer::start().await;
            Mock::given(method("POST")).respond_with(refusal(status, "x")).mount(&server).await;
            let error = synthesize(&server, "eleven_flash_v2_5", &line("Hello", "en")).await.unwrap_err();
            assert_eq!(error.code, code);
            assert!(error.hint.unwrap().contains(hint));
        }
    }

    #[tokio::test]
    async fn all_pages_of_voices_are_read() {
        let page = |ids: &[&str], next: Option<&str>| {
            let voices: Vec<_> = ids
                .iter()
                .map(|id| json!({ "voice_id": id, "name": id, "category": "premade", "labels": null }))
                .collect();
            ResponseTemplate::new(200)
                .set_body_json(json!({ "voices": voices, "has_more": next.is_some(), "next_page_token": next }))
        };
        let server = MockServer::start().await;
        let get = || Mock::given(method("GET")).and(path("/v2/voices")).and(query_param("page_size", "100"));
        get()
            .and(query_param_is_missing("next_page_token"))
            .respond_with(page(&["a", "b"], Some("t/1=")))
            .expect(1)
            .mount(&server)
            .await;
        get()
            .and(query_param("next_page_token", "t/1="))
            .respond_with(page(&["b", "c"], None))
            .expect(1)
            .mount(&server)
            .await;
        let voices = ElevenLabs.synthesizer(&account(&server), None).unwrap().voices().await.unwrap();
        assert_eq!(voices.iter().map(|v| v.voice_id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(voices[0].connection_id, "account");
        assert_eq!(voices[0].gender, Gender::Unknown);
        assert!(voices[0].tags.is_empty());
    }

    fn listed(voice: Value) -> ListedVoice {
        serde_json::from_value(voice).unwrap()
    }

    #[test]
    fn labels_become_facts_about_the_voice() {
        let voice = listed(json!({
            "voice_id": "v1", "name": "Mai ", "category": "professional",
            "description": "A calm voice for books.",
            "labels": {
                "gender": "female", "age": "middle_aged", "accent": "northern", "language": "vi",
                "descriptive": "deep, Soft", "use_case": "narrative_story",
            },
            "verified_languages": [{ "language": "en", "model_id": "eleven_flash_v2_5", "accent": "american" }],
        }))
        .describe("account", &SPEECH_MODELS[0]);
        assert_eq!(voice.name, "Mai");
        assert_eq!(voice.gender, Gender::Female);
        assert_eq!(voice.age.as_deref(), Some("middle-aged"));
        assert_eq!(voice.accent.as_deref(), Some("Northern"));
        assert_eq!(voice.description.as_deref(), Some("A calm voice for books."));
        assert_eq!(voice.tags, ["deep", "soft", "narrator"]);
        assert_eq!(voice.languages[..2], ["vi", "en"]);
        assert_eq!(voice.languages.len(), FLASH_V2_5.len());
        assert!(voice.styles.is_empty());
    }

    #[test]
    fn unlabelled_and_cloned_voices_stay_honest() {
        let voice = listed(json!({
            "voice_id": "v2", "name": "Me", "category": "cloned", "description": "",
            "labels": { "description": "this is a long sentence about my own voice", "gender": 7 },
        }))
        .describe("account", &SPEECH_MODELS[2]);
        assert_eq!(voice.tags, ["cloned"]);
        assert_eq!(voice.gender, Gender::Unknown);
        assert_eq!((voice.age, voice.accent, voice.description), (None, None, None));
        assert_eq!(voice.styles, STYLE_AMOUNTS);
        assert!(!voice.languages.contains(&"vi".to_owned()));
    }

    fn recording(samples: usize, language: Option<&str>, words: bool) -> RecognitionRequest {
        RecognitionRequest {
            samples: vec![0.5; samples].into(),
            language: language.map(Into::into),
            prompt: None,
            words,
            preview: false,
            draft: None,
            before: None,
        }
    }

    #[tokio::test]
    async fn recognition_uploads_raw_audio_and_reads_words() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/speech-to-text"))
            .and(header("xi-api-key", "test-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "language_code": "vie", "language_probability": 0.98, "text": "Xin chào.",
                "words": [
                    { "text": "Xin", "start": 0.1, "end": 0.3, "type": "word", "logprob": -0.1 },
                    { "text": " ", "start": 0.3, "end": 0.32, "type": "spacing", "logprob": 0 },
                    { "text": "chào.", "start": 0.32, "end": 0.7004, "type": "word", "logprob": -0.1 },
                ],
            })))
            .mount(&server)
            .await;
        let scribe = ElevenLabs.recognizer(&account(&server), None).unwrap();
        let cancel = CancellationToken::new();
        let result = scribe.transcribe(recording(1_600, Some("tl"), true), &cancel).await.unwrap();
        assert_eq!(result.text, "Xin chào.");
        assert_eq!(result.language, Some(LanguageGuess { code: "vi".into(), confidence: Some(0.98) }));
        assert_eq!(
            result.words,
            [
                Word { text: "Xin".into(), start_ms: 100, end_ms: 300 },
                Word { text: "chào.".into(), start_ms: 320, end_ms: 700 },
            ]
        );
        let unasked = scribe.transcribe(recording(1_600, None, false), &cancel).await.unwrap();
        assert_eq!(unasked.words, result.words, "they were there anyway");

        let requests = server.received_requests().await.unwrap();
        let body = String::from_utf8_lossy(&requests[0].body);
        for (field, value) in [
            ("model_id", "scribe_v3"),
            ("file_format", "pcm_s16le_16"),
            ("tag_audio_events", "false"),
            ("timestamps_granularity", "word"),
            ("language_code", "fil"),
        ] {
            assert!(body.contains(&format!("name=\"{field}\"\r\n\r\n{value}\r\n")), "{field}");
        }
        let audio = [0xff, 0x3f].repeat(1_600);
        assert!(requests[0].body.windows(audio.len()).any(|w| w == audio));
        assert!(!String::from_utf8_lossy(&requests[1].body).contains("language_code"));
    }

    #[test]
    fn sounds_are_not_dialogue() {
        let transcript = |text: &str, words: Value| -> Recognition {
            let answer = json!({ "text": text, "language_code": "eng", "language_probability": 0.9, "words": words });
            serde_json::from_value::<Transcript>(answer).unwrap().into_recognition()
        };
        let laughing = transcript(
            "(laughter) That is (very) funny.",
            json!([
                { "text": "(laughter)", "start": 0.0, "end": 1.0, "type": "audio_event" },
                { "text": " ", "type": "spacing" },
                { "text": "That", "start": 1.0, "end": 1.2, "type": "word" },
                { "text": " ", "type": "spacing" },
                { "text": "is", "start": 1.2, "end": 1.3, "type": "word" },
                { "text": " ", "type": "spacing" },
                { "text": "(very)", "start": 1.3, "end": 1.5, "type": "word" },
                { "text": " ", "type": "spacing" },
                { "text": "funny.", "start": 1.5, "end": 2.0, "type": "word" },
            ]),
        );
        assert_eq!(laughing.text, "That is (very) funny.");
        assert_eq!(laughing.words.len(), 4);
        let only_sound =
            transcript("(music)", json!([{ "text": "(music)", "start": 0.0, "end": 1.0, "type": "audio_event" }]));
        assert_eq!(only_sound, Recognition::default());
        assert_eq!(transcript(" ... ", json!([])), Recognition::default());
    }

    #[tokio::test]
    async fn a_recording_that_is_too_short_is_not_sent() {
        let server = MockServer::start().await;
        let scribe = ElevenLabs.recognizer(&account(&server), None).unwrap();
        let result = scribe.transcribe(recording(1_599, None, false), &CancellationToken::new()).await.unwrap();
        assert_eq!(result, Recognition::default());
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[test]
    fn languages_translate_in_both_directions() {
        for language in LANGUAGES {
            let code = service_code(language.code);
            let expected = if language.code == "zh-Hant" { "zh-Hans" } else { language.code };
            assert_eq!(lingua_code(code), Some(expected));
            assert!(MULTILINGUAL_V2.iter().chain(FLASH_V2_5).all(|c| find_language(c).is_some()));
        }
        for (three, code) in THREE_LETTERS {
            assert_eq!(lingua_code(three), Some(*code));
            assert!(find_language(code).is_some(), "{code}");
        }
        for (reported, code) in [("cmn", Some("zh-Hans")), ("yue", Some("yue")), ("fil", Some("tl")), ("cat", None)] {
            assert_eq!(lingua_code(reported), code, "{reported}");
        }
    }

    /// Answers like ElevenLabs does for a key with some permissions.
    async fn tested_with(voices: bool, speech: bool, recognition: bool) -> AppResult<String> {
        let server = MockServer::start().await;
        let denied = || refusal(401, "missing_permissions");
        let list = json!({ "voices": [], "has_more": true, "total_count": 42 });
        Mock::given(path("/v2/voices"))
            .and(query_param("include_total_count", "true"))
            .respond_with(if voices { ResponseTemplate::new(200).set_body_json(list) } else { denied() })
            .mount(&server)
            .await;
        Mock::given(path(format!("/v1/text-to-speech/{NO_VOICE}/stream")))
            .respond_with(if speech { refusal(404, "voice_not_found") } else { denied() })
            .mount(&server)
            .await;
        Mock::given(path("/v1/speech-to-text"))
            .respond_with(if recognition { refusal(400, "invalid_parameters") } else { denied() })
            .mount(&server)
            .await;
        ElevenLabs.test(&account(&server), &CancellationToken::new()).await
    }

    #[tokio::test]
    async fn the_test_names_what_a_restricted_key_lacks() {
        assert_eq!(tested_with(true, true, true).await.unwrap(), "Connected. 42 voices available.");

        let speaks = tested_with(false, true, false).await.unwrap();
        assert!(speaks.starts_with("Connected."));
        assert!(speaks.contains("Voices (read)") && speaks.contains("Speech to Text"), "{speaks}");
        assert!(!speaks.contains("may not speak"), "{speaks}");

        let listens = tested_with(false, false, true).await.unwrap();
        assert!(listens.contains("may not speak: it lacks the permission Text to Speech"), "{listens}");

        for voices in [true, false] {
            let error = tested_with(voices, false, false).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidApiKey);
            assert!(error.hint.unwrap().contains("Text to Speech"));
        }
    }

    #[tokio::test]
    async fn a_refusal_that_is_not_about_permissions_is_shown_as_it_is() {
        let blocked = json!({ "detail": {
            "status": "detected_unusual_activity", "message": "Unusual activity detected. Free Tier usage disabled."
        } });
        let server = MockServer::start().await;
        Mock::given(path("/v2/voices"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "voices": [], "total_count": 1 })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(401).set_body_json(blocked))
            .mount(&server)
            .await;
        let tested = ElevenLabs.test(&account(&server), &CancellationToken::new()).await.unwrap_err();
        let spoken = synthesize(&server, "eleven_flash_v2_5", &line("Hello", "en")).await.unwrap_err();
        for error in [tested, spoken] {
            assert_eq!(error.code, ErrorCode::InvalidApiKey);
            assert!(error.hint.as_ref().unwrap().starts_with("Unusual activity detected. Free Tier"), "{error:?}");
        }
    }

    #[tokio::test]
    async fn a_broken_service_is_not_taken_for_a_working_key() {
        let server = MockServer::start().await;
        Mock::given(path("/v2/voices"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "voices": [], "total_count": 1 })))
            .mount(&server)
            .await;
        Mock::given(method("POST")).respond_with(ResponseTemplate::new(503)).mount(&server).await;
        let error = ElevenLabs.test(&account(&server), &CancellationToken::new()).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::ProviderFailed);

        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(ElevenLabs.test(&account(&server), &cancel).await.unwrap_err().is_cancelled());
    }

    #[test]
    fn the_model_of_the_connection_decides_the_capabilities() {
        let mut config = config(ProviderKind::ElevenLabs, "https://example.com");
        let flash = ElevenLabs.synthesizer(&config, None).unwrap().capabilities();
        assert!(flash.speed && flash.streaming && !flash.speaking_style);
        config.connection.models = ServiceModels { speech: Some("eleven_v4".into()), ..Default::default() };
        assert!(!ElevenLabs.synthesizer(&config, None).unwrap().capabilities().speed);
        assert_eq!(ElevenLabs.synthesizer(&config, Some("scribe_v3")).err().unwrap().code, ErrorCode::InvalidInput);
        config.key = None;
        assert_eq!(ElevenLabs.synthesizer(&config, None).err().unwrap().code, ErrorCode::MissingApiKey);
    }
}
