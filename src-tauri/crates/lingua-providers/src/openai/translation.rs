//! Translation with chat completions, the one interface that OpenAI and all
//! compatible servers share.

use super::server::{Allowed, Refused, Server};
use crate::contract::{TranslationRequest, Translator};
use crate::prompt;
use async_trait::async_trait;
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const EFFORT: &str = "reasoning_effort";
const TEMPERATURE: &str = "temperature";
const STORE: &str = "store";
/// OpenAI replaced `max_tokens`, but only the old name works on every other server.
const LIMIT: &str = "max_completion_tokens";
const OLD_LIMIT: &str = "max_tokens";
/// Room for models that think before they answer. Thoughts count as output.
const THINKING_TOKENS: u32 = 2_000;

/// OpenAI models that can answer without thinking first, as documented on their
/// pages. The name must match completely, because variants differ.
const NO_THINKING: [&str; 12] = [
    "gpt-6-luna",
    "gpt-6.1-terra",
    "gpt-6-sol",
    "gpt-5.6-luna",
    "gpt-5.6-terra",
    "gpt-5.6-sol",
    "gpt-5.5",
    "gpt-5.4",
    "gpt-5.4-mini",
    "gpt-5.4-nano",
    "gpt-5.2",
    "gpt-5.1",
];

pub fn capabilities() -> Capabilities {
    Capabilities { context: true, glossary: true, styles: true, ..Default::default() }
}

/// The least thinking a model allows, or `None` for models that do not know the parameter.
fn lowest_effort(model: &str) -> Option<&'static str> {
    // Resellers put the maker in front, for example "openai/gpt-oss-20b".
    let name = model.rsplit('/').next().unwrap_or(model).to_lowercase();
    if NO_THINKING.contains(&name.as_str()) {
        return Some("none");
    }
    if ["gpt-4", "gpt-3", "chat-latest", "chatgpt"].iter().any(|old| name.starts_with(old)) {
        return None;
    }
    let always_thinks = ["gpt-", "o1", "o3", "o4", "muse-spark"].iter().any(|n| name.starts_with(n));
    Some(if always_thinks { "low" } else { "none" })
}

pub struct ChatTranslator {
    server: Server,
    model: String,
    refused: Refused,
}

impl ChatTranslator {
    pub fn new(server: Server, model: String) -> Self {
        Self { server, model, refused: Refused::default() }
    }

    fn body(&self, request: &TranslationRequest, allowed: &Allowed) -> Value {
        let mut body = json!({ "model": self.model, "messages": prompt::messages(request) });
        let effort = lowest_effort(&self.model);
        if let Some(effort) = effort.filter(|_| allowed.has(EFFORT)) {
            body[EFFORT] = effort.into();
        }
        if allowed.has(TEMPERATURE) {
            body[TEMPERATURE] = 0.into();
        }
        if allowed.has(STORE) {
            body[STORE] = false.into();
        }
        // A compatible server may let its model think whatever the request says.
        let thinks = self.server.compatible || effort == Some("low");
        let limit = prompt::output_limit(&request.text) + if thinks { THINKING_TOKENS } else { 0 };
        for name in [LIMIT, OLD_LIMIT].into_iter().filter(|n| allowed.has(n)) {
            body[name] = limit.into();
        }
        body
    }

    async fn attempt(
        &self,
        request: &TranslationRequest,
        allowed: Allowed,
        cancel: &CancellationToken,
    ) -> AppResult<Completion> {
        let url = self.server.url("chat/completions");
        let response = self.server.post(&url, &self.body(request, &allowed), cancel).await?;
        self.server.http.json(response, cancel).await
    }
}

