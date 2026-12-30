//! OpenAI, and servers that speak its protocol: Groq, Ollama, LM Studio,
//! speaches, Kokoro-FastAPI, LocalAI and others.
//!
//! OpenAI switches off its speech endpoint on 6 January 2027 and Whisper on 26
//! February 2027. The defaults are models that stay. The older ones work as long
//! as the account lists them, and compatible servers keep the endpoints anyway.

mod recognition;
mod server;
mod speech;
mod stream;
#[cfg(test)]
mod testing;
mod translation;

use crate::contract::{ConnectionConfig, Provider, SpeechRecognizer, SpeechSynthesizer, Translator};
use async_trait::async_trait;
use lingua_types::{
    AppError, AppResult, ErrorCode, LANGUAGES, ModelOption, ProviderDescriptor, ProviderKind, ServiceDescriptor,
    ServiceKind,
};
use server::{ListedModel, OPENAI_ENDPOINT, Server};
use std::cmp::Reverse;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const RECOGNITION_MODEL: &str = "gpt-transcribe";
const TRANSLATION_MODEL: &str = "gpt-6-luna";
const SPEECH_MODEL: &str = "gpt-audio-1.5";

/// Models that suit live use, best first: id, name, description.
const RECOGNITION_MODELS: &[(&str, &str, &str)] =
    &[(RECOGNITION_MODEL, "GPT-Transcribe", "Accurate in many languages and reports the language. No word times.")];
const TRANSLATION_MODELS: &[(&str, &str, &str)] = &[
    (TRANSLATION_MODEL, "GPT-6 Luna", "Fast and cheap. The best choice for live subtitles."),
    ("gpt-6.1-terra", "GPT-6.1 Terra", "More natural wording at a higher price than Luna."),
    ("gpt-6.2-sol", "GPT-6.2 Sol", "Thinks before it answers, so subtitles arrive later."),
];
const SPEECH_MODELS: &[(&str, &str, &str)] =
    &[(SPEECH_MODEL, "GPT-Audio 1.5", "Expressive, and follows a speaking style. It can change a word now and then.")];

/// Languages that OpenAI lists for its voices.
const SPEECH_LANGUAGES: [&str; 42] = [
    "vi", "en", "zh-Hans", "zh-Hant", "ja", "ko", "th", "fr", "de", "es", "pt", "it", "ru", "ar", "hi", "id", "ms",
    "nl", "pl", "tr", "uk", "cs", "sv", "da", "fi", "no", "el", "hu", "ro", "bg", "sk", "hr", "sr", "lt", "lv", "et",
    "sl", "he", "fa", "ur", "ta", "tl",
];

/// The OpenAI API.
pub struct OpenAi;

/// Any other server with the same interface.
pub struct OpenAiCompatible;

fn model_options(models: &[(&str, &str, &str)]) -> Vec<ModelOption> {
    let option = |(id, name, description): &(&str, &str, &str)| ModelOption {
        id: (*id).to_owned(),
        name: (*name).to_owned(),
        description: (*description).to_owned(),
    };
    models.iter().map(option).collect()
}

fn all_languages() -> Vec<String> {
    LANGUAGES.iter().map(|l| l.code.to_owned()).collect()
}

#[async_trait]
impl Provider for OpenAi {
    fn descriptor(&self) -> ProviderDescriptor {
        let service = |service, capabilities, models, default: &str, languages| ServiceDescriptor {
            service,
            capabilities,
            models: model_options(models),
            default_model: Some(default.to_owned()),
            languages,
        };
        ProviderDescriptor {
            kind: ProviderKind::OpenAi,
            name: "OpenAI".into(),
            summary: "Recognition, translation and expressive AI voices with one paid account.".into(),
            services: vec![
                service(
                    ServiceKind::Recognition,
                    recognition::capabilities(RECOGNITION_MODEL),
                    RECOGNITION_MODELS,
                    RECOGNITION_MODEL,
                    // OpenAI does not publish a list for its current model.
                    vec![],
                ),
                service(
                    ServiceKind::Translation,
                    translation::capabilities(),
                    TRANSLATION_MODELS,
                    TRANSLATION_MODEL,
                    all_languages(),
                ),
                service(
                    ServiceKind::Speech,
                    speech::capabilities(SPEECH_MODEL),
                    SPEECH_MODELS,
                    SPEECH_MODEL,
                    SPEECH_LANGUAGES.map(str::to_owned).to_vec(),
                ),
            ],
            needs_key: true,
            needs_region: false,
            // For the regional addresses, for example https://eu.api.openai.com/v1.
            custom_endpoint: true,
            default_endpoint: Some(OPENAI_ENDPOINT.into()),
            key_url: Some("https://platform.openai.com/api-keys".into()),
            is_local: false,
            privacy_note:
                "The audio of everything that is said, and the lines to translate or to read aloud, are sent to OpenAI."
                    .into(),
        }
    }

