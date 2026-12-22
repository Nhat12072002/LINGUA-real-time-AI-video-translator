//! Google Cloud: one API key for Cloud Translation and Cloud Text-to-Speech.

mod speech;
mod translation;

use crate::contract::{ConnectionConfig, Provider, SpeechSynthesizer, Translator};
use crate::http::Http;
use async_trait::async_trait;
use lingua_types::{
    AppError, AppResult, ErrorCode, LANGUAGES, ModelOption, ProviderDescriptor, ProviderKind, ServiceDescriptor,
    ServiceKind,
};
use reqwest::Method;
use reqwest::header::HeaderValue;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Google Cloud with an API key.
pub struct GoogleCloud;

#[async_trait]
impl Provider for GoogleCloud {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            kind: ProviderKind::GoogleCloud,
            name: "Google Cloud".into(),
            summary: "Fast translations and a large choice of voices with one key. The translation looks at each line \
                      on its own. Your Google Cloud project needs the Cloud Translation API, the Cloud Text-to-Speech \
                      API, or both."
                .into(),
            services: vec![
                ServiceDescriptor {
                    service: ServiceKind::Translation,
                    capabilities: translation::capabilities(),
                    models: vec![ModelOption {
                        id: translation::DEFAULT_MODEL.into(),
                        name: "Neural Machine Translation".into(),
                        description: "Google's standard translation model.".into(),
                    }],
                    default_model: Some(translation::DEFAULT_MODEL.into()),
                    languages: LANGUAGES.iter().map(|l| l.code.into()).collect(),
                },
                ServiceDescriptor {
                    service: ServiceKind::Speech,
                    capabilities: speech::capabilities(),
                    models: vec![],
                    default_model: None,
                    languages: speech::LANGUAGES.iter().map(|l| l.to_string()).collect(),
                },
            ],
            needs_key: true,
            needs_region: false,
            // The two services live at two addresses, so one field could not hold them.
            custom_endpoint: false,
            default_endpoint: None,
            key_url: Some("https://console.cloud.google.com/apis/credentials".into()),
            is_local: false,
            privacy_note: "The original text of each line is sent to Google when it translates, and the translated \
                           text when it speaks, but no sound."
                .into(),
        }
    }

    fn translator(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn Translator>> {
        Ok(Arc::new(translation::GoogleTranslator::new(config, model)?))
    }

    fn synthesizer(&self, config: &ConnectionConfig, _model: Option<&str>) -> AppResult<Arc<dyn SpeechSynthesizer>> {
        Ok(Arc::new(speech::GoogleVoices::new(config)?))
    }

    /// Lists languages and voices. Both calls are free.
    async fn test(&self, config: &ConnectionConfig, cancel: &CancellationToken) -> AppResult<String> {
        let translator = translation::GoogleTranslator::new(config, None)?;
        let voices = speech::GoogleVoices::new(config)?;
        match tokio::join!(translator.check(cancel), voices.list(cancel)) {
            (Ok(()), Ok(voices)) => {
                Ok(format!("Connected. Translation works, and {} voices are available.", voices.len()))
            }
            (Ok(()), Err(e)) if is_refusal(&e) => {
                Ok("Connected for translation only. For voices, enable the Cloud Text-to-Speech API for this key."
                    .into())
            }
            (Err(e), Ok(voices)) if is_refusal(&e) => Ok(format!(
                "Connected for speech only, with {} voices. To translate, enable the Cloud Translation API for this key.",
                voices.len()
            )),
            (Err(a), Err(b)) if is_refusal(&a) && is_refusal(&b) => Err(AppError::new(
                a.code,
                format!("{} refused the key for translation and for speech.", config.connection.name),
            )
            .with_hint("Check the key. Its project needs the Cloud Translation API or the Cloud Text-to-Speech API.")),
            (Err(e), _) | (_, Err(e)) => Err(e),
        }
    }
}

fn is_refusal(error: &AppError) -> bool {
    error.code == ErrorCode::InvalidApiKey
}

/// One of the two services, with the key of the user.
struct Api {
    http: Http,
    endpoint: String,
    /// Product name, as it stands in the Google Cloud console.
    name: &'static str,
    key: HeaderValue,
}

impl Api {
    fn new(config: &ConnectionConfig, endpoint: &str, name: &'static str) -> AppResult<Self> {
        let mut key = HeaderValue::from_str(config.require_key()?.expose()).map_err(|_| {
            AppError::new(ErrorCode::InvalidApiKey, "The Google Cloud key contains characters that no key has.")
                .with_hint("Copy the key again from the Google Cloud console.")
        })?;
        key.set_sensitive(true);
        Ok(Self { http: config.http(), endpoint: config.endpoint(endpoint), name, key })
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, cancel: &CancellationToken) -> AppResult<T> {
        self.call(Method::GET, path, None::<&()>, cancel).await
    }

