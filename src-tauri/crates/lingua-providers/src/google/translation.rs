//! Cloud Translation, Basic edition. The Advanced edition needs the id of a project in every
//! address, and the Basic one needs only the key.

use super::Api;
use crate::contract::{ConnectionConfig, TranslationRequest, Translator};
use crate::terms::{self, Tag};
use async_trait::async_trait;
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode, ServiceKind, find_language};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

const ENDPOINT: &str = "https://translation.googleapis.com";
/// Users with a project can enter the full name of the translation LLM instead.
pub const DEFAULT_MODEL: &str = "nmt";

pub fn capabilities() -> Capabilities {
    Capabilities { glossary: true, ..Default::default() }
}

const GLOSSARY_TAG: Tag = Tag { name: "span", attributes: " translate=\"no\"" };

pub struct GoogleTranslator {
    api: Api,
    model: String,
}

impl GoogleTranslator {
    pub fn new(config: &ConnectionConfig, model: Option<&str>) -> AppResult<Self> {
        let model = config.model(ServiceKind::Translation, model, DEFAULT_MODEL);
        Ok(Self { api: Api::new(config, ENDPOINT, "Cloud Translation API")?, model })
    }

    /// Proves that the key may translate, without translating anything.
    pub async fn check(&self, cancel: &CancellationToken) -> AppResult<()> {
        let _: Answer<Languages> = self.api.get("/language/translate/v2/languages", cancel).await?;
        Ok(())
    }
}

#[derive(Serialize)]
struct Body<'a> {
    q: [&'a str; 1],
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'static str>,
    target: &'static str,
    format: &'static str,
    model: &'a str,
}

#[derive(Deserialize)]
struct Answer<T> {
    data: T,
}