    fn recognizer(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn SpeechRecognizer>> {
        let model = config.model(ServiceKind::Recognition, model, RECOGNITION_MODEL);
        Ok(Arc::new(recognition::Recognizer::new(Server::new(config, false)?, config, model)))
    }

    fn translator(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn Translator>> {
        let model = config.model(ServiceKind::Translation, model, TRANSLATION_MODEL);
        Ok(Arc::new(translation::ChatTranslator::new(Server::new(config, false)?, model)))
    }

    fn synthesizer(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn SpeechSynthesizer>> {
        let model = config.model(ServiceKind::Speech, model, SPEECH_MODEL);
        Ok(Arc::new(speech::Synthesizer::new(Server::new(config, false)?, model)))
    }

    async fn test(&self, config: &ConnectionConfig, cancel: &CancellationToken) -> AppResult<String> {
        Server::new(config, false)?.models(cancel).await?;
        Ok("Connected. The API key works.".into())
    }

    async fn models(
        &self,
        config: &ConnectionConfig,
        service: ServiceKind,
        cancel: &CancellationToken,
    ) -> AppResult<Vec<ModelOption>> {
        Ok(suitable_models(Server::new(config, false)?.models(cancel).await?, service))
    }
}

/// The part of OpenAI's catalogue that can do the job, best first.
fn suitable_models(mut listed: Vec<ListedModel>, service: ServiceKind) -> Vec<ModelOption> {
    let known = model_options(match service {
        ServiceKind::Recognition => RECOGNITION_MODELS,
        ServiceKind::Translation => TRANSLATION_MODELS,
        ServiceKind::Speech => SPEECH_MODELS,
    });
    listed.retain(|m| suits(&m.id, service));
    // Recommended ones first, then those that stay, then the newest.
    listed.sort_by_key(|m| {
        let rank = known.iter().position(|k| k.id == m.id).unwrap_or(usize::MAX);
        (rank, m.shutdown_date.is_some(), Reverse(m.created.unwrap_or_default() as i64))
    });
    let option = |m: ListedModel| {
        let mut option = known.iter().find(|k| k.id == m.id).cloned().unwrap_or_else(|| ModelOption {
            name: m.id.clone(),
            id: m.id,
            description: String::new(),
        });
        if let Some(date) = m.shutdown_date {
            option.description = format!("{} OpenAI switches it off on {date}.", option.description).trim().to_owned();
        }
        option
    };
    listed.into_iter().map(option).collect()
}

fn suits(id: &str, service: ServiceKind) -> bool {
    let has = |words: &[&str]| words.iter().any(|w| id.contains(w));
    // Dated copies of a model would only make the list longer.
    let tail = id.as_bytes().last_chunk::<11>();
    let dated = tail.is_some_and(|t| {
        t.iter().enumerate().all(|(i, c)| match i {
            0 | 5 | 8 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
    });
    if dated {
        return false;
    }
    match service {
        ServiceKind::Recognition => {
            id.starts_with("whisper") || (has(&["transcribe"]) && !has(&["diarize", "live", "realtime"]))
        }
        ServiceKind::Translation => {
            const OTHER_JOBS: [&str; 13] = [
                "-pro",
                "-codex",
                "-cyber",
                "-audio",
                "-realtime",
                "-live",
                "-transcribe",
                "-tts",
                "-search",
                "-image",
                "-chat",
                "-instruct",
                "-preview",
            ];
            let version = id.strip_prefix("gpt-").is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()));
            version && !has(&OTHER_JOBS)
        }
        ServiceKind::Speech => id.starts_with("gpt-audio") || id.starts_with("tts-") || has(&["-tts"]),
    }
}

/// There is no model that every server has.
fn chosen_model(config: &ConnectionConfig, service: ServiceKind, model: Option<&str>) -> AppResult<String> {
    let model = config.model(service, model, "");
    if model.is_empty() {
        let message = format!("No model is selected for {}.", config.connection.name);
        return Err(AppError::new(ErrorCode::ProviderNotConfigured, message)
            .with_hint("Choose one of the server's models in the settings of LINGUA, under this provider."));
    }
    Ok(model)
}

#[async_trait]
impl Provider for OpenAiCompatible {
    fn descriptor(&self) -> ProviderDescriptor {
        let service = |service, capabilities, languages| ServiceDescriptor {
            service,
            capabilities,
            models: vec![],
            default_model: None,
            languages,
        };
        ProviderDescriptor {
            kind: ProviderKind::OpenAiCompatible,
            name: "OpenAI-compatible server".into(),
            summary: "Your own server or another service with the OpenAI interface, for example Groq, Ollama, \
                      LM Studio, speaches, Kokoro-FastAPI or LocalAI."
                .into(),
            services: vec![
                service(ServiceKind::Recognition, recognition::capabilities("whisper"), vec![]),
                service(ServiceKind::Translation, translation::capabilities(), all_languages()),
                service(ServiceKind::Speech, speech::capabilities(""), vec![]),
            ],
            needs_key: false,
            needs_region: false,
            custom_endpoint: true,
            default_endpoint: None,
            key_url: None,
            is_local: false,
            privacy_note: "Audio and text are sent to the server whose address you enter, \
                           which can be this computer."
                .into(),
        }
    }

    fn recognizer(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn SpeechRecognizer>> {
        let (server, model) = (Server::new(config, true)?, chosen_model(config, ServiceKind::Recognition, model)?);
        Ok(Arc::new(recognition::Recognizer::new(server, config, model)))
    }

    fn translator(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn Translator>> {
        let (server, model) = (Server::new(config, true)?, chosen_model(config, ServiceKind::Translation, model)?);
        Ok(Arc::new(translation::ChatTranslator::new(server, model)))
    }

    fn synthesizer(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn SpeechSynthesizer>> {
        let (server, model) = (Server::new(config, true)?, chosen_model(config, ServiceKind::Speech, model)?);
        Ok(Arc::new(speech::Synthesizer::new(server, model)))
    }

    async fn test(&self, config: &ConnectionConfig, cancel: &CancellationToken) -> AppResult<String> {
        let count = Server::new(config, true)?.models(cancel).await?.len();
        Ok(match count {
            0 => "Connected. The server has no models yet.".into(),
            1 => "Connected. 1 model available.".into(),
            _ => format!("Connected. {count} models available."),
        })
    }

    async fn models(
        &self,
        config: &ConnectionConfig,
        _service: ServiceKind,
        cancel: &CancellationToken,
    ) -> AppResult<Vec<ModelOption>> {
        let listed = Server::new(config, true)?.models(cancel).await?;
        let option = |m: ListedModel| ModelOption { name: m.id.clone(), id: m.id, description: String::new() };
        Ok(listed.into_iter().map(option).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{Fake, config};
    use super::*;
    use lingua_types::find_language;

    const CATALOGUE: &str = r#"{"object":"list","data":[
        {"id":"gpt-4o-mini","created":10,"shutdown_date":"2027-01-14"},
        {"id":"gpt-6.3-astra","created":90,"shutdown_date":null},
        {"id":"gpt-6.2-sol","created":80,"shutdown_date":null},
        {"id":"gpt-5.4-mini","created":50,"shutdown_date":null},
        {"id":"gpt-5.4-mini-2026-03-17","created":50},
        {"id":"gpt-6-luna","created":70},
        {"id":"gpt-5.5-pro","created":60},
        {"id":"gpt-6.2-cyber","created":85},
        {"id":"gpt-image-2.6-flare","created":85},
        {"id":"gpt-realtime-2.1","created":85},
        {"id":"gpt-live-transcribe","created":85},
        {"id":"gpt-realtime-whisper","created":85},
        {"id":"gpt-transcribe","created":75},
        {"id":"whisper-1","created":1,"shutdown_date":"2027-02-26"},
        {"id":"gpt-4o-transcribe-diarize","created":30},
        {"id":"tts-1","created":2,"shutdown_date":"2027-01-06"},
        {"id":"gpt-4o-mini-tts","created":20,"shutdown_date":"2027-01-06"},
        {"id":"gpt-audio-1.5","created":40},
        {"id":"text-embedding-3-small","created":5}]}"#;

    #[tokio::test]
    async fn openai_offers_suitable_models_best_first() {
        let fake = Fake::start().await;
        fake.get("/v1/models", 200, CATALOGUE).await;
        for (service, want) in [
            (ServiceKind::Recognition, vec!["gpt-transcribe", "whisper-1"]),
            (
                ServiceKind::Translation,
                vec!["gpt-6-luna", "gpt-6.2-sol", "gpt-6.3-astra", "gpt-5.4-mini", "gpt-4o-mini"],
            ),
            (ServiceKind::Speech, vec!["gpt-audio-1.5", "gpt-4o-mini-tts", "tts-1"]),
        ] {
            let models = OpenAi.models(&fake.config(), service, &CancellationToken::new()).await.unwrap();
            assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), want);
            assert!(!models[0].description.is_empty());
            if service != ServiceKind::Translation {
                assert!(models[1].description.contains("switches it off on 2027-"));
            }
        }
    }

    #[tokio::test]
    async fn a_compatible_server_lists_everything_it_has() {
        for (body, sentence) in [
            (r#"{"data":[{"id":"b"},{"id":"a-2026-01-01"}]}"#, "Connected. 2 models available."),
            (r#"{"data":[{"id":"b"}]}"#, "Connected. 1 model available."),
            (r#"{"data":[]}"#, "Connected. The server has no models yet."),
        ] {
            let fake = Fake::start().await;
            fake.get("/v1/models", 200, body).await;
            let cancel = CancellationToken::new();
            assert_eq!(OpenAiCompatible.test(&fake.config(), &cancel).await.unwrap(), sentence);
            let models = OpenAiCompatible.models(&fake.config(), ServiceKind::Speech, &cancel).await.unwrap();
            assert_eq!(models.len(), body.matches("id").count());
        }
    }

    #[tokio::test]
    async fn the_connection_test_reports_a_wrong_key_and_a_wrong_address() {
        let fake = Fake::start().await;
        let cancel = CancellationToken::new();
        fake.get("/v1/models", 401, r#"{"error":{"message":"Incorrect API key"}}"#).await;
        assert_eq!(OpenAi.test(&fake.config(), &cancel).await.unwrap_err().code, ErrorCode::InvalidApiKey);
        let keyless = config(Some(&fake.mock.uri()), None);
        assert_eq!(OpenAiCompatible.test(&keyless, &cancel).await.unwrap_err().code, ErrorCode::MissingApiKey);

        // LM Studio answers unknown addresses with 200 and an error text.
        fake.get("/wrong/models", 200, r#"{"error":"Unexpected endpoint"}"#).await;
        let wrong = config(Some(&format!("{}/wrong", fake.mock.uri())), None);
        assert_eq!(OpenAiCompatible.test(&wrong, &cancel).await.unwrap_err().code, ErrorCode::InvalidResponse);
        let sent = fake.mock.received_requests().await.unwrap();
        let has_key: Vec<_> = sent.iter().map(|r| r.headers.contains_key("authorization")).collect();
        assert_eq!(has_key, [true, false, false], "no key means no header");
    }

    #[test]
    fn services_need_a_key_or_a_model() {
        let error = OpenAi.translator(&config(None, None), None).err().unwrap();
        assert_eq!(error.code, ErrorCode::MissingApiKey);
        assert!(OpenAi.translator(&config(None, Some("k")), None).is_ok());

        let keyless = config(Some("http://localhost:11434"), None);
        let error = OpenAiCompatible.synthesizer(&keyless, None).err().unwrap();
        assert_eq!(error.code, ErrorCode::ProviderNotConfigured);
        assert!(OpenAiCompatible.recognizer(&keyless, Some("whisper")).is_ok());
    }

    #[test]
    fn descriptors_are_consistent() {
        for descriptor in [OpenAi.descriptor(), OpenAiCompatible.descriptor()] {
            assert_eq!(descriptor.services.len(), 3);
            for service in &descriptor.services {
                assert!(service.languages.iter().all(|l| find_language(l).is_some()));
                if let Some(default) = &service.default_model {
                    assert_eq!(*default, service.models[0].id);
                    assert!(service.models.iter().all(|m| suits(&m.id, service.service)));
                }
            }
        }
    }
}