    async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &(impl Serialize + Sync),
        cancel: &CancellationToken,
    ) -> AppResult<T> {
        self.call(Method::POST, path, Some(body), cancel).await
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&(impl Serialize + Sync)>,
        cancel: &CancellationToken,
    ) -> AppResult<T> {
        let url = format!("{}{path}", self.endpoint);
        let build = |request: reqwest::RequestBuilder| {
            let request = request.header("x-goog-api-key", &self.key);
            match body {
                Some(body) => request.json(body),
                None => request,
            }
        };
        let response = self.http.send(method, &url, cancel, build).await.map_err(|e| self.explain(e))?;
        self.http.json(response, cancel).await
    }

    /// Google refuses a wrong key, a switched off service and a used up daily quota in the same way.
    fn explain(&self, error: AppError) -> AppError {
        if !is_refusal(&error) {
            return error;
        }
        AppError::new(error.code, format!("{} refused the request for the {}.", self.http.provider(), self.name))
            .with_hint(format!(
                "Check the key, and that its project has the {}, billing and quota left in the Google Cloud console.",
                self.name
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::shared_client;
    use lingua_types::{Connection, ConnectionStatus, Secret, ServiceModels};
    use serde_json::{Value, json};
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    pub fn config(endpoint: Option<String>) -> ConnectionConfig {
        ConnectionConfig {
            connection: Connection {
                id: "g".into(),
                kind: ProviderKind::GoogleCloud,
                name: "Google Cloud".into(),
                endpoint,
                region: None,
                timeout_ms: 5_000,
                max_retries: 0,
                models: ServiceModels::default(),
                has_key: true,
                builtin: false,
                status: ConnectionStatus::Unknown,
                status_message: None,
                checked_at: None,
            },
            key: Some(Secret::new("AIza-test")),
            client: shared_client().unwrap(),
        }
    }

    fn languages() -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({ "data": { "languages": [{ "language": "vi" }] } }))
    }

    fn voices() -> ResponseTemplate {
        let voice = |name| json!({ "name": name, "languageCodes": ["vi-VN"], "ssmlGender": "FEMALE" });
        ResponseTemplate::new(200)
            .set_body_json(json!({ "voices": [voice("vi-VN-Neural2-A"), voice("vi-VN-Wavenet-A")] }))
    }

    /// The answer of Google when a service is not enabled for the project of the key.
    fn disabled() -> ResponseTemplate {
        ResponseTemplate::new(403).set_body_json(error(403, "The API has not been used in project 1 before."))
    }

    fn error(code: u16, message: &str) -> Value {
        json!({ "error": { "code": code, "message": message, "status": "PERMISSION_DENIED" } })
    }

    async fn tested(translation: ResponseTemplate, speech: ResponseTemplate) -> AppResult<String> {
        let server = MockServer::start().await;
        for (address, answer) in [("/language/translate/v2/languages", translation), ("/v1/voices", speech)] {
            Mock::given(method("GET"))
                .and(path(address))
                .and(header("x-goog-api-key", "AIza-test"))
                .respond_with(answer)
                .mount(&server)
                .await;
        }
        let result = GoogleCloud.test(&config(Some(server.uri())), &CancellationToken::new()).await;
        for request in server.received_requests().await.unwrap() {
            assert!(!request.url.as_str().contains("AIza"), "the key stays out of the address");
        }
        result
    }

    #[tokio::test]
    async fn the_test_reports_which_services_the_key_can_use() {
        assert_eq!(
            tested(languages(), voices()).await.unwrap(),
            "Connected. Translation works, and 2 voices are available."
        );
        assert!(tested(languages(), disabled()).await.unwrap().starts_with("Connected for translation only."));
        assert!(tested(disabled(), voices()).await.unwrap().starts_with("Connected for speech only, with 2 voices."));
    }

    #[tokio::test]
    async fn the_test_fails_without_any_service_or_with_a_broken_one() {
        let invalid =
            || ResponseTemplate::new(400).set_body_json(error(400, "API key not valid. Please pass a valid API key."));
        let refused = tested(invalid(), invalid()).await.unwrap_err();
        assert_eq!(refused.code, ErrorCode::InvalidApiKey);
        assert!(refused.hint.unwrap().contains("Cloud Text-to-Speech API"));
        let broken = tested(languages(), ResponseTemplate::new(503)).await.unwrap_err();
        assert_eq!(broken.code, ErrorCode::ProviderFailed);
    }

    #[tokio::test]
    async fn a_missing_or_impossible_key_is_reported_before_any_request() {
        for (key, code) in [("", ErrorCode::MissingApiKey), ("AIza\u{200b}x", ErrorCode::InvalidApiKey)] {
            let mut config = config(None);
            config.key = Some(Secret::new(key));
            assert_eq!(GoogleCloud.translator(&config, None).err().unwrap().code, code);
            assert_eq!(GoogleCloud.synthesizer(&config, None).err().unwrap().code, code);
        }
    }

    #[test]
    fn the_descriptor_uses_lingua_codes() {
        for service in GoogleCloud.descriptor().services {
            assert!(service.languages.iter().all(|l| LANGUAGES.iter().any(|known| known.code == l)));
        }
    }
}
