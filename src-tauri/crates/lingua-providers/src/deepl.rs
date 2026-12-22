//! DeepL: translation with context, styles and LINGUA's glossary.

use crate::contract::{ConnectionConfig, Provider, TranslationRequest, Translator};
use crate::http::Http;
use crate::terms::{self, Tag};
use async_trait::async_trait;
use lingua_types::{
    AppError, AppResult, Capabilities, ErrorCode, ModelOption, ProviderDescriptor, ProviderKind, ServiceDescriptor,
    ServiceKind, TranslationStyle, find_language,
};
use reqwest::Method;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const PAID_ENDPOINT: &str = "https://api.deepl.com";
const FREE_ENDPOINT: &str = "https://api-free.deepl.com";

/// DeepL's own names for its two goals.
const FAST: &str = "latency_optimized";
const QUALITY: &str = "quality_optimized";
/// LINGUA's choice: fast, and quality for the accurate style.
const AUTOMATIC: &str = "automatic";

/// DeepL reports this limit for plans without one.
const UNLIMITED: u64 = 1_000_000_000_000;

/// Languages that follow style instructions when DeepL translates into them.
const STYLED_LANGUAGES: &[&str] = &[
    "vi", "en", "zh-Hans", "zh-Hant", "ja", "ko", "th", "fr", "de", "es", "pt", "it", "ru", "ar", "id", "nl", "pl",
    "tr", "uk", "cs", "sv", "da", "fi", "no", "el", "hu", "ro", "bg", "sk", "lt", "lv", "et", "sl", "he",
];
/// Languages that DeepL translates without style instructions.
const PLAIN_LANGUAGES: &[&str] = &["hi", "ms", "hr", "sr", "fa", "ur", "bn", "ta", "te", "tl", "km", "lo", "my", "yue"];

const GLOSSARY_TAG: Tag = Tag { name: "x", attributes: "" };

/// The DeepL API, free and paid.
pub struct DeepL;

#[async_trait]
impl Provider for DeepL {
    fn descriptor(&self) -> ProviderDescriptor {
        let model = |id: &str, name: &str, description: &str| ModelOption {
            id: id.into(),
            name: name.into(),
            description: description.into(),
        };
        ProviderDescriptor {
            kind: ProviderKind::DeepL,
            name: "DeepL".into(),
            summary: "Natural translations that take the previous lines into account. There is a free plan with a \
                      monthly limit. Most styles have no effect in a few languages, for example Hindi and Malay."
                .into(),
            services: vec![ServiceDescriptor {
                service: ServiceKind::Translation,
                capabilities: capabilities(),
                models: vec![
                    model(AUTOMATIC, "Automatic", "Fast, with the best quality for the style Accurate."),
                    model(FAST, "Fast", "The shortest delay. A good choice for live subtitles."),
                    model(QUALITY, "Best quality", "The best translation. A line can take longer."),
                ],
                default_model: Some(AUTOMATIC.into()),
                languages: STYLED_LANGUAGES.iter().chain(PLAIN_LANGUAGES).map(|l| l.to_string()).collect(),
            }],
            needs_key: true,
            needs_region: false,
            custom_endpoint: true,
            default_endpoint: Some(PAID_ENDPOINT.into()),
            key_url: Some("https://www.deepl.com/your-account/keys".into()),
            is_local: false,
            privacy_note: "The original text of each line and of a few lines before it is sent to DeepL, but no sound."
                .into(),
        }
    }

    fn translator(&self, config: &ConnectionConfig, model: Option<&str>) -> AppResult<Arc<dyn Translator>> {
        Ok(Arc::new(DeepLTranslator {
            api: Api::new(config)?,
            model: config.model(ServiceKind::Translation, model, AUTOMATIC),
        }))
    }

