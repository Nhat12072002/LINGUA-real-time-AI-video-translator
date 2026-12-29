//! A stand-in for OpenAI and its relatives.

use super::server::Server;
use crate::contract::ConnectionConfig;
use crate::http::shared_client;
use lingua_types::{Connection, ConnectionStatus, ProviderKind, Secret, ServiceModels};
use serde_json::Value;
use std::time::Duration;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub fn config(endpoint: Option<&str>, key: Option<&str>) -> ConnectionConfig {
    ConnectionConfig {
        connection: Connection {
            id: "c1".into(),
            kind: ProviderKind::OpenAiCompatible,
            name: "My server".into(),
            endpoint: endpoint.map(Into::into),
            region: None,
            timeout_ms: 10_000,
            max_retries: 0,
            models: ServiceModels::default(),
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

pub struct Fake {
    pub mock: MockServer,
}

impl Fake {
    pub async fn start() -> Self {
        Self { mock: MockServer::start().await }
    }

    pub fn config(&self) -> ConnectionConfig {
        config(Some(&self.mock.uri()), Some("test-key"))
    }

    pub async fn get(&self, at: &str, status: u16, body: &str) {
        let answer = ResponseTemplate::new(status).set_body_raw(body, "application/json");
        Mock::given(method("GET")).and(path(at)).respond_with(answer).mount(&self.mock).await;
    }

    /// Answers with `status` until `times` requests have arrived. Mounted first, used first.
    pub async fn post_times(&self, at: &str, times: u64, status: u16, body: &str) {
        let answer = ResponseTemplate::new(status).set_body_raw(body, "application/json");
        Mock::given(method("POST")).and(path(at)).respond_with(answer).up_to_n_times(times).mount(&self.mock).await;
    }

    pub async fn post(&self, at: &str, body: &str) {
        self.post_raw(at, body.as_bytes(), "application/json").await;
    }

    pub async fn post_raw(&self, at: &str, body: &[u8], mime: &str) {
        let answer = ResponseTemplate::new(200).set_body_raw(body, mime);
        Mock::given(method("POST")).and(path(at)).respond_with(answer).mount(&self.mock).await;
    }

    /// Answers only the first request. Mounted first, used first.
    pub async fn post_raw_once(&self, at: &str, body: &[u8], mime: &str) {
        let answer = ResponseTemplate::new(200).set_body_raw(body, mime);
        Mock::given(method("POST")).and(path(at)).respond_with(answer).up_to_n_times(1).mount(&self.mock).await;
    }

    pub async fn post_slow(&self, at: &str) {
        let answer = ResponseTemplate::new(200).set_delay(Duration::from_secs(30));
        Mock::given(method("POST")).and(path(at)).respond_with(answer).mount(&self.mock).await;
    }

    pub async fn bodies(&self) -> Vec<Vec<u8>> {
        self.mock.received_requests().await.unwrap().into_iter().map(|r| r.body).collect()
    }

    pub async fn json_bodies(&self) -> Vec<Value> {
        self.bodies().await.iter().map(|b| serde_json::from_slice(b).unwrap()).collect()
    }
}

pub async fn compatible() -> (Server, Fake) {
    let fake = Fake::start().await;
    (Server::new(&fake.config(), true).unwrap(), fake)
}
