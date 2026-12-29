//! Translation with chat completions, the one interface that OpenAI and all
//! compatible servers share.

use super::server::{Allowed, Refused, Server};
use super::stream::EventReader;
use crate::contract::{ShowDraft, TranslationRequest, Translator};
use crate::{http, prompt};
use async_trait::async_trait;
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode};
use reqwest::Response;
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const EFFORT: &str = "reasoning_effort";
const TEMPERATURE: &str = "temperature";
const STORE: &str = "store";
const STREAM: &str = "stream";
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
    Capabilities { streaming: true, context: true, glossary: true, styles: true, ..Default::default() }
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
    /// The last answer began with thoughts that nothing marks as such, see [`prompt::has_unmarked_thoughts`].
    thinks_aloud: AtomicBool,
}

impl ChatTranslator {
    pub fn new(server: Server, model: String) -> Self {
        Self { server, model, refused: Refused::default(), thinks_aloud: AtomicBool::default() }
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
        if allowed.has(STREAM) {
            body[STREAM] = true.into();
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
        show: Option<&ShowDraft>,
    ) -> AppResult<Choice> {
        let url = self.server.url("chat/completions");
        let deadline = self.server.http.deadline();
        let mut response = self.server.post(&url, &self.body(request, &allowed), cancel).await?;
        // Not every server does what it is asked for.
        if let Some(show) = show.filter(|_| comes_in_pieces(&response)) {
            match self.assemble(response, request, cancel, show).await {
                // Like every other request, this one is repeated after a short disturbance. The new answer
                // comes in one piece, and what is on the screen stays until then.
                Err(error) if error.retryable && self.server.http.may_try_again(deadline) => {
                    tracing::info!(%error, "the translation is asked for once more");
                }
                result => return result,
            }
            response = self.server.post(&url, &self.body(request, &allowed.without(STREAM)), cancel).await?;
        }
        let completion: Completion = self.server.http.json(response, cancel).await?;
        let choice = completion.choices.unwrap_or_default().into_iter().next();
        choice.ok_or_else(|| self.server.invalid("sent no translation."))
    }

    /// Puts the pieces of an answer together, and shows what is there so far.
    async fn assemble(
        &self,
        mut response: Response,
        request: &TranslationRequest,
        cancel: &CancellationToken,
        show: &ShowDraft,
    ) -> AppResult<Choice> {
        let broken = |what| self.server.invalid(what).retryable(true);
        let (mut events, mut answer) = (EventReader::default(), Choice::default());
        // Signs of life and thoughts do not give the server more time.
        let deadline = self.server.http.deadline();
        let mut is_over = false;
        while !is_over {
            let bytes = self.server.http.next_chunk_until(deadline, &mut response, cancel).await?;
            is_over = bytes.is_none();
            let mut has_grown = false;
            // The last event may come without the end of its line.
            events.feed(bytes.as_deref().unwrap_or(b"\n"), |data| {
                if data == EventReader::DONE {
                    is_over = true;
                    answer.finish_reason.get_or_insert_with(|| "stop".into());
                    return Ok(());
                }
                let unknown = |_| broken("sent an answer that LINGUA does not understand.");
                let piece: Completion = serde_json::from_slice(data).map_err(unknown)?;
                if piece.error.is_some() {
                    return Err(broken("stopped in the middle of the translation.").with_hint(http::reason(data)));
                }
                for piece in piece.choices.unwrap_or_default() {
                    has_grown |= answer.append(piece);
                }
                Ok(())
            })?;
            let text = answer.message.as_ref().and_then(|message| message.content.as_deref());
            let is_shown = |text: &&str| {
                has_grown && (!self.thinks_aloud.load(Ordering::Relaxed) || prompt::has_unmarked_thoughts(text))
            };
            if let Some(text) = text.filter(is_shown).and_then(|text| prompt::clean_beginning(text, request)) {
                show(&text);
            }
        }
        // Half a sentence must not pass for a translation.
        if answer.finish_reason.is_none() {
            return Err(broken("broke off in the middle of the translation."));
        }
        // Only an answer that was read to its very end leaves the connection open for the next line.
        tokio::spawn(tokio::time::timeout(Duration::from_secs(1), async move {
            while let Ok(Some(_)) = response.chunk().await {}
        }));
        Ok(answer)
    }

    async fn answer(
        &self,
        request: &TranslationRequest,
        cancel: &CancellationToken,
        show: Option<&ShowDraft>,
    ) -> AppResult<String> {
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
        // OpenAI refuses this for some models to an account whose owner is not verified.
        if show.is_some() {
            wanted.push(STREAM);
        }
        let choice = self.refused.adapt(wanted, |allowed| self.attempt(request, allowed, cancel, show)).await?;
        let reason = choice.finish_reason.as_deref();
        let message = choice.message.unwrap_or_default();
        if message.refusal.is_some_and(|why| !why.is_empty()) || reason == Some("content_filter") {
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
        let text = message.content.unwrap_or_default();
        self.thinks_aloud.store(prompt::has_unmarked_thoughts(&text), Ordering::Relaxed);
        prompt::clean_answer(&text, request)
    }
}

fn comes_in_pieces(response: &Response) -> bool {
    let mime = response.headers().get(CONTENT_TYPE).and_then(|mime| mime.to_str().ok());
    mime.is_some_and(|mime| mime.starts_with("text/event-stream"))
}

#[async_trait]
impl Translator for ChatTranslator {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }

    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String> {
        self.answer(request, cancel, None).await
    }

    async fn translate_live(
        &self,
        request: &TranslationRequest,
        cancel: &CancellationToken,
        show: ShowDraft,
    ) -> AppResult<String> {
        self.answer(request, cancel, Some(&show)).await
    }
}

/// A whole answer, or a piece of one.
#[derive(Deserialize)]
struct Completion {
    choices: Option<Vec<Choice>>,
    error: Option<Value>,
}

#[derive(Deserialize, Default)]
struct Choice {
    /// The whole answer. Some servers send all of it so far beside every piece.
    message: Option<Message>,
    /// What a piece adds to the answer.
    delta: Option<Message>,
    finish_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct Message {
    content: Option<String>,
    refusal: Option<String>,
}

impl Choice {
    /// Adds the next piece to this answer. True when there is more text now.
    fn append(&mut self, piece: Self) -> bool {
        self.finish_reason = piece.finish_reason.or(self.finish_reason.take());
        let begins_anew = piece.delta.is_none();
        let Some(more) = piece.delta.or(piece.message) else { return false };
        let join = |text: &mut Option<String>, more: Option<String>| {
            let Some(more) = more else { return false };
            let text = text.get_or_insert_default();
            if begins_anew {
                text.clear();
            }
            text.push_str(&more);
            !more.is_empty()
        };
        let answer = self.message.get_or_insert_default();
        join(&mut answer.refusal, more.refusal);
        join(&mut answer.content, more.content)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Fake, config};
    use super::*;
    use crate::contract::ConnectionConfig;
    use lingua_types::TranslationStyle;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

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