    async fn test(&self, config: &ConnectionConfig, cancel: &CancellationToken) -> AppResult<String> {
        let api = Api::new(config)?;
        match api.usage(cancel).await {
            Ok(usage) => usage.describe(api.http.provider()),
            // A key can be limited to translating. Two characters show whether this one is.
            Err(refused) if refused.code == ErrorCode::InvalidApiKey => {
                let probe = Body { source_lang: Some("EN".into()), ..Body::new("OK", "DE".into(), FAST) };
                match api.translate(&probe, cancel).await {
                    Ok(_) => Ok("Connected. This key may not show how many characters are left.".into()),
                    Err(error) if error.code == ErrorCode::InvalidApiKey => Err(refused),
                    Err(error) => Err(error),
                }
            }
            Err(error) => Err(error),
        }
    }
}

fn capabilities() -> Capabilities {
    Capabilities { context: true, glossary: true, styles: true, ..Default::default() }
}

/// Address and key of one account.
struct Api {
    http: Http,
    endpoint: String,
    authorization: HeaderValue,
}

impl Api {
    fn new(config: &ConnectionConfig) -> AppResult<Self> {
        let key = config.require_key()?.expose();
        let mut authorization = HeaderValue::try_from(format!("DeepL-Auth-Key {key}")).map_err(|_| {
            AppError::new(ErrorCode::InvalidApiKey, "The DeepL key contains characters that no key has.")
                .with_hint("Copy the key again from your DeepL account.")
        })?;
        authorization.set_sensitive(true);
        // Keys of the free plan end in ":fx" and work only at the free address.
        let default = if key.ends_with(":fx") { FREE_ENDPOINT } else { PAID_ENDPOINT };
        Ok(Self { http: config.http(), endpoint: config.endpoint(default), authorization })
    }

    async fn translate(&self, body: &Body<'_>, cancel: &CancellationToken) -> AppResult<String> {
        let url = format!("{}/v2/translate", self.endpoint);
        let response = self
            .http
            .send(Method::POST, &url, cancel, |r| r.header(AUTHORIZATION, &self.authorization).json(body))
            .await?;
        let answer: Answer = self.http.json(response, cancel).await?;
        answer.translations.into_iter().next().map(|t| t.text).filter(|t| !t.trim().is_empty()).ok_or_else(|| {
            AppError::new(ErrorCode::InvalidResponse, format!("{} sent an empty translation.", self.http.provider()))
                .with_hint("Translate the line again.")
        })
    }

    async fn usage(&self, cancel: &CancellationToken) -> AppResult<Usage> {
        let url = format!("{}/v2/usage", self.endpoint);
        let response =
            self.http.send(Method::GET, &url, cancel, |r| r.header(AUTHORIZATION, &self.authorization)).await?;
        self.http.json(response, cancel).await
    }
}