#[async_trait]
impl Translator for ChatTranslator {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }

    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String> {
        let mut wanted = match self.server.compatible {
            true => vec![OLD_LIMIT],
            // Without this, an account can be set up to keep every request.
            false => vec![LIMIT, STORE],
        };
        let effort = lowest_effort(&self.model);
        if effort.is_some() {
            wanted.push(EFFORT);
        }
        // OpenAI refuses a temperature for models that think.
        if effort != Some("low") {
            wanted.push(TEMPERATURE);
        }
        let completion = self.refused.adapt(wanted, |allowed| self.attempt(request, allowed, cancel)).await?;
        let choice =
            completion.choices.into_iter().next().ok_or_else(|| self.server.invalid("sent no translation."))?;
        let reason = choice.finish_reason.as_deref();
        if choice.message.refusal.is_some() || reason == Some("content_filter") {
            let message = format!("{} declined to translate this line.", self.server.name);
            return Err(AppError::new(ErrorCode::ProviderFailed, message)
                .with_hint("Choose another translation model if this happens often."));
        }
        // The limit is far above any real translation, so the text is a loop or a fragment.
        if reason == Some("length") {
            return Err(self
                .server
                .invalid("did not finish the translation.")
                .with_hint("Choose a model that answers without long reasoning."));
        }
        prompt::clean_answer(&choice.message.content.unwrap_or_default(), request)
    }
}

#[derive(Deserialize)]
struct Completion {
    #[serde(default)]
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Message,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
    refusal: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::super::testing::Fake;
    use super::*;
    use lingua_types::TranslationStyle;

    const PATH: &str = "/v1/chat/completions";
    const GOOD: &str =
        r#"{"choices":[{"message":{"role":"assistant","content":"\"Anh biết.\""},"finish_reason":"stop"}]}"#;

    fn request() -> TranslationRequest {
        TranslationRequest {
            text: "I know.".into(),
            source_language: Some("en".into()),
            target_language: "vi".into(),
            style: TranslationStyle::Cinematic,
            speaker: Some("Han".into()),
            context: vec![],
            glossary: vec![],
        }
    }

    fn translator(fake: &Fake, compatible: bool, model: &str) -> ChatTranslator {
        ChatTranslator::new(Server::new(&fake.config(), compatible).unwrap(), model.into())
    }

    async fn translate(fake: &Fake, compatible: bool, model: &str) -> AppResult<String> {
        translator(fake, compatible, model).translate(&request(), &CancellationToken::new()).await
    }

    #[tokio::test]
    async fn openai_gets_a_private_request_without_thinking() {
        let fake = Fake::start().await;
        fake.post(PATH, GOOD).await;
        assert_eq!(translate(&fake, false, "gpt-6-luna").await.unwrap(), "Anh biết.");
        let mut body = fake.json_bodies().await.remove(0);
        let messages = body.as_object_mut().unwrap().remove("messages").unwrap();
        assert_eq!(messages, serde_json::to_value(prompt::messages(&request())).unwrap());
        assert_eq!(
            body,
            json!({
                "model": "gpt-6-luna",
                "reasoning_effort": "none",
                "temperature": 0,
                "store": false,
                "max_completion_tokens": 156
            })
        );
    }

    #[tokio::test]
    async fn a_model_that_always_thinks_gets_little_effort_and_more_room() {
        let fake = Fake::start().await;
        fake.post(PATH, GOOD).await;
        translate(&fake, false, "gpt-6.2-sol").await.unwrap();
        let body = &fake.json_bodies().await[0];
        assert_eq!((&body["reasoning_effort"], &body["max_completion_tokens"]), (&json!("low"), &json!(2_156)));
        assert!(body.get("temperature").is_none(), "OpenAI refuses it together with reasoning");
    }

    #[test]
    fn the_lowest_effort_fits_the_model() {
        for (model, want) in [
            ("gpt-6-luna", Some("none")),
            ("gpt-6-astra", Some("low")),
            ("gpt-7", Some("low")),
            ("gpt-4o-mini", None),
            ("openai/gpt-oss-20b", Some("low")),
            ("openai/gpt-6-luna", Some("none")),
            ("qwen/qwen3.8-27b", Some("none")),
            ("gemma4", Some("none")),
        ] {
            assert_eq!(lowest_effort(model), want, "{model}");
        }
    }