    /// Translates while the text is shown.
    async fn watch(translator: &ChatTranslator) -> (AppResult<String>, Vec<String>) {
        let shown = Arc::new(Mutex::new(vec![]));
        let show = {
            let shown = shown.clone();
            Arc::new(move |text: &str| shown.lock().unwrap().push(text.to_owned()))
        };
        let result = translator.translate_live(&request(), &CancellationToken::new(), show).await;
        (result, std::mem::take(&mut *shown.lock().unwrap()))
    }

    const EVENTS: &str = "text/event-stream; charset=utf-8";

    /// A server that sends its answer by hand.
    async fn by_hand() -> (TcpListener, ChatTranslator) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let server = Server::new(&config(Some(&address), None), true).unwrap();
        (listener, ChatTranslator::new(server, "m".into()))
    }

    /// Tries once more after a short disturbance.
    fn patient(mut config: ConnectionConfig) -> ChatTranslator {
        config.connection.max_retries = 1;
        ChatTranslator::new(Server::new(&config, true).unwrap(), "m".into())
    }

    /// The head of an answer whose end the server announces itself.
    const CHUNKS: &str = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n";

    fn chunk(text: &str) -> Vec<u8> {
        format!("{:x}\r\n{text}\r\n", text.len()).into_bytes()
    }

    async fn read_request(stream: &mut TcpStream) {
        let mut request = vec![];
        while !request.ends_with(b"}") {
            assert!(stream.read_buf(&mut request).await.unwrap() > 0, "the connection is closed");
        }
    }

    /// Waits for a request and promises an answer in pieces.
    async fn begin(listener: &TcpListener) -> TcpStream {
        let (mut stream, _) = listener.accept().await.unwrap();
        assert!(stream.read(&mut [0; 4_096]).await.unwrap() > 0);
        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
        stream.write_all(head.as_bytes()).await.unwrap();
        stream
    }