#[derive(Serialize)]
struct Body<'a> {
    text: [&'a str; 1],
    target_lang: String,
    model_type: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_lang: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    context: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    formality: Option<&'static str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    custom_instructions: &'static [&'static str],
    #[serde(flatten)]
    tags: Option<TagHandling>,
}

impl<'a> Body<'a> {
    fn new(text: &'a str, target_lang: String, model_type: &'a str) -> Self {
        Self {
            text: [text],
            target_lang,
            model_type,
            source_lang: None,
            context: String::new(),
            formality: None,
            custom_instructions: &[],
            tags: None,
        }
    }
}

#[derive(Serialize)]
struct TagHandling {
    tag_handling: &'static str,
    /// Older accounts still get version 1 unless they ask.
    tag_handling_version: &'static str,
    ignore_tags: [&'static str; 1],
}

const KEEP_GLOSSARY_TAGS: TagHandling =
    TagHandling { tag_handling: "xml", tag_handling_version: "v2", ignore_tags: [GLOSSARY_TAG.name] };

#[derive(Deserialize)]
struct Answer {
    translations: Vec<Translation>,
}

#[derive(Deserialize)]
struct Translation {
    text: String,
}

#[derive(Deserialize)]
struct Usage {
    character_count: u64,
    character_limit: u64,
    /// Paid plans can limit a single key as well.
    api_key_character_count: Option<u64>,
    api_key_character_limit: Option<u64>,
}

impl Usage {
    fn describe(&self, provider: &str) -> AppResult<String> {
        let account = (self.character_count, self.character_limit);
        let key = self.api_key_character_count.zip(self.api_key_character_limit);
        let left = |(used, limit): (u64, u64)| limit.saturating_sub(used);
        let (used, limit) = key.into_iter().chain([account]).min_by_key(|quota| left(*quota)).unwrap_or(account);
        if used >= limit {
            return Err(AppError::new(
                ErrorCode::QuotaExceeded,
                format!("The {provider} account has no characters left for this billing period."),
            )
            .with_hint("Wait for the next period, or raise the limit in your DeepL account."));
        }
        Ok(if limit >= UNLIMITED {
            format!("Connected. {} characters used in this billing period.", grouped(used))
        } else {
            format!("Connected. {} of {} characters left.", grouped(limit - used), grouped(limit))
        })
    }
}

/// 480000 becomes "480,000".
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

struct DeepLTranslator {
    api: Api,
    model: String,
}

#[async_trait]
impl Translator for DeepLTranslator {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }

    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String> {
        let source_lang = request.source_language.as_deref().map(source_code).transpose()?;
        let target_lang = target_code(&request.target_language)?;
        let model = match (self.model.as_str(), request.style) {
            (AUTOMATIC, TranslationStyle::Accurate) => QUALITY,
            (AUTOMATIC, _) => FAST,
            (chosen, _) => chosen,
        };
        let context = request.context.iter().map(|line| line.original.as_str()).collect::<Vec<_>>().join("\n");
        let marked = terms::mark(&request.text, &request.glossary, GLOSSARY_TAG);

        let mut body = Body::new(&request.text, target_lang, model);
        body.source_lang = source_lang;
        body.context = context;
        body.formality = formality(request.style);
        if is_in(STYLED_LANGUAGES, &request.target_language) {
            body.custom_instructions = instructions(request.style);
        }
        let Some(marked) = marked else {
            return Ok(self.api.translate(&body, cancel).await?.trim().to_owned());
        };
        body.text = [&marked.text];
        body.tags = Some(KEEP_GLOSSARY_TAGS);
        // DeepL refuses broken markup, and it does not say whether that includes the context.
        body.context = terms::escape(&body.context);
        Ok(marked.restore(&self.api.translate(&body, cancel).await?))
    }
}

/// DeepL ignores the wish where a language has no formal and informal address.
fn formality(style: TranslationStyle) -> Option<&'static str> {
    match style {
        TranslationStyle::Formal => Some("prefer_more"),
        TranslationStyle::Casual => Some("prefer_less"),
        _ => None,
    }
}

/// One plain wish per instruction, in English, as DeepL recommends.
fn instructions(style: TranslationStyle) -> &'static [&'static str] {
    match style {
        TranslationStyle::Natural => &[],
        TranslationStyle::Accurate => &["Keep every detail and nuance of the original"],
        TranslationStyle::Cinematic => {
            &["Use expressive spoken dialogue, as in professional film subtitles", "Keep sentences short"]
        }
        TranslationStyle::Casual => &["Use relaxed, colloquial everyday language"],
        TranslationStyle::Formal => &["Use polite, formal language"],
        TranslationStyle::Literal => &["Stay as close as possible to the wording and word order of the original"],
    }
}

fn is_in(list: &[&str], code: &str) -> bool {
    list.iter().any(|l| l.eq_ignore_ascii_case(code))
}

/// A source has no regional variants.
fn source_code(code: &str) -> AppResult<String> {
    let target = known(code, "from")?;
    Ok(match target.as_str() {
        "ZH-HANS" | "ZH-HANT" => "ZH".into(),
        _ => target,
    })
}

/// Where DeepL knows several variants of a target, the one with the most speakers is used.
fn target_code(code: &str) -> AppResult<String> {
    let target = known(code, "into")?;
    Ok(match target.as_str() {
        "EN" => "EN-US".into(),
        "PT" => "PT-BR".into(),
        _ => target,
    })
}