#[derive(Deserialize)]
struct Languages {
    #[serde(rename = "languages")]
    _languages: Vec<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct Translations {
    translations: Vec<Translation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Translation {
    translated_text: String,
}

#[async_trait]
impl Translator for GoogleTranslator {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }

    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String> {
        let source = request.source_language.as_deref().map(|code| google_code(code, "from")).transpose()?;
        let target = google_code(&request.target_language, "into")?;
        // Only the HTML format has a way to protect a term. It also brings entities, so plain text
        // is the default.
        let marked = terms::mark(&request.text, &request.glossary, GLOSSARY_TAG);
        let (text, format) = match &marked {
            Some(marked) => (marked.text.as_str(), "html"),
            None => (request.text.as_str(), "text"),
        };
        let body = Body { q: [text], source, target, format, model: &self.model };
        let answer: Answer<Translations> = self.api.post("/language/translate/v2", &body, cancel).await?;
        let translated = answer.data.translations.into_iter().next().map(|t| t.translated_text).unwrap_or_default();
        let translated = match &marked {
            Some(marked) => marked.restore(&translated),
            None => translated.trim().to_owned(),
        };
        if translated.is_empty() {
            let provider = self.api.http.provider();
            return Err(AppError::new(ErrorCode::InvalidResponse, format!("{provider} sent an empty translation."))
                .with_hint("Translate the line again."));
        }
        Ok(translated)
    }
}

/// The standard model knows every language of LINGUA.
fn google_code(code: &str, direction: &str) -> AppResult<&'static str> {
    match find_language(code) {
        Some(l) if l.code == "zh-Hans" => Ok("zh-CN"),
        Some(l) if l.code == "zh-Hant" => Ok("zh-TW"),
        Some(l) => Ok(l.code),
        None => Err(AppError::new(
            ErrorCode::UnsupportedLanguage,
            format!("Google Cloud cannot translate {direction} {code}."),
        )
        .with_hint("Choose another language, or another service for the translation.")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::config;
    use super::*;
    use crate::terms::testing::term;
    use lingua_types::TranslationStyle;
    use serde_json::{Value, json};
    use std::time::Duration;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn request(text: &str, from: Option<&str>, to: &str) -> TranslationRequest {
        TranslationRequest {
            text: text.into(),
            source_language: from.map(Into::into),
            target_language: to.into(),
            style: TranslationStyle::Natural,
            speaker: None,
            context: vec![],
            glossary: vec![],
        }
    }

    async fn exchange(
        request: &TranslationRequest,
        model: Option<&str>,
        answer: ResponseTemplate,
    ) -> (AppResult<String>, Value) {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/language/translate/v2"))
            .and(header("x-goog-api-key", "AIza-test"))
            .respond_with(answer)
            .mount(&server)
            .await;
        let translator = GoogleTranslator::new(&config(Some(server.uri())), model).unwrap();
        let result = translator.translate(request, &CancellationToken::new()).await;
        let sent = server.received_requests().await.unwrap()[0].body_json().unwrap();
        (result, sent)
    }

    fn answer(text: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({ "data": { "translations": [{ "translatedText": text }] } }))
    }

    #[tokio::test]
    async fn a_line_without_terms_goes_out_as_plain_text() {
        let (result, sent) = exchange(&request("A & B", Some("en"), "zh-Hant"), None, answer("A & B &amp; ")).await;
        assert_eq!(result.unwrap(), "A & B &amp;", "plain text has no entities to decode");
        assert_eq!(
            sent,
            json!({ "q": ["A & B"], "source": "en", "target": "zh-TW", "format": "text", "model": "nmt" })
        );
    }

    #[tokio::test]
    async fn google_detects_an_unknown_language() {
        let llm = "projects/p/locations/global/models/general/translation-llm";
        let (_, sent) = exchange(&request("Hi", None, "zh-Hans"), Some(llm), answer("你好")).await;
        assert!(sent.get("source").is_none());
        assert_eq!((&sent["target"], &sent["model"]), (&json!("zh-CN"), &json!(llm)));
    }

    #[tokio::test]
    async fn glossary_terms_are_protected_and_entities_decoded() {
        let mut line = request("Hanoi isn't <far> from Hue", Some("en"), "vi");
        line.glossary = vec![term("Hanoi", "Hà Nội")];
        let translated = r#"<span translate="no" id="0">Hanoi</span> không &lt;xa&gt; Huế &quot;l&#39;est&quot;"#;
        let (result, sent) = exchange(&line, None, answer(translated)).await;
        assert_eq!(result.unwrap(), "Hà Nội không <xa> Huế \"l'est\"");
        assert_eq!(sent["format"], "html");
        assert_eq!(sent["q"], json!([r#"<span translate="no" id="0">Hanoi</span> isn't &lt;far&gt; from Hue"#]));
    }

    #[tokio::test]
    async fn refusals_and_empty_answers_are_errors() {
        let line = request("Hi", None, "vi");
        for (response, code) in [
            (ResponseTemplate::new(403), ErrorCode::InvalidApiKey),
            (ResponseTemplate::new(429), ErrorCode::RateLimited),
            (answer(" "), ErrorCode::InvalidResponse),
            (
                ResponseTemplate::new(200).set_body_json(json!({ "data": { "translations": [] } })),
                ErrorCode::InvalidResponse,
            ),
            (ResponseTemplate::new(200).set_body_string("<html>"), ErrorCode::InvalidResponse),
        ] {
            assert_eq!(exchange(&line, None, response).await.0.unwrap_err().code, code);
        }
        let disabled = exchange(&line, None, ResponseTemplate::new(403)).await.0.unwrap_err();
        assert!(disabled.hint.unwrap().contains("Cloud Translation API"));
    }

    #[tokio::test]
    async fn an_unknown_language_never_reaches_the_network() {
        let translator = GoogleTranslator::new(&config(Some("http://127.0.0.1:9".into())), None).unwrap();
        for line in [request("Hi", Some("tlh"), "vi"), request("Hi", None, "tlh")] {
            let error = translator.translate(&line, &CancellationToken::new()).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
        }
    }

    #[tokio::test]
    async fn cancelling_ends_a_slow_request() {
        let server = MockServer::start().await;
        let slow = answer("late").set_delay(Duration::from_secs(4));
        Mock::given(method("POST")).respond_with(slow).mount(&server).await;
        let translator = GoogleTranslator::new(&config(Some(server.uri())), None).unwrap();
        let cancel = CancellationToken::new();
        let line = request("Hi", None, "vi");
        let (result, ()) = tokio::join!(translator.translate(&line, &cancel), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel.cancel();
        });
        assert!(result.unwrap_err().is_cancelled());
    }
}
