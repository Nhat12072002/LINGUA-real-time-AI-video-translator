//! One HTTP path for all cloud providers: timeouts, retries, cancellation and
//! errors a user can act on.

use crate::network::{system_proxy, tls_error};
use lingua_types::{AppError, AppResult, ErrorCode};
use reqwest::header::LOCATION;
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde_json::Value;
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// Longest wait before a retry. Live subtitles are worthless after that.
const MAX_RETRY_WAIT: Duration = Duration::from_secs(4);
/// Longest time for a new connection. It is shorter than every time that the user
/// can choose for an answer, so that a network without a way out always counts as
/// offline, and never as a slow provider.
const CONNECT_LIMIT: Duration = Duration::from_secs(4);
/// Error texts are cut to this length before they reach the user.
const MAX_DETAIL: usize = 240;
/// Shown instead of an error page, which is made for a browser.
const WEB_PAGE: &str =
    "A web page came back instead of an answer, for example from a firewall, a proxy or a wrong address.";

/// HTTP access for one connection. Cloning shares the connection pool.
#[derive(Clone)]
pub struct Http {
    client: reqwest::Client,
    provider: String,
    timeout: Duration,
    max_retries: u8,
    /// False for a server that was set up without a key.
    has_key: bool,
    /// What the user can do when the provider refuses access.
    key_advice: String,
}