fn known(code: &str, direction: &str) -> AppResult<String> {
    if !is_in(STYLED_LANGUAGES, code) && !is_in(PLAIN_LANGUAGES, code) {
        let name = find_language(code).map_or(code, |l| l.name);
        return Err(AppError::new(
            ErrorCode::UnsupportedLanguage,
            format!("DeepL cannot translate {direction} {name}."),
        )
        .with_hint("Choose another language, or another service for the translation."));
    }
    // DeepL knows Norwegian only as Bokmål.
    Ok(if code.eq_ignore_ascii_case("no") { "NB".into() } else { code.to_ascii_uppercase() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::ContextLine;
    use crate::http::shared_client;
    use crate::terms::testing::term;
    use lingua_types::{Connection, ConnectionStatus, LANGUAGES, Secret, ServiceModels};
    use serde_json::{Value, json};
    use std::time::Duration;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn config(endpoint: Option<String>, key: &str) -> ConnectionConfig {
        ConnectionConfig {
            connection: Connection {
                id: "c".into(),
                kind: ProviderKind::DeepL,
                name: "DeepL".into(),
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
            key: Some(Secret::new(key)),
            client: shared_client().unwrap(),
        }
    }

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

    async fn server(status: u16, body: Value) -> MockServer {
        let server = MockServer::start().await;
        let response = ResponseTemplate::new(status).set_body_json(body);
        Mock::given(method("POST")).and(path("/v2/translate")).respond_with(response).mount(&server).await;
        server
    }

    fn answer(text: &str) -> Value {
        json!({ "translations": [{ "detected_source_language": "EN", "text": text }] })
    }

    /// Translates against a server that answers `text`. Returns the result and what was sent.
    async fn exchange(request: &TranslationRequest, model: Option<&str>, text: &str) -> (AppResult<String>, Value) {
        let server = server(200, answer(text)).await;
        let translator = DeepL.translator(&config(Some(server.uri()), "k"), model).unwrap();
        let result = translator.translate(request, &CancellationToken::new()).await;
        let sent = server.received_requests().await.unwrap()[0].body_json().unwrap();
        (result, sent)
    }

    #[tokio::test]
    async fn a_plain_line_sends_only_what_is_needed() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v2/translate"))
            .and(header("authorization", "DeepL-Auth-Key secret:fx"))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer(" Xin chào! ")))
            .mount(&server)
            .await;
        let translator = DeepL.translator(&config(Some(server.uri()), "secret:fx"), None).unwrap();
        let result = translator.translate(&request("Hello!", Some("en"), "vi"), &CancellationToken::new()).await;
        assert_eq!(result.unwrap(), "Xin chào!");
        let sent = &server.received_requests().await.unwrap()[0];
        assert_eq!(
            sent.body_json::<Value>().unwrap(),
            json!({ "text": ["Hello!"], "source_lang": "EN", "target_lang": "VI", "model_type": "latency_optimized" })
        );
        assert_eq!(sent.url.query(), None);
    }

    #[tokio::test]
    async fn earlier_lines_are_context_and_an_unknown_language_is_detected() {
        let mut line = request("It is his.", None, "en");
        line.context = ["Whose car?", "The teacher's."]
            .map(|original| ContextLine { speaker: Some("Anna".into()), original: original.into(), translation: None })
            .into();
        let (_, sent) = exchange(&line, None, "ok").await;
        assert_eq!(sent["context"], "Whose car?\nThe teacher's.");
        assert_eq!(sent["target_lang"], "EN-US");
        assert!(sent.get("source_lang").is_none());
    }

    #[tokio::test]
    async fn styles_change_formality_instructions_and_model() {
        let mut line = request("Come in", Some("en"), "de");
        line.style = TranslationStyle::Formal;
        let (_, sent) = exchange(&line, None, "ok").await;
        assert_eq!(sent["formality"], "prefer_more");
        assert_eq!(sent["custom_instructions"], json!(["Use polite, formal language"]));
        assert_eq!(sent["model_type"], FAST);

        line.style = TranslationStyle::Accurate;
        assert_eq!(exchange(&line, None, "ok").await.1["model_type"], QUALITY);
        assert_eq!(exchange(&line, Some(FAST), "ok").await.1["model_type"], FAST, "the choice of the user wins");

        line.style = TranslationStyle::Casual;
        line.target_language = "hi".into();
        let (_, sent) = exchange(&line, None, "ok").await;
        assert_eq!(sent["formality"], "prefer_less");
        assert!(sent.get("custom_instructions").is_none(), "Hindi does not support instructions");
    }

    #[test]
    fn instructions_respect_the_documented_limits() {
        use TranslationStyle::*;
        for style in [Natural, Accurate, Cinematic, Casual, Formal, Literal] {
            assert!(instructions(style).len() <= 10);
            assert!(instructions(style).iter().all(|i| i.chars().count() <= 300));
        }
    }

    #[tokio::test]
    async fn glossary_terms_travel_in_ignored_tags() {
        let mut line = request("Is Hanoi > Hue?", Some("en"), "vi");
        line.glossary = vec![term("Hanoi", "Hà Nội")];
        line.context = vec![ContextLine { speaker: None, original: "R&D".into(), translation: None }];
        let (result, sent) = exchange(&line, None, r#"<x id="0">Hanoi</x> &gt; Huế à?"#).await;
        assert_eq!(result.unwrap(), "Hà Nội > Huế à?");
        assert_eq!(sent["text"], json!([r#"Is <x id="0">Hanoi</x> &gt; Hue?"#]));
        assert_eq!(sent["tag_handling"], "xml");
        assert_eq!(sent["tag_handling_version"], "v2");
        assert_eq!(sent["ignore_tags"], json!(["x"]));
        assert_eq!(sent["context"], "R&amp;D");
    }

    #[tokio::test]
    async fn text_without_a_term_is_not_treated_as_markup() {
        let mut line = request("a < b &amp;", Some("en"), "vi");
        line.glossary = vec![term("Hanoi", "Hà Nội")];
        let (result, sent) = exchange(&line, None, "a < b &amp;").await;
        assert_eq!(result.unwrap(), "a < b &amp;");
        assert_eq!(sent["text"], json!(["a < b &amp;"]));
        assert!(sent.get("tag_handling").is_none());
    }

    #[test]
    fn languages_map_to_the_codes_of_deepl() {
        for (code, source, target) in [
            ("en", "EN", "EN-US"),
            ("pt", "PT", "PT-BR"),
            ("zh-Hans", "ZH", "ZH-HANS"),
            ("zh-Hant", "ZH", "ZH-HANT"),
            ("no", "NB", "NB"),
            ("yue", "YUE", "YUE"),
            ("vi", "VI", "VI"),
        ] {
            assert_eq!(source_code(code).unwrap(), source);
            assert_eq!(target_code(code).unwrap(), target);
        }
        let error = target_code("tlh").unwrap_err();
        assert_eq!(
            (error.code, error.message.as_str()),
            (ErrorCode::UnsupportedLanguage, "DeepL cannot translate into tlh.")
        );
    }

    #[test]
    fn the_descriptor_lists_every_language_once() {
        let mut listed = DeepL.descriptor().services.remove(0).languages;
        let mut all: Vec<_> = LANGUAGES.iter().map(|l| l.code.to_owned()).collect();
        listed.sort();
        all.sort();
        assert_eq!(listed, all, "DeepL supports every LINGUA language, see its list of supported languages");
    }

    #[test]
    fn the_key_decides_the_address_unless_the_user_set_one() {
        let endpoint = |custom: Option<&str>, key| Api::new(&config(custom.map(Into::into), key)).unwrap().endpoint;
        assert_eq!(endpoint(None, "abc:fx"), FREE_ENDPOINT);
        assert_eq!(endpoint(None, "abc"), PAID_ENDPOINT);
        assert_eq!(endpoint(Some("https://api-us.deepl.com/"), "abc:fx"), "https://api-us.deepl.com");
        let error = Api::new(&config(None, "abc…")).err().unwrap();
        assert_eq!(error.code, ErrorCode::InvalidApiKey);
        assert!(!format!("{error:?}").contains("abc"));
        assert_eq!(Api::new(&config(None, " ")).err().unwrap().code, ErrorCode::MissingApiKey);
    }

    #[tokio::test]
    async fn refusals_become_errors_the_user_understands() {
        for (status, code) in [
            (456, ErrorCode::QuotaExceeded),
            (429, ErrorCode::RateLimited),
            (403, ErrorCode::InvalidApiKey),
            (400, ErrorCode::ProviderFailed),
        ] {
            let server = server(status, json!({ "message": "No." })).await;
            let translator = DeepL.translator(&config(Some(server.uri()), "k"), None).unwrap();
            let result = translator.translate(&request("Hi", None, "vi"), &CancellationToken::new()).await;
            assert_eq!(result.unwrap_err().code, code);
        }
        for body in [json!({ "translations": [] }), answer("  "), json!({})] {
            let server = server(200, body).await;
            let translator = DeepL.translator(&config(Some(server.uri()), "k"), None).unwrap();
            let result = translator.translate(&request("Hi", None, "vi"), &CancellationToken::new()).await;
            assert_eq!(result.unwrap_err().code, ErrorCode::InvalidResponse);
        }
    }

    #[tokio::test]
    async fn an_unknown_language_never_reaches_the_network() {
        let translator = DeepL.translator(&config(Some("http://127.0.0.1:9".into()), "k"), None).unwrap();
        for line in [request("Hi", Some("tlh"), "vi"), request("Hi", None, "tlh")] {
            let error = translator.translate(&line, &CancellationToken::new()).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
        }
    }

    #[tokio::test]
    async fn cancelling_ends_a_slow_request() {
        let server = MockServer::start().await;
        let slow = ResponseTemplate::new(200).set_delay(Duration::from_secs(4)).set_body_json(answer("late"));
        Mock::given(method("POST")).respond_with(slow).mount(&server).await;
        let translator = DeepL.translator(&config(Some(server.uri()), "k"), None).unwrap();
        let cancel = CancellationToken::new();
        let line = request("Hi", None, "vi");
        let (result, ()) = tokio::join!(translator.translate(&line, &cancel), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel.cancel();
        });
        assert!(result.unwrap_err().is_cancelled());
    }

    async fn tested(usage: ResponseTemplate, translate: ResponseTemplate) -> AppResult<String> {
        let server = MockServer::start().await;
        Mock::given(method("GET")).and(path("/v2/usage")).respond_with(usage).mount(&server).await;
        Mock::given(method("POST")).and(path("/v2/translate")).respond_with(translate).mount(&server).await;
        DeepL.test(&config(Some(server.uri()), "k"), &CancellationToken::new()).await
    }

    #[tokio::test]
    async fn the_test_says_how_much_is_left() {
        let usage = |body: Value| tested(ResponseTemplate::new(200).set_body_json(body), ResponseTemplate::new(500));
        assert_eq!(
            usage(json!({ "character_count": 20_000, "character_limit": 500_000 })).await.unwrap(),
            "Connected. 480,000 of 500,000 characters left."
        );
        assert_eq!(
            usage(json!({ "character_count": 5_947_223, "character_limit": 1_000_000_000_000u64 })).await.unwrap(),
            "Connected. 5,947,223 characters used in this billing period."
        );
        assert_eq!(
            usage(json!({ "character_count": 10, "character_limit": 1_000_000_000_000u64,
                "api_key_character_count": 1, "api_key_character_limit": 1_000 }))
            .await
            .unwrap(),
            "Connected. 999 of 1,000 characters left."
        );
        let empty = usage(json!({ "character_count": 500_000, "character_limit": 500_000 })).await.unwrap_err();
        assert_eq!(empty.code, ErrorCode::QuotaExceeded);
    }

    #[tokio::test]
    async fn a_key_that_may_only_translate_passes_the_test() {
        let restricted =
            tested(ResponseTemplate::new(403), ResponseTemplate::new(200).set_body_json(answer("OK"))).await;
        assert!(restricted.unwrap().starts_with("Connected."));
        let wrong = tested(ResponseTemplate::new(403), ResponseTemplate::new(403)).await;
        assert_eq!(wrong.unwrap_err().code, ErrorCode::InvalidApiKey);
        let empty = tested(ResponseTemplate::new(403), ResponseTemplate::new(456)).await;
        assert_eq!(empty.unwrap_err().code, ErrorCode::QuotaExceeded);
    }
}
