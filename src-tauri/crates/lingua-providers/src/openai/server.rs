//! What all services of one account or server share: address, key, errors, the
//! list of models, and the memory of what the server does not accept.

use crate::contract::ConnectionConfig;
use crate::http::Http;
use crate::network::is_loopback;
use lingua_types::{AppError, AppResult, ErrorCode};
use reqwest::header::{AUTHORIZATION, HeaderValue};
use reqwest::{Method, RequestBuilder, Response, Url};
use serde::Deserialize;
use serde_json::Value;
use std::future::Future;
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;

pub const OPENAI_ENDPOINT: &str = "https://api.openai.com/v1";

pub struct Server {
    pub http: Http,
    /// OpenAI itself, or an address of the same protocol.
    pub compatible: bool,
    pub connection_id: String,
    pub name: String,
    base: String,
    /// `None` for a server that needs no key.
    authorization: Option<HeaderValue>,
}

impl Server {
    pub fn new(config: &ConnectionConfig, compatible: bool) -> AppResult<Self> {
        let base = base_address(config, compatible)?;
        let is_open = compatible && config.key.as_ref().is_none_or(|k| k.is_empty());
        let (http, authorization) = match is_open {
            true => (config.http().without_key(), None),
            false => (config.http(), Some(config.key_header("Bearer ")?)),
        };
        Ok(Self {
            http,
            compatible,
            connection_id: config.connection.id.clone(),
            name: config.connection.name.clone(),
            base,
            authorization,
        })
    }

    /// Never tries twice. For work that is outdated by the time of a second attempt.
    pub fn impatient_http(config: &ConnectionConfig) -> Http {
        let c = &config.connection;
        Http::new(config.client.clone(), c.name.clone(), c.timeout_ms, 0)
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base)
    }

    /// Address without the version, where some servers have an interface of their own.
    pub fn root(&self) -> Option<&str> {
        self.base.strip_suffix("/v1")
    }

    pub fn authorize(&self, request: RequestBuilder) -> RequestBuilder {
        match &self.authorization {
            Some(value) => request.header(AUTHORIZATION, value),
            None => request,
        }
    }

    pub async fn post(&self, url: &str, body: &Value, cancel: &CancellationToken) -> AppResult<Response> {
        self.http.send(Method::POST, url, cancel, |r| self.authorize(r).json(body)).await
    }

    pub async fn get(&self, url: &str, cancel: &CancellationToken) -> AppResult<Response> {
        self.http.send(Method::GET, url, cancel, |r| self.authorize(r)).await
    }

    pub async fn models(&self, cancel: &CancellationToken) -> AppResult<Vec<ListedModel>> {
        let response = self.get(&self.url("models"), cancel).await?;
        let list: ModelList = self.http.json(response, cancel).await?;
        Ok(list.data.unwrap_or_default())
    }

    pub fn invalid(&self, what: &str) -> AppError {
        AppError::new(ErrorCode::InvalidResponse, format!("{} {what}", self.name))
    }
}

/// Checks the address, because a typing error would otherwise look like a network problem.
fn base_address(config: &ConnectionConfig, compatible: bool) -> AppResult<String> {
    let name = &config.connection.name;
    let text = config.endpoint(if compatible { "" } else { OPENAI_ENDPOINT });
    if text.is_empty() {
        return Err(AppError::new(ErrorCode::ProviderNotConfigured, format!("{name} has no address yet."))
            .with_hint("Enter the address of the server, for example http://localhost:11434/v1."));
    }
    let url = Url::parse(&text).ok().filter(|u| matches!(u.scheme(), "http" | "https") && u.has_host());
    let Some(url) = url else {
        return Err(AppError::new(ErrorCode::InvalidInput, format!("The address of {name} is not valid."))
            .with_hint("It must start with http:// or https://, for example http://localhost:11434/v1."));
    };
    if !compatible && url.scheme() == "http" && !is_loopback(&url) {
        return Err(AppError::new(ErrorCode::InvalidInput, format!("The address of {name} is not secure."))
            .with_hint("Use an address that starts with https://, so that nobody can read the API key."));
    }
    // People often copy only the first part of the address.
    Ok(if url.path() == "/" { format!("{text}/v1") } else { text })
}