    #[tokio::test]
    async fn a_compatible_server_teaches_what_it_accepts() {
        let fake = Fake::start().await;
        let refusal = r#"{"error":{"message":"`reasoning_effort` is not supported with this model"}}"#;
        fake.post_times(PATH, 1, 400, refusal).await;
        fake.post(PATH, GOOD).await;
        let t = translator(&fake, true, "llama");
        for _ in 0..2 {
            t.translate(&request(), &CancellationToken::new()).await.unwrap();
        }
        let bodies = fake.json_bodies().await;
        assert_eq!(bodies.len(), 3, "the second line must not pay again");
        assert_eq!(bodies[0]["reasoning_effort"], "none");
        for body in &bodies[1..] {
            assert!(body.get("reasoning_effort").is_none() && body.get("store").is_none());
            assert_eq!((&body["temperature"], &body["max_tokens"]), (&json!(0), &json!(2_156)));
        }
    }

    #[tokio::test]
    async fn a_strict_server_gets_the_bare_request() {
        let fake = Fake::start().await;
        fake.post_times(PATH, 1, 422, r#"{"detail":[{"msg":"Extra inputs are not permitted"}]}"#).await;
        fake.post(PATH, GOOD).await;
        translate(&fake, true, "llama").await.unwrap();
        let keys: Vec<_> = fake.json_bodies().await[1].as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["messages", "model"]);
    }

    #[tokio::test]
    async fn a_server_that_names_the_refused_field_keeps_the_others() {
        let fake = Fake::start().await;
        let refusal = r#"{"detail":[{"loc":["body","temperature"],"msg":"Extra inputs are not permitted"}]}"#;
        fake.post_times(PATH, 1, 422, refusal).await;
        fake.post(PATH, GOOD).await;
        translate(&fake, true, "llama").await.unwrap();
        let bodies = fake.json_bodies().await;
        let optional = |body: &Value| body.as_object().unwrap().len() - 2;
        assert!(bodies[0].get("temperature").is_some() && bodies[1].get("temperature").is_none());
        assert_eq!(optional(&bodies[1]), optional(&bodies[0]) - 1);
    }

    #[tokio::test]
    async fn answers_without_a_translation_are_errors() {
        for (body, code) in [
            (r#"{"choices":[]}"#, ErrorCode::InvalidResponse),
            (r#"{"error":"Unexpected endpoint"}"#, ErrorCode::InvalidResponse),
            ("not json", ErrorCode::InvalidResponse),
            (r#"{"choices":[{"message":{"content":null},"finish_reason":"stop"}]}"#, ErrorCode::InvalidResponse),
            (r#"{"choices":[{"message":{"content":"Anh"},"finish_reason":"length"}]}"#, ErrorCode::InvalidResponse),
            (r#"{"choices":[{"message":{"content":null,"refusal":"No."}}]}"#, ErrorCode::ProviderFailed),
        ] {
            let fake = Fake::start().await;
            fake.post(PATH, body).await;
            assert_eq!(translate(&fake, true, "m").await.unwrap_err().code, code, "{body}");
        }
    }

    #[tokio::test]
    async fn a_wrong_key_is_reported_after_one_request() {
        let fake = Fake::start().await;
        fake.post_times(PATH, 9, 401, r#"{"error":{"message":"Incorrect API key provided"}}"#).await;
        assert_eq!(translate(&fake, false, "gpt-6-luna").await.unwrap_err().code, ErrorCode::InvalidApiKey);
        assert_eq!(fake.bodies().await.len(), 1);
    }

    #[tokio::test]
    async fn cancelling_ends_the_wait() {
        let fake = Fake::start().await;
        fake.post_slow(PATH).await;
        let cancel = CancellationToken::new();
        let t = translator(&fake, true, "m");
        let request = request();
        let stop = async {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            cancel.cancel();
        };
        let (result, ()) = tokio::join!(t.translate(&request, &cancel), stop);
        assert!(result.unwrap_err().is_cancelled());
    }
}
