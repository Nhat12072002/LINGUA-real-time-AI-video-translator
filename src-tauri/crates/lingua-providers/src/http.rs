//! One HTTP path for all cloud providers: timeouts, retries, cancellation and
//! errors a user can act on.

use lingua_types::{AppError, AppResult, ErrorCode};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde_json::Value;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Longest wait before a retry. Live subtitles are worthless after that.
const MAX_RETRY_WAIT: Duration = Duration::from_secs(4);
/// Error texts are cut to this length before they reach the user.
const MAX_DETAIL: usize = 240;

/// HTTP access for one connection. Cloning shares the connection pool.
#[derive(Clone)]
pub struct Http {
    client: reqwest::Client,
    provider: String,
    timeout: Duration,
    max_retries: u8,
}

/// Creates the client that all connections share.
pub fn shared_client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .pool_idle_timeout(Duration::from_secs(90))
        .tcp_nodelay(true)
        .user_agent(concat!("LINGUA/", env!("CARGO_PKG_VERSION")))
        // A redirect could carry an API key to another host.
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| AppError::internal(format!("The network client could not start: {e}")))
}

impl Http {
    pub fn new(client: reqwest::Client, provider: impl Into<String>, timeout_ms: u32, max_retries: u8) -> Self {
        Self {
            client,
            provider: provider.into(),
            timeout: Duration::from_millis(timeout_ms.clamp(1_000, 120_000) as u64),
            max_retries: max_retries.min(5),
        }
    }

    pub fn provider(&self) -> &str {
        &self.provider
    }