/// Creates the client that all connections share.
pub fn shared_client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .proxy(system_proxy())
        .connect_timeout(CONNECT_LIMIT)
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
            has_key: true,
            key_advice: "Check the key and what it is allowed to do.".into(),
        }
    }

    /// For a provider about whose keys LINGUA knows more.
    pub fn with_key_advice(self, advice: impl Into<String>) -> Self {
        Self { key_advice: advice.into(), ..self }
    }

    /// For a server that was set up without a key. It may want one after all.
    pub fn without_key(self) -> Self {
        let advice = "If the server needs a key, enter it in the settings of LINGUA, under this provider.";
        Self { has_key: false, ..self.with_key_advice(advice) }
    }

    pub fn provider(&self) -> &str {
        &self.provider
    }

    /// Sends a request and returns the successful response.
    ///
    /// `build` is called again for every attempt, because a multipart body can be
    /// sent only once. The timeout covers all attempts until the response starts.
    /// Use [`Http::json`] or [`Http::next_chunk`] to read the body with a limit.
    pub async fn send(
        &self,
        method: Method,
        url: &str,
        cancel: &CancellationToken,
        build: impl Fn(RequestBuilder) -> RequestBuilder,
    ) -> AppResult<Response> {
        let deadline = self.deadline();
        let mut attempt = 0;
        loop {
            let request = build(self.client.request(method.clone(), url));
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(AppError::cancelled()),
                r = tokio::time::timeout_at(deadline, request.send()) => r,
            };
            let (error, wait) = match result {
                Err(_) => return Err(self.timeout_error()),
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
            if give_up || wait > MAX_RETRY_WAIT || Instant::now() + wait >= deadline {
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
            .with_hint(format!("Check the address and the model. ({e})"))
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

    /// When LINGUA gives up an answer that begins now.
    pub fn deadline(&self) -> Instant {
        Instant::now() + self.timeout
    }

    /// Whether the user wants a new attempt after a short disturbance, and there is time for one.
    pub fn may_try_again(&self, deadline: Instant) -> bool {
        self.max_retries > 0 && Instant::now() < deadline
    }

    /// Next piece of a streamed body, or `None` at its end. Every piece has as much time as a whole answer.
    pub async fn next_chunk(&self, response: &mut Response, cancel: &CancellationToken) -> AppResult<Option<Vec<u8>>> {
        self.next_chunk_until(self.deadline(), response, cancel).await
    }

    /// The same for a body that has to be complete in time.
    pub async fn next_chunk_until(
        &self,
        deadline: Instant,
        response: &mut Response,
        cancel: &CancellationToken,
    ) -> AppResult<Option<Vec<u8>>> {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(AppError::cancelled()),
            r = tokio::time::timeout_at(deadline, response.chunk()) => match r {
                Err(_) => Err(self.timeout_error()),
                Ok(Err(e)) => Err(self.transport_error(&e)),
                Ok(Ok(c)) => Ok(c.map(|b| b.to_vec())),
            },
        }
    }

    fn timeout_error(&self) -> AppError {
        AppError::new(ErrorCode::Timeout, format!("{} did not answer in time.", self.provider)).with_hint(
            "If this happens often, choose a faster model, or raise \"Give up after\" in the settings of LINGUA, under this provider.",
        )
    }

    fn transport_error(&self, error: &reqwest::Error) -> AppError {
        if let Some(reason) = tls_error(error) {
            let message = format!("The secure connection to {} failed.", self.provider);
            return AppError::new(ErrorCode::ProviderFailed, message)
                .with_hint(format!(
                    "Check the date of this computer and the certificate of the server. Windows says: {reason}"
                ))
                .retryable(true);
        }
        // This comes before the check for the time, because connecting has a time limit of
        // its own. When it is over, the provider was not slow: nothing at all came back.
        if error.is_connect() {
            return AppError::new(ErrorCode::Offline, format!("{} cannot be reached.", self.provider))
                .with_hint("Check the internet connection, or the address of your server.");
        }
        if error.is_timeout() {
            return self.timeout_error();
        }
        // For example a server that has just closed a connection which was idle for a while.
        AppError::new(ErrorCode::ProviderFailed, format!("The connection to {} broke off.", self.provider))
            .with_hint("Try again. If this happens often, check the internet connection, or your server.")
            .retryable(true)
    }

    /// LINGUA does not follow a redirect, so the user has to enter the new address.
    fn redirect_error(&self, response: &Response) -> AppError {
        let here = response.url();
        let target = response.headers().get(LOCATION).and_then(|l| here.join(l.to_str().ok()?).ok());
        let hint = match target.map(|url| url.origin()).filter(|origin| *origin != here.origin()) {
            // The rest of the address may be private.
            Some(origin) => {
                format!("If that is your server, enter an address that starts with {}.", origin.ascii_serialization())
            }
            None => "Check the address, also the part after the name of the server.".to_owned(),
        };
        AppError::new(ErrorCode::ProviderFailed, format!("{} redirects LINGUA to another address.", self.provider))
            .with_hint(hint)
    }

    async fn status_error(&self, response: Response) -> AppError {
        let status = response.status();
        if status.is_redirection() {
            return self.redirect_error(&response);
        }
        let body = tokio::time::timeout(Duration::from_secs(3), response.bytes()).await;
        let body = body.ok().and_then(Result::ok).unwrap_or_default();
        self.explain(status, &Reason::read(&body))
    }

    fn explain(&self, status: StatusCode, reason: &Reason) -> AppError {
        let name = &self.provider;
        let said = reason.text();
        let used_up = reason.mentions(&["insufficient_quota", "quota_exceeded", "dailylimit", "daily limit"]);
        let unpaid = |message: String| {
            AppError::new(ErrorCode::QuotaExceeded, message)
                .with_hint("Look at your account on the website of the provider, or choose another provider.")
        };
        let no_credit = || unpaid(format!("The {name} account has no credit left."));
        let too_fast = || {
            AppError::new(ErrorCode::RateLimited, format!("{name} asks LINGUA to slow down."))
                .with_hint("Wait a moment. If this happens often, choose a larger plan, or another provider.")
        };
        let refused = |what: &str| {
            AppError::new(ErrorCode::InvalidApiKey, format!("{name} {what}")).with_hint(self.key_advice.as_str())
        };
        let error = match status.as_u16() {
            // Google answers an invalid key with 400.
            400 if reason.mentions(&["api key"]) && self.has_key => refused("rejected the API key."),
            400 if reason.mentions(&["api key"]) => missing_key(name),
            401 if !self.has_key => missing_key(name),
            403 if !self.has_key => refused("refused access."),
            401 | 403 if used_up => no_credit(),
            403 if reason.mentions(&["ratelimit", "rate limit"]) => too_fast(),
            // The key is right, but the account or the key is limited.
            401 | 403 if reason.mentions(&["permission", "not_available", "subscription", "disabled", "blocked"]) => {
                refused("does not allow this with your API key.")
            }
            // Also the answer to a country or a network that the provider does not serve.
            403 if !said.is_empty() => refused("refused access."),
            401 | 403 => refused("rejected the API key."),
            402 => unpaid(format!("{name} asks for a payment or for another plan.")),
            // DeepL's code for an exhausted plan.
            456 => no_credit(),
            429 if used_up || reason.mentions(&["billing", "payment", "credit"]) => no_credit(),
            // 529 means overloaded.
            429 | 529 => too_fast(),
            408 | 504 => self.timeout_error(),
            404 => AppError::new(ErrorCode::NotFound, format!("{name} does not know this address or model."))
                .with_hint("Check the address and the model name."),
            500.. => AppError::new(ErrorCode::ProviderFailed, format!("{name} has a temporary problem."))
                .with_hint("Try again later, or choose another provider for now.")
                .retryable(true),
            _ if said.is_empty() => AppError::new(ErrorCode::ProviderFailed, format!("{name} refused the request."))
                .with_hint(format!("It gave no reason. Check the address and the model. ({status})")),
            _ => AppError::new(ErrorCode::ProviderFailed, format!("{name} refused the request.")),
        };
        // The provider knows best what is wrong, so its words come before the advice of LINGUA.
        let hint = match &error.hint {
            _ if said.is_empty() => return error,
            None => said,
            Some(advice) => format!("{}. {advice}", said.trim_end_matches('.')),
        };
        error.with_hint(hint)
    }
}

/// Asks for a key that was never entered.
pub(crate) fn missing_key(provider: &str) -> AppError {
    AppError::new(ErrorCode::MissingApiKey, format!("{provider} needs an API key."))
        .with_hint("Enter the key in the settings of LINGUA, under this provider.")
}

fn retry_after(response: &Response) -> Option<Duration> {
    let seconds: f32 = response.headers().get("retry-after")?.to_str().ok()?.trim().parse().ok()?;
    (seconds.is_finite() && seconds >= 0.0).then(|| Duration::from_secs_f32(seconds.min(3600.0)))
}

/// What a provider says about an error, in any of the known formats.
#[derive(Debug, Default, PartialEq)]
struct Reason {
    /// For programs, for example `insufficient_quota`.
    code: String,
    /// For people.
    message: String,
}

/// Why a provider stopped in the middle of an answer. `event` is the last thing that it said.
pub fn reason(event: &[u8]) -> String {
    Reason::read(event).text()
}

impl Reason {
    fn read(body: &[u8]) -> Self {
        let Ok(json) = serde_json::from_slice::<Value>(body) else {
            let raw = String::from_utf8_lossy(body);
            let message = if raw.trim_start().starts_with('<') { WEB_PAGE.to_owned() } else { shown(raw.trim()) };
            return Self { message, ..Self::default() };
        };
        // Gemini puts its error into a list.
        let json = json.get(0).unwrap_or(&json);
        let first =
            |paths: &[&str]| paths.iter().find_map(|path| json.pointer(path).and_then(Value::as_str)).map(shown);
        // Servers made with FastAPI name the refused field at the end of a path like ["body", "voice"].
        let field = || json.pointer("/detail/0/loc")?.as_array()?.iter().rev().find_map(Value::as_str).map(shown);
        Self {
            code: first(&[
                "/error/code",
                "/error/errors/0/reason",
                "/error/type",
                "/error/status",
                "/detail/code",
                "/detail/status",
            ])
            .or_else(field)
            .unwrap_or_default(),
            message: first(&["/error/message", "/message", "/detail/message", "/detail/0/msg", "/detail", "/error"])
                .unwrap_or_default(),
        }
    }

    fn mentions(&self, words: &[&str]) -> bool {
        let (code, message) = (self.code.to_lowercase(), self.message.to_lowercase());
        words.iter().any(|w| code.contains(w) || message.contains(w))
    }

    fn text(&self) -> String {
        match (self.message.as_str(), self.code.as_str()) {
            ("", other) | (other, "") => other.to_owned(),
            (message, code) => format!("{message} ({code})"),
        }
    }
}

/// Text that may reach the user: without keys and not too long.
fn shown(text: &str) -> String {
    let mut text = hide_keys(text);
    if let Some((end, _)) = text.char_indices().nth(MAX_DETAIL) {
        text.truncate(end);
        text.push('…');
    }
    text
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
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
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

    #[tokio::test]
    async fn a_refused_encryption_is_not_a_missing_connection() {
        let server = MockServer::start().await;
        let error = http(0)
            .send(Method::GET, &server.uri().replace("http:", "https:"), &CancellationToken::new(), |r| r)
            .await
            .unwrap_err();
        assert_eq!((error.code, error.retryable), (ErrorCode::ProviderFailed, true), "{error:?}");
        assert_eq!(error.message, "The secure connection to TestAI failed.");
        let hint = error.hint.unwrap();
        assert!(hint.contains("certificate") && hint.contains("os error"), "{hint}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_connection_that_is_never_made_means_offline_and_not_slow() {
        // Takes the connection, but never answers the greeting of the encryption.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/x", silent.local_addr().unwrap());
        // The shortest time that the user can choose. A second attempt would not fit into it.
        let http = Http::new(shared_client().unwrap(), "TestAI", 5_000, 2);
        let error = http.send(Method::GET, &url, &CancellationToken::new(), |r| r).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::Offline, "{error:?}");
    }

    #[tokio::test]
    async fn a_connection_that_breaks_off_is_replaced_at_once() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/x", listener.local_addr().unwrap());
        // Takes every request, but answers only the third one.
        tokio::spawn(async move {
            for answer in ["", "", "HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n"] {
                let (mut stream, _) = listener.accept().await.unwrap();
                assert!(stream.read(&mut [0; 1024]).await.unwrap() > 0);
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        let get = async |retries| {
            let http = Http::new(shared_client().unwrap(), "TestAI", 20_000, retries);
            http.send(Method::GET, &url, &CancellationToken::new(), |r| r).await
        };
        let error = get(0).await.unwrap_err();
        assert_eq!(error.message, "The connection to TestAI broke off.");
        assert_eq!((error.code, error.retryable), (ErrorCode::ProviderFailed, true));
        assert!(get(1).await.is_ok());
    }

    #[tokio::test]
    async fn all_attempts_together_take_no_longer_than_the_chosen_time() {
        let get = async |answer: ResponseTemplate| {
            let server = MockServer::start().await;
            Mock::given(method("GET")).respond_with(answer).mount(&server).await;
            let http = Http { timeout: Duration::from_millis(600), ..http(5) };
            let started = std::time::Instant::now();
            let error = get(&http, &server, &CancellationToken::new()).await.unwrap_err();
            assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
            (error.code, server.received_requests().await.unwrap().len())
        };
        let slow = ResponseTemplate::new(200).set_delay(Duration::from_secs(5));
        let (slow, failing) = tokio::join!(get(slow), get(ResponseTemplate::new(503)));
        assert_eq!(slow, (ErrorCode::Timeout, 1));
        // The second pause would end too late, so the problem is reported at once.
        assert_eq!(failing, (ErrorCode::ProviderFailed, 2));
    }

    #[tokio::test]
    async fn a_moved_server_names_its_new_address_and_nothing_private() {
        for (location, hint) in [
            (
                "https://nas.local:8443/v1/x?token=secret",
                "If that is your server, enter an address that starts with https://nas.local:8443.",
            ),
            ("/login?token=secret", "Check the address, also the part after the name of the server."),
        ] {
            let server = MockServer::start().await;
            let answer = ResponseTemplate::new(308).insert_header("location", location);
            Mock::given(method("GET")).respond_with(answer).mount(&server).await;
            let error = get(&http(2), &server, &CancellationToken::new()).await.unwrap_err();
            assert_eq!((error.code, error.retryable), (ErrorCode::ProviderFailed, false));
            assert_eq!(error.message, "TestAI redirects LINGUA to another address.");
            assert_eq!(error.hint.as_deref(), Some(hint));
            assert_eq!(server.received_requests().await.unwrap().len(), 1);
        }
    }

    #[test]
    fn reads_the_error_formats_of_all_providers() {
        for (body, want) in [
            (
                r#"{"error":{"message":"No such model","type":"invalid_request_error"}}"#,
                "No such model (invalid_request_error)",
            ),
            (
                r#"{"error":{"code":403,"message":"It is off","status":"PERMISSION_DENIED"}}"#,
                "It is off (PERMISSION_DENIED)",
            ),
            (r#"{"message":"Quota exceeded"}"#, "Quota exceeded"),
            (
                r#"{"detail":{"code":"voice_not_found","status":"old","message":"No voice"}}"#,
                "No voice (voice_not_found)",
            ),
            (r#"{"error":"model not found"}"#, "model not found"),
            (r#"[{"error":{"code":400,"message":"Wrong key","status":"INVALID"}}]"#, "Wrong key (INVALID)"),
            (r#"{"detail":[{"loc":["body","voice"],"msg":"Field required"}]}"#, "Field required (voice)"),
            (r#"{"detail":[{"loc":["body","messages",0],"msg":"Too long"}]}"#, "Too long (messages)"),
            ("<html>Bad gateway</html>", WEB_PAGE),
            ("plain text", "plain text"),
            ("", ""),
        ] {
            assert_eq!(Reason::read(body.as_bytes()).text(), want);
        }
        let long = Reason::read("word ".repeat(100).as_bytes()).text();
        assert!(long.ends_with('…') && long.chars().count() == MAX_DETAIL + 1, "{long}");
    }

    #[test]
    fn refusals_are_told_apart() {
        use ErrorCode::*;
        let http = http(0);
        for (status, body, code, said) in [
            (401, "", InvalidApiKey, "Check the key"),
            (
                401,
                r#"{"detail":{"code":"invalid_api_key","message":"Invalid API key"}}"#,
                InvalidApiKey,
                "Check the key",
            ),
            (
                401,
                r#"{"detail":{"code":"missing_permissions","message":"The API key is missing voices_read"}}"#,
                InvalidApiKey,
                "voices_read",
            ),
            (
                401,
                r#"{"detail":{"status":"quota_exceeded","message":"0 credits remaining"}}"#,
                QuotaExceeded,
                "0 credits",
            ),
            (
                403,
                r#"{"error":{"code":403,"message":"Daily Limit Exceeded","errors":[{"reason":"dailyLimitExceeded"}]}}"#,
                QuotaExceeded,
                "Daily Limit",
            ),
            (403, r#"{"error":{"code":403,"message":"User Rate Limit Exceeded"}}"#, RateLimited, "Rate Limit"),
            (
                403,
                r#"{"error":{"code":403,"message":"The API is disabled in this project","status":"PERMISSION_DENIED"}}"#,
                InvalidApiKey,
                "disabled in this project",
            ),
            (400, r#"{"error":{"code":400,"message":"API key not valid"}}"#, InvalidApiKey, "not valid"),
            (400, r#"[{"error":{"code":400,"message":"API key not valid"}}]"#, InvalidApiKey, "not valid"),
            (
                402,
                r#"{"detail":{"code":"payment_required","message":"Needs the plan Creator"}}"#,
                QuotaExceeded,
                "Creator",
            ),
            (404, r#"{"error":"model not found"}"#, NotFound, "model name"),
            (456, "", QuotaExceeded, "your account"),
            (422, r#"{"error":"bad field"}"#, ProviderFailed, "bad field"),
        ] {
            let error = http.explain(StatusCode::from_u16(status).unwrap(), &Reason::read(body.as_bytes()));
            assert_eq!(error.code, code, "{status} {body}");
            assert!(error.hint.as_deref().unwrap_or_default().contains(said), "{status} {body}: {error:?}");
        }
    }

    #[test]
    fn every_error_says_what_to_do() {
        let http = http(0);
        for status in [400, 401, 402, 403, 404, 405, 408, 413, 422, 429, 456, 500, 503, 504, 529] {
            let status = StatusCode::from_u16(status).unwrap();
            let silent = http.explain(status, &Reason::default());
            assert!(silent.hint.is_some(), "{status}: {silent:?}");
            let reason = Reason { message: "Because of this".into(), ..Default::default() };
            let hint = http.explain(status, &reason).hint.unwrap();
            assert!(hint.starts_with("Because of this"), "{status}: {hint}");
        }
        assert!(http.timeout_error().hint.is_some());
    }

    #[test]
    fn the_words_of_the_provider_come_before_the_advice() {
        let http = http(0).with_key_advice("Check the region.");
        let abroad = r#"{"error":{"code":"unsupported_country","message":"Country not supported."}}"#;
        let web_page = format!("{WEB_PAGE} Check the region.");
        for (status, body, message, hint) in [
            (401, "", "TestAI rejected the API key.", "Check the region."),
            (403, "", "TestAI rejected the API key.", "Check the region."),
            (401, r#"{"message":"No."}"#, "TestAI rejected the API key.", "No. Check the region."),
            (403, abroad, "TestAI refused access.", "Country not supported. (unsupported_country). Check the region."),
            (403, "<!DOCTYPE html>", "TestAI refused access.", web_page.as_str()),
            (
                404,
                r#"{"error":"model not found"}"#,
                "TestAI does not know this address or model.",
                "model not found. Check the address and the model name.",
            ),
        ] {
            let error = http.explain(StatusCode::from_u16(status).unwrap(), &Reason::read(body.as_bytes()));
            assert_eq!((error.message.as_str(), error.hint.as_deref()), (message, Some(hint)));
        }
    }

    #[test]
    fn a_server_without_a_key_is_not_said_to_reject_one() {
        let http = http(0).without_key();
        for (status, body, code, message) in [
            (400, r#"{"error":"API key not valid"}"#, ErrorCode::MissingApiKey, "TestAI needs an API key."),
            (401, "", ErrorCode::MissingApiKey, "TestAI needs an API key."),
            (401, r#"{"error":"Invalid API key"}"#, ErrorCode::MissingApiKey, "TestAI needs an API key."),
            (403, "", ErrorCode::InvalidApiKey, "TestAI refused access."),
            (403, r#"{"error":"Permission denied"}"#, ErrorCode::InvalidApiKey, "TestAI refused access."),
        ] {
            let error = http.explain(StatusCode::from_u16(status).unwrap(), &Reason::read(body.as_bytes()));
            assert_eq!((error.code, error.message.as_str()), (code, message));
            assert!(error.hint.unwrap().ends_with("in the settings of LINGUA, under this provider."));
        }
    }
}