    #[tokio::test]
    async fn a_translation_is_shown_while_it_is_written() {
        // The answer comes in two pieces, and the first one ends inside an event.
        let (listener, translator) = by_hand().await;
        let (go_on, wait) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            let mut stream = begin(&listener).await;
            let start = ": ping\n\n\
                data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\",\"refusal\":null},\"finish_reason\":null}]}\n\n\
                data: {\"choices\":[{\"delta\":{\"content\":\"\\\"Anh \"}}]}\n\ndata: {\"choi";
            stream.write_all(start.as_bytes()).await.unwrap();
            wait.await.unwrap();
            let rest = "ces\":[{\"delta\":{\"content\":\"biết.\\\"\"}}]}\r\n\r\n\
                data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
                data: {\"choices\":[],\"usage\":{}}\n\ndata: [DONE]\n\n";
            stream.write_all(rest.as_bytes()).await.unwrap();
            stream
        });
        let (first, seen) = (Mutex::new(Some(go_on)), Arc::new(Mutex::new(vec![])));
        let show = {
            let seen = seen.clone();
            Arc::new(move |text: &str| {
                seen.lock().unwrap().push(text.to_owned());
                // The rest is only sent after the beginning was seen.
                if let Some(go_on) = first.lock().unwrap().take() {
                    go_on.send(()).unwrap();
                }
            })
        };
        let text = translator.translate_live(&request(), &CancellationToken::new(), show).await.unwrap();
        assert_eq!(text, "Anh biết.");
        assert_eq!(*seen.lock().unwrap(), ["Anh", "Anh biết."]);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn signs_of_life_give_no_more_time() {
        let (listener, translator) = by_hand().await;
        let server = tokio::spawn(async move {
            let mut stream = begin(&listener).await;
            while stream.write_all(b": keep-alive\n\n").await.is_ok() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        let (result, _) = tokio::time::timeout(Duration::from_secs(20), watch(&translator)).await.unwrap();
        assert_eq!(result.unwrap_err().code, ErrorCode::Timeout);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn an_answer_may_name_all_its_text_beside_the_new_one() {
        let fake = Fake::start().await;
        let pieces = r#"data: {"choices":[{"message":{"content":"Anh"},"delta":{"content":"Anh"},"finish_reason":null}]}

data: {"choices":[{"message":{"content":"Anh biết."},"delta":{"content":" biết."},"finish_reason":"stop"}]}

data: {"choices":null}
"#;
        let whole = r#"data: {"choices":[{"message":{"content":"Anh biết."},"delta":null,"finish_reason":"stop"}]}"#;
        for (body, count) in [(pieces, 2), (whole, 1)] {
            fake.mock.reset().await;
            fake.post_raw(PATH, body.as_bytes(), EVENTS).await;
            let (text, shown) = watch(&translator(&fake, true, "m")).await;
            assert_eq!(text.unwrap(), "Anh biết.", "{body}");
            assert!((1..=count).contains(&shown.len()), "{shown:?}");
        }
        fake.mock.reset().await;
        fake.post(PATH, r#"{"choices":[{"message":{"content":"Anh biết."},"delta":{"content":"."}}]}"#).await;
        assert_eq!(translate(&fake, true, "m").await.unwrap(), "Anh biết.");
    }

    #[tokio::test]
    async fn thoughts_that_nothing_marks_are_shown_once_at_most() {
        let (listener, translator) = by_hand().await;
        let server = tokio::spawn(async move {
            let mut streams = vec![];
            for _ in 0..2 {
                let mut stream = begin(&listener).await;
                for piece in ["Okay, the user", " wants this.</think>\\n\\nAnh", " biết."] {
                    let event = format!("data: {{\"choices\":[{{\"delta\":{{\"content\":\"{piece}\"}}}}]}}\n\n");
                    stream.write_all(event.as_bytes()).await.unwrap();
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                stream.write_all(b"data: [DONE]\n\n").await.unwrap();
                streams.push(stream);
            }
            streams
        });
        assert_eq!(watch(&translator).await.0.unwrap(), "Anh biết.");
        let (text, shown) = watch(&translator).await;
        assert_eq!(text.unwrap(), "Anh biết.");
        assert!(!shown.is_empty() && shown.iter().all(|text| "Anh biết.".starts_with(text)), "{shown:?}");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn only_a_translation_that_is_shown_comes_in_pieces() {
        let fake = Fake::start().await;
        fake.post(PATH, GOOD).await;
        let translator = translator(&fake, false, "gpt-6-luna");
        translator.translate(&request(), &CancellationToken::new()).await.unwrap();
        // This server ignores the wish.
        let (text, shown) = watch(&translator).await;
        assert_eq!((text.unwrap().as_str(), shown.len()), ("Anh biết.", 0));
        let wishes: Vec<_> = fake.json_bodies().await.iter().map(|body| body.get("stream").cloned()).collect();
        assert_eq!(wishes, [None, Some(json!(true))]);
    }

    #[tokio::test]
    async fn an_account_that_may_not_stream_gets_whole_answers() {
        let fake = Fake::start().await;
        let refusal = r#"{"error":{"message":"Your organization must be verified to stream this model.","param":"stream","code":"unsupported_value"}}"#;
        fake.post_times(PATH, 1, 400, refusal).await;
        fake.post(PATH, GOOD).await;
        let translator = translator(&fake, false, "gpt-6-luna");
        for _ in 0..2 {
            assert_eq!(watch(&translator).await.0.unwrap(), "Anh biết.");
        }
        let bodies = fake.json_bodies().await;
        assert_eq!(bodies.len(), 3, "the second line must not pay again");
        assert!(bodies[1..].iter().all(|body| body.get("stream").is_none() && body["store"] == false));
    }

    #[tokio::test]
    async fn half_an_answer_is_an_error() {
        let piece = r#"data: {"choices":[{"delta":{"content":"Anh"}}]}"#;
        for (rest, code, hint) in [
            ("", ErrorCode::InvalidResponse, None),
            (r#"data: {"error":{"message":"Overloaded","code":502}}"#, ErrorCode::InvalidResponse, Some("Overloaded")),
            ("data: {", ErrorCode::InvalidResponse, None),
            (
                r#"data: {"choices":[{"delta":{},"finish_reason":"length"}]}"#,
                ErrorCode::InvalidResponse,
                Some("Choose a model that answers without long reasoning."),
            ),
            (
                r#"data: {"choices":[{"delta":{"refusal":"No."},"finish_reason":"stop"}]}"#,
                ErrorCode::ProviderFailed,
                Some("Choose another translation model if this happens often."),
            ),
        ] {
            let fake = Fake::start().await;
            fake.post_raw(PATH, format!("{piece}\n\n{rest}").as_bytes(), EVENTS).await;
            let (result, shown) = watch(&translator(&fake, true, "m")).await;
            let error = result.unwrap_err();
            assert_eq!((error.code, error.hint.as_deref()), (code, hint), "{rest}");
            assert_eq!((shown.len(), fake.bodies().await.len()), (1, 1), "{rest}");
        }
    }

    #[tokio::test]
    async fn a_translation_that_breaks_off_is_asked_for_once_more() {
        let piece = r#"data: {"choices":[{"delta":{"content":"Anh"}}]}"#;
        for rest in ["", r#"data: {"error":{"message":"Overloaded","code":502}}"#, "data: {"] {
            let fake = Fake::start().await;
            fake.post_raw_once(PATH, format!("{piece}\n\n{rest}").as_bytes(), EVENTS).await;
            fake.post(PATH, GOOD).await;
            let (text, shown) = watch(&patient(fake.config())).await;
            assert_eq!((text.unwrap().as_str(), shown.len()), ("Anh biết.", 1), "{rest}");
            let wishes: Vec<_> = fake.json_bodies().await.iter().map(|body| body.get("stream").cloned()).collect();
            assert_eq!(wishes, [Some(json!(true)), None], "the second answer comes in one piece");
        }
    }

    #[tokio::test]
    async fn a_connection_that_is_lost_does_not_cost_a_translation() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let translator = patient(config(Some(&format!("http://{}", listener.local_addr().unwrap())), None));
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            read_request(&mut stream).await;
            stream.write_all(CHUNKS.as_bytes()).await.unwrap();
            stream.write_all(&chunk("data: {\"choices\":[{\"delta\":{\"content\":\"Anh\"}}]}\n\n")).await.unwrap();
            drop(stream);
            let (mut stream, _) = listener.accept().await.unwrap();
            read_request(&mut stream).await;
            let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length:";
            stream.write_all(format!("{head} {}\r\n\r\n{GOOD}", GOOD.len()).as_bytes()).await.unwrap();
            stream
        });
        assert_eq!(watch(&translator).await.0.unwrap(), "Anh biết.");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn the_next_line_uses_the_same_connection() {
        let (listener, translator) = by_hand().await;
        let (ended, mut end) = tokio::sync::mpsc::channel(2);
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            for _ in 0..2 {
                read_request(&mut stream).await;
                stream.write_all(CHUNKS.as_bytes()).await.unwrap();
                let answer = "data: {\"choices\":[{\"delta\":{\"content\":\"Anh biết.\"}}]}\n\ndata: [DONE]\n\n";
                stream.write_all(&chunk(answer)).await.unwrap();
                // Many servers end the answer a moment after its last word.
                tokio::time::sleep(Duration::from_millis(20)).await;
                stream.write_all(b"0\r\n\r\n").await.unwrap();
                ended.send(()).await.unwrap();
            }
        });
        for _ in 0..2 {
            assert_eq!(watch(&translator).await.0.unwrap(), "Anh biết.");
            end.recv().await.unwrap();
            // The translator reads the end between these steps, also when the computer has no time for this test.
            for _ in 0..5 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        server.await.unwrap();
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