    /// Sends a request and returns the successful response.
    ///
    /// `build` is called again for every attempt, because a multipart body can be
    /// sent only once. The timeout covers the time until the response starts.
    /// Use [`Http::json`] or [`Http::next_chunk`] to read the body with a limit.
    pub async fn send(
        &self,
        method: Method,
        url: &str,
        cancel: &CancellationToken,
        build: impl Fn(RequestBuilder) -> RequestBuilder,
    ) -> AppResult<Response> {
        let mut attempt = 0;
        loop {
            let request = build(self.client.request(method.clone(), url));
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(AppError::cancelled()),
                r = tokio::time::timeout(self.timeout, request.send()) => r,
            };
            let (error, wait) = match result {
                Err(_) => (self.timeout_error(), None),
                Ok(Err(e)) => (self.transport_error(&e), None),
                Ok(Ok(response)) if response.status().is_success() => return Ok(response),
                Ok(Ok(response)) => {
                    let wait = retry_after(&response);
                    (self.status_error(response).await, wait)
                }
            };
            // An offline computer does not come back within a second, and the
            // engine watches the connection itself.
            let give_up = !error.retryable || error.code == ErrorCode::Offline || attempt >= self.max_retries;
            let wait = wait.unwrap_or_else(|| Duration::from_millis(250 << attempt.min(5)));
            if give_up || wait > MAX_RETRY_WAIT {
                return Err(error);
            }
            attempt += 1;
            tokio::select! {
                _ = cancel.cancelled() => return Err(AppError::cancelled()),
                _ = tokio::time::sleep(wait) => {}
            }
        }
    }

    /// Reads a complete JSON body.
    pub async fn json<T: serde::de::DeserializeOwned>(
        &self,
        response: Response,
        cancel: &CancellationToken,
    ) -> AppResult<T> {
        let body = self.bytes(response, cancel).await?;
        serde_json::from_slice(&body).map_err(|e| {
            AppError::new(
                ErrorCode::InvalidResponse,
                format!("{} sent an answer that LINGUA does not understand.", self.provider),
            )
            .with_hint(format!("Check the endpoint and the model. ({e})"))
        })
    }

    pub async fn bytes(&self, response: Response, cancel: &CancellationToken) -> AppResult<Vec<u8>> {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(AppError::cancelled()),
            r = tokio::time::timeout(self.timeout, response.bytes()) => match r {
                Err(_) => Err(self.timeout_error()),
                Ok(Err(e)) => Err(self.transport_error(&e)),
                Ok(Ok(b)) => Ok(b.to_vec()),
            },
        }
    }

    /// Next piece of a streamed body, or `None` at its end.
    pub async fn next_chunk(&self, response: &mut Response, cancel: &CancellationToken) -> AppResult<Option<Vec<u8>>> {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(AppError::cancelled()),
            r = tokio::time::timeout(self.timeout, response.chunk()) => match r {
                Err(_) => Err(self.timeout_error()),
                Ok(Err(e)) => Err(self.transport_error(&e)),
                Ok(Ok(c)) => Ok(c.map(|b| b.to_vec())),
            },
        }
    }

    fn timeout_error(&self) -> AppError {
        AppError::new(ErrorCode::Timeout, format!("{} did not answer in time.", self.provider))
    }

    fn transport_error(&self, error: &reqwest::Error) -> AppError {
        if error.is_timeout() {
            return self.timeout_error();
        }
        if error.is_connect() || error.is_request() {
            return AppError::new(ErrorCode::Offline, format!("{} cannot be reached.", self.provider))
                .with_hint("Check the internet connection, or the address of your server.");
        }
        AppError::new(ErrorCode::ProviderFailed, format!("The connection to {} broke off.", self.provider))
            .retryable(true)
    }

    async fn status_error(&self, response: Response) -> AppError {
        let status = response.status();
        let body = tokio::time::timeout(Duration::from_secs(3), response.bytes()).await;
        let body = body.ok().and_then(Result::ok).unwrap_or_default();
        self.explain(status, &error_detail(&body))
    }

    fn explain(&self, status: StatusCode, detail: &str) -> AppError {
        let name = &self.provider;
        let lower = detail.to_lowercase();
        let no_credit =
            ["insufficient_quota", "quota_exceeded", "billing", "payment", "credit"].iter().any(|w| lower.contains(w));
        let error = match status.as_u16() {
            // Google answers an invalid key with 400.
            400 if lower.contains("api key") => {
                AppError::new(ErrorCode::InvalidApiKey, format!("{name} rejected the API key."))
            }
            401 | 403 => AppError::new(ErrorCode::InvalidApiKey, format!("{name} rejected the API key."))
                .with_hint("Check the key and what it is allowed to do."),
            // 456 is DeepL's code for an exhausted plan.
            402 | 456 => AppError::new(ErrorCode::QuotaExceeded, format!("The {name} account has no credit left.")),
            429 if no_credit => {
                AppError::new(ErrorCode::QuotaExceeded, format!("The {name} account has no credit left."))
            }
            // 529 means overloaded.
            429 | 529 => AppError::new(ErrorCode::RateLimited, format!("{name} asks LINGUA to slow down.")),
            408 | 504 => self.timeout_error(),
            404 => AppError::new(ErrorCode::ProviderFailed, format!("{name} does not know this address or model."))
                .with_hint("Check the endpoint and the model name."),
            500.. => {
                AppError::new(ErrorCode::ProviderFailed, format!("{name} has a temporary problem.")).retryable(true)
            }
            _ => AppError::new(ErrorCode::ProviderFailed, format!("{name} refused the request.")),
        };
        match (error.hint.is_some(), detail.is_empty()) {
            (false, false) => error.with_hint(detail.to_owned()),
            _ => error,
        }
    }
}

fn retry_after(response: &Response) -> Option<Duration> {
    let seconds: f32 = response.headers().get("retry-after")?.to_str().ok()?.trim().parse().ok()?;
    (seconds.is_finite() && seconds >= 0.0).then(|| Duration::from_secs_f32(seconds.min(3600.0)))
}

/// Finds the human readable part in the error formats of the known providers.
fn error_detail(body: &[u8]) -> String {
    let text = match serde_json::from_slice::<Value>(body) {
        Ok(json) => {
            let pick = |path: &str| json.pointer(path).and_then(Value::as_str);
            let code = pick("/error/code").or_else(|| pick("/error/type")).or_else(|| pick("/detail/status"));
            let message =
                ["/error/message", "/message", "/detail/message", "/detail", "/error"].iter().find_map(|p| pick(p));
            match (code, message) {
                (Some(c), Some(m)) => format!("{m} ({c})"),
                (Some(t), None) | (None, Some(t)) => t.to_owned(),
                (None, None) => String::new(),
            }
        }
        Err(_) => {
            let raw = String::from_utf8_lossy(body);
            if raw.trim_start().starts_with('<') { String::new() } else { raw.trim().to_owned() }
        }
    };
    hide_keys(&text).chars().take(MAX_DETAIL).collect()
}