#[derive(Deserialize)]
struct ModelList {
    /// Ollama sends `null` when no model is installed. A missing field is an
    /// error, because then the answer came from something else.
    #[serde(deserialize_with = "Option::deserialize")]
    data: Option<Vec<ListedModel>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListedModel {
    pub id: String,
    #[serde(default)]
    pub created: Option<f64>,
    /// `YYYY-MM-DD`, only sent by OpenAI.
    #[serde(default)]
    pub shutdown_date: Option<String>,
}

/// Optional parameters that the server refused. One service object remembers
/// them, so that only the first line pays for the discovery.
#[derive(Default)]
pub struct Refused(Mutex<Vec<&'static str>>);

/// The optional parameters that may be used for one attempt.
#[derive(Clone)]
pub struct Allowed(Vec<&'static str>);

impl Allowed {
    pub fn has(&self, name: &str) -> bool {
        self.0.contains(&name)
    }

    pub fn without(mut self, name: &str) -> Self {
        self.0.retain(|allowed| *allowed != name);
        self
    }
}

impl Refused {
    /// Calls `attempt` with the optional parameters in `wanted`. When the server
    /// refuses the request, it is repeated without the parameters that the error
    /// names, or without all of them.
    pub async fn adapt<T, F>(&self, wanted: Vec<&'static str>, attempt: impl Fn(Allowed) -> F) -> AppResult<T>
    where
        F: Future<Output = AppResult<T>>,
    {
        let mut refused = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut first_error = None;
        loop {
            let left: Vec<_> = wanted.iter().copied().filter(|w| !refused.contains(w)).collect();
            let error = match attempt(Allowed(left.clone())).await {
                Ok(value) => {
                    if first_error.is_some() {
                        let mut known = self.0.lock().unwrap_or_else(|e| e.into_inner());
                        refused.retain(|r| !known.contains(r));
                        tracing::info!("the server works without these parameters: {refused:?}");
                        known.append(&mut refused);
                    }
                    return Ok(value);
                }
                Err(e) => e,
            };
            let is_refusal = error.code == ErrorCode::ProviderFailed && !error.retryable;
            if !is_refusal {
                return Err(error);
            }
            if left.is_empty() {
                // The first error is about the request as it was meant.
                return Err(first_error.unwrap_or(error));
            }
            let hint = error.hint.as_deref().unwrap_or_default();
            let named: Vec<_> = left.iter().copied().filter(|name| hint.contains(name)).collect();
            refused.extend(if named.is_empty() || first_error.is_some() { left } else { named });
            first_error.get_or_insert(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openai::testing::{compatible, config};

    #[test]
    fn addresses_are_completed_and_checked() {
        let base = |endpoint: &str, compatible| base_address(&config(Some(endpoint), None), compatible);
        assert_eq!(base("http://localhost:11434", true).unwrap(), "http://localhost:11434/v1");
        assert_eq!(base("https://api.groq.com/openai/v1/", true).unwrap(), "https://api.groq.com/openai/v1");
        assert_eq!(base("https://eu.api.openai.com/v1", false).unwrap(), "https://eu.api.openai.com/v1");
        assert_eq!(base("", false).unwrap(), OPENAI_ENDPOINT);
        for (endpoint, compatible, code) in [
            ("", true, ErrorCode::ProviderNotConfigured),
            ("localhost:11434", true, ErrorCode::InvalidInput),
            ("my server", true, ErrorCode::InvalidInput),
            ("ftp://host/v1", true, ErrorCode::InvalidInput),
            ("http://api.openai.com/v1", false, ErrorCode::InvalidInput),
        ] {
            let error = base(endpoint, compatible).unwrap_err();
            assert_eq!(error.code, code, "{endpoint}");
            assert!(error.hint.is_some());
        }
    }

    #[test]
    fn only_openai_needs_a_key() {
        let keyless = config(Some("http://localhost:1/v1"), None);
        assert!(Server::new(&keyless, true).is_ok());
        assert_eq!(Server::new(&keyless, false).err().unwrap().code, ErrorCode::MissingApiKey);
        assert!(Server::new(&config(Some("http://localhost:1/v1"), Some("")), true).is_ok());
    }

    #[test]
    fn a_key_with_an_invisible_character_is_named_before_any_request() {
        let pasted = config(Some("http://localhost:1/v1"), Some("sk-abc\u{200b}def"));
        for compatible in [true, false] {
            let error = Server::new(&pasted, compatible).err().unwrap();
            assert_eq!(error.code, ErrorCode::InvalidApiKey);
        }
    }

    #[tokio::test]
    async fn refused_parameters_are_dropped_and_remembered() {
        let refused = Refused::default();
        let server = |rejects: &'static [&'static str], names: bool| {
            move |allowed: Allowed| async move {
                match rejects.iter().find(|r| allowed.has(r)) {
                    Some(r) => Err(AppError::new(ErrorCode::ProviderFailed, "Refused.").with_hint(if names {
                        format!("{r} is unknown")
                    } else {
                        String::new()
                    })),
                    None => Ok(allowed.0),
                }
            }
        };
        let picky = server(&["a"], true);
        assert_eq!(refused.adapt(vec!["a", "b", "c"], picky).await.unwrap(), ["b", "c"]);
        // Now "a" is not even tried, and an error without a name costs everything.
        let silent = server(&["a", "b"], false);
        assert!(refused.adapt(vec!["a", "b", "c"], silent).await.unwrap().is_empty());
        assert_eq!(*refused.0.lock().unwrap(), ["a", "b", "c"]);
    }

    #[tokio::test]
    async fn errors_without_a_cure_are_reported_and_not_remembered() {
        let refused = Refused::default();
        let count = std::cell::Cell::new(0);
        let error = refused
            .adapt(vec!["a"], |_| {
                count.set(count.get() + 1);
                let hint = format!("attempt {}", count.get());
                async move { Err::<(), _>(AppError::new(ErrorCode::ProviderFailed, "Refused.").with_hint(hint)) }
            })
            .await
            .unwrap_err();
        assert_eq!((error.hint.as_deref(), count.get()), (Some("attempt 1"), 2));
        assert!(refused.0.lock().unwrap().is_empty());

        count.set(0);
        let offline = refused.adapt(vec!["a"], |_| {
            count.set(count.get() + 1);
            async { Err::<(), _>(AppError::new(ErrorCode::Offline, "Offline.")) }
        });
        assert_eq!(offline.await.unwrap_err().code, ErrorCode::Offline);
        assert_eq!(count.get(), 1);
    }

    #[tokio::test]
    async fn a_server_without_models_has_an_empty_list() {
        let (server, mock) = compatible().await;
        mock.get("/v1/models", 200, r#"{"object":"list","data":null}"#).await;
        assert!(server.models(&CancellationToken::new()).await.unwrap().is_empty());
    }
}