/// Some providers repeat a part of the key in the error text.
fn hide_keys(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
            let key_like = bare.len() >= 20 && bare.chars().any(|c| c.is_ascii_digit()) && !bare.contains("://");
            if key_like || word.contains("sk-") || word.contains("AIza") || word.contains("***") {
                "[hidden]"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn http(retries: u8) -> Http {
        Http::new(shared_client().unwrap(), "TestAI", 1_000, retries)
    }

    async fn get(http: &Http, server: &MockServer, cancel: &CancellationToken) -> AppResult<Response> {
        http.send(Method::GET, &format!("{}/x", server.uri()), cancel, |r| r).await
    }

    #[tokio::test]
    async fn retries_a_temporary_problem_and_succeeds() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/x"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET")).and(path("/x")).respond_with(ResponseTemplate::new(200)).mount(&server).await;
        assert!(get(&http(2), &server, &CancellationToken::new()).await.is_ok());
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_rejected_key_is_not_retried_and_not_repeated() {
        let server = MockServer::start().await;
        let body = r#"{"error":{"message":"Incorrect API key provided: sk-proj-abc123def456ghi789","code":"invalid_api_key"}}"#;
        Mock::given(method("GET")).respond_with(ResponseTemplate::new(401).set_body_string(body)).mount(&server).await;
        let error = get(&http(3), &server, &CancellationToken::new()).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidApiKey);
        assert!(!format!("{error:?}").contains("abc123"));
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn an_empty_account_is_told_apart_from_a_rate_limit() {
        for (body, code) in [
            (
                r#"{"error":{"message":"You exceeded your current quota","code":"insufficient_quota"}}"#,
                ErrorCode::QuotaExceeded,
            ),
            (r#"{"error":{"message":"Too many requests","type":"requests"}}"#, ErrorCode::RateLimited),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(429).set_body_string(body))
                .mount(&server)
                .await;
            assert_eq!(get(&http(0), &server, &CancellationToken::new()).await.unwrap_err().code, code);
        }
    }

    #[tokio::test]
    async fn a_long_retry_wait_fails_at_once() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "60"))
            .mount(&server)
            .await;
        let started = std::time::Instant::now();
        assert_eq!(get(&http(3), &server, &CancellationToken::new()).await.unwrap_err().code, ErrorCode::RateLimited);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn slow_and_unreachable_servers_and_cancellation_are_distinct() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(5)))
            .mount(&server)
            .await;
        assert_eq!(get(&http(0), &server, &CancellationToken::new()).await.unwrap_err().code, ErrorCode::Timeout);

        // Windows needs about two seconds to report a closed port.
        let patient = Http::new(shared_client().unwrap(), "TestAI", 10_000, 0);
        let offline = patient.send(Method::GET, "http://127.0.0.1:9/x", &CancellationToken::new(), |r| r).await;
        assert_eq!(offline.unwrap_err().code, ErrorCode::Offline);

        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(get(&http(0), &server, &cancel).await.unwrap_err().is_cancelled());
    }

    #[test]
    fn reads_the_error_formats_of_all_providers() {
        for (body, want) in [
            (
                r#"{"error":{"message":"No such model","type":"invalid_request_error"}}"#,
                "No such model (invalid_request_error)",
            ),
            (r#"{"message":"Quota exceeded"}"#, "Quota exceeded"),
            (r#"{"detail":{"status":"voice_not_found","message":"No voice"}}"#, "No voice (voice_not_found)"),
            (r#"{"error":"model not found"}"#, "model not found"),
            ("<html>Bad gateway</html>", ""),
            ("plain text", "plain text"),
            ("", ""),
        ] {
            assert_eq!(error_detail(body.as_bytes()), want);
        }
    }
}
