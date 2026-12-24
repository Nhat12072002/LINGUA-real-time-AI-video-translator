//! Azure Speech: the neural voices of Microsoft.

use crate::cloud_voice::{is_speakable, key_header, safe_endpoint, stream_pcm};
use crate::contract::{ConnectionConfig, Provider, SpeechRequest, SpeechStream, SpeechSynthesizer};
use crate::http::Http;
use async_trait::async_trait;
use lingua_types::{
    AppError, AppResult, Capabilities, ErrorCode, Gender, ProviderDescriptor, ProviderKind, ServiceDescriptor,
    ServiceKind, Voice, find_language, normalize_language,
};
use reqwest::header::{CONTENT_TYPE, HeaderValue};
use reqwest::{Method, RequestBuilder, Response};
use serde::Deserialize;
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

const NAME: &str = "Azure Speech";
const EXAMPLE_ENDPOINT: &str = "https://my-resource.cognitiveservices.azure.com";
/// The rate the voices are made for.
const PCM_RATE: u32 = 24_000;
/// Speaking rate that the service documents.
const SPEED: RangeInclusive<f32> = 0.5..=2.0;
/// Voices of OpenAI in Azure. Their "Turbo" variants understand all of SSML, these do not.
const OPENAI_VOICES: [&str; 6] = ["Alloy", "Echo", "Fable", "Onyx", "Nova", "Shimmer"];

/// Finds the address below which `v1` speaks and `voices/list` lists the voices.
fn base_address(config: &ConnectionConfig) -> AppResult<String> {
    if config.connection.endpoint.as_deref().is_none_or(|e| e.trim().is_empty()) {
        return regional_address(config.connection.region.as_deref().unwrap_or_default(), &config.connection.name);
    }
    let url = safe_endpoint(config, EXAMPLE_ENDPOINT)?;
    let host = url.host_str().unwrap_or_default();
    let mut labels = host.split('.');
    // The Azure portal shows this address for a resource without its own name. It does not speak.
    if let (Some(region), Some("api")) = (labels.next(), labels.next()) {
        return regional_address(region, &config.connection.name);
    }
    let origin = url.origin().ascii_serialization();
    // Somebody may paste a complete address from the documentation, or use a container.
    if let Some((before, _)) = url.path().split_once("/cognitiveservices") {
        return Ok(format!("{origin}{before}/cognitiveservices"));
    }
    if host.contains(".tts.speech.") {
        return Ok(format!("{origin}/cognitiveservices"));
    }
    Ok(format!("{origin}/tts/cognitiveservices"))
}

fn regional_address(region: &str, connection: &str) -> AppResult<String> {
    // "West Europe" is how the Azure portal writes westeurope.
    let region = region.replace(' ', "").to_lowercase();
    let hint = "Enter the region of your Speech resource, for example westeurope. The Azure portal shows it on the page Keys and Endpoint.";
    if region.is_empty() {
        let message = format!("{connection} needs the region of your Speech resource.");
        return Err(AppError::new(ErrorCode::ProviderNotConfigured, message).with_hint(hint));
    }
    // The region becomes a part of the address, so nothing else may get in.
    if !region.chars().all(|c| c.is_ascii_alphanumeric()) {
        let message = format!("The region of {connection} may contain only letters and digits.");
        return Err(AppError::new(ErrorCode::InvalidInput, message).with_hint(hint));
    }
    let domain = match region.as_str() {
        r if r.starts_with("usgov") => "speech.azure.us",
        r if r.starts_with("china") => "speech.azure.cn",
        _ => "speech.microsoft.com",
    };
    Ok(format!("https://{region}.tts.{domain}/cognitiveservices"))
}

/// Azure calls its languages by locales. Hong Kong voices speak Cantonese.
fn lingua_code(locale: &str) -> Option<&'static str> {
    if locale.eq_ignore_ascii_case("zh-HK") { Some("yue") } else { normalize_language(locale) }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListedVoice {
    short_name: String,
    display_name: Option<String>,
    local_name: Option<String>,
    gender: Option<String>,
    locale: String,
    locale_name: Option<String>,
    #[serde(default)]
    style_list: Vec<String>,
    #[serde(default)]
    secondary_locale_list: Vec<String>,
}

impl ListedVoice {
    /// The own language first.
    fn languages(&self) -> Vec<String> {
        let mut languages: Vec<String> = vec![];
        for locale in std::iter::once(&self.locale).chain(&self.secondary_locale_list) {
            if let Some(code) = lingua_code(locale)
                && !languages.iter().any(|l| l == code)
            {
                languages.push(code.to_owned());
            }
        }
        languages
    }

    /// False for a voice that LINGUA has no language for, and for one that only reads dialogues.
    fn is_usable(&self) -> bool {
        !self.languages().is_empty() && !self.short_name.contains("MultiTalker")
    }

    fn describe(&self, connection_id: &str, locales: &HashMap<&str, usize>) -> Voice {
        Voice {
            connection_id: connection_id.to_owned(),
            voice_id: self.short_name.clone(),
            name: self.name(),
            provider_name: NAME.into(),
            languages: self.languages(),
            accent: self.accent(locales),
            gender: match self.gender.as_deref() {
                Some("Male") => Gender::Male,
                Some("Female") => Gender::Female,
                Some("Neutral") => Gender::Neutral,
                _ => Gender::Unknown,
            },
            age: None,
            description: None,
            tags: vec![],
            styles: self.style_list.clone(),
            installed: true,
            model_id: None,
            license: None,
            favorite: false,
        }
    }

    /// The local name where everybody can read it, such as "Hoài My", else both names.
    fn name(&self) -> String {
        let display = self.display_name.as_deref().unwrap_or(&self.short_name);
        match self.local_name.as_deref() {
            Some(local) if local == display || local.is_empty() => display.to_owned(),
            Some(local) if local.chars().all(is_latin) => local.to_owned(),
            Some(local) => format!("{display} ({local})"),
            None => display.to_owned(),
        }
    }

    /// The region of the locale, when Azure has the language for several regions.
    /// Vietnamese has one locale, and Microsoft says nothing about its accent.
    fn accent(&self, locales: &HashMap<&str, usize>) -> Option<String> {
        if locales.get(language_part(&self.locale)).is_none_or(|n| *n < 2) {
            return None;
        }
        let known = match self.locale.as_str() {
            "en-US" => "American",
            "en-GB" => "British",
            "en-AU" => "Australian",
            _ => self.locale_name.as_deref()?.split_once('(')?.1.trim_end().trim_end_matches(')'),
        };
        Some(known.to_owned())
    }
}

fn is_latin(c: char) -> bool {
    c < '\u{250}' || ('\u{1e00}'..='\u{1eff}').contains(&c)
}

fn language_part(locale: &str) -> &str {
    locale.split('-').next().unwrap_or(locale)
}

/// Number of different locales for each language.
fn count_locales(voices: &[ListedVoice]) -> HashMap<&str, usize> {
    let mut locales: Vec<&str> = voices.iter().map(|v| v.locale.as_str()).collect();
    locales.sort_unstable();
    locales.dedup();
    let mut count = HashMap::new();
    for locale in locales {
        *count.entry(language_part(locale)).or_default() += 1;
    }
    count
}

/// HD voices (with a colon in the name) and the voices of OpenAI do not support `<prosody>`.
fn understands_prosody(voice_id: &str) -> bool {
    let after_locale = voice_id.splitn(3, '-').nth(2).unwrap_or_default();
    !voice_id.contains(':')
        && !OPENAI_VOICES.iter().any(|v| after_locale.strip_prefix(v).is_some_and(|r| r.starts_with("Multilingual")))
}

/// How one line is spoken.
#[derive(Debug, PartialEq)]
struct Delivery<'a> {
    voice: &'a str,
    /// Locale of the voice.
    locale: &'a str,
    /// Locale of the text, when a multilingual voice has to change its language.
    text_locale: Option<&'a str>,
    style: Option<&'a str>,
    speed: f32,
}

impl Delivery<'_> {
    fn ssml(&self, text: &str) -> String {
        let mut body = escape(text);
        let percent = ((self.speed - 1.0) * 100.0).round() as i32;
        if percent != 0 {
            body = format!("<prosody rate=\"{percent:+}%\">{body}</prosody>");
        }
        if let Some(locale) = self.text_locale {
            body = format!("<lang xml:lang=\"{}\">{body}</lang>", escape(locale));
        }
        if let Some(style) = self.style {
            body = format!("<mstts:express-as style=\"{}\">{body}</mstts:express-as>", escape(style));
        }
        format!(
            "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xmlns:mstts=\"https://www.w3.org/2001/mstts\" xml:lang=\"{}\"><voice name=\"{}\">{body}</voice></speak>",
            escape(self.locale),
            escape(self.voice)
        )
    }
}

/// Escapes text for XML and leaves out the characters that XML cannot contain.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(' '),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            other => out.push(other),
        }
    }
    out
}

struct Speaker {
    http: Http,
    base: String,
    key: HeaderValue,
    connection_id: String,
    /// The last voice list. It tells which languages and styles a voice has.
    list: Mutex<Option<Arc<[ListedVoice]>>>,
}

impl Speaker {
    fn new(config: &ConnectionConfig) -> AppResult<Self> {
        let advice = "Check the key and the region. A key works only in the region of its Speech resource.";
        Ok(Self {
            http: config.http().with_key_advice(advice),
            base: base_address(config)?,
            key: key_header(config)?,
            connection_id: config.connection.id.clone(),
            list: Mutex::new(None),
        })
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        cancel: &CancellationToken,
        build: impl Fn(RequestBuilder) -> RequestBuilder,
    ) -> AppResult<Response> {
        let url = format!("{}/{path}", self.base);
        self.http
            .send(method, &url, cancel, |r| build(r.header("Ocp-Apim-Subscription-Key", self.key.clone())))
            .await
            .map_err(|e| match e.code {
                // A region that does not exist looks like a missing connection.
                ErrorCode::Offline => e.with_hint(
                    "Check the internet connection and the region of the Speech resource, for example westeurope.",
                ),
                _ => e,
            })
    }

    async fn load_list(&self, cancel: &CancellationToken) -> AppResult<Arc<[ListedVoice]>> {
        let response = self.send(Method::GET, "voices/list", cancel, |r| r).await?;
        let mut voices: Vec<ListedVoice> = self.http.json(response, cancel).await?;
        voices.retain(ListedVoice::is_usable);
        let voices: Arc<[ListedVoice]> = voices.into();
        *self.list.lock().unwrap_or_else(|e| e.into_inner()) = Some(voices.clone());
        Ok(voices)
    }

    async fn known_list(&self, cancel: &CancellationToken) -> AppResult<Arc<[ListedVoice]>> {
        let known = self.list.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match known {
            Some(list) => Ok(list),
            None => self.load_list(cancel).await,
        }
    }
}

/// Decides language, style and speed of a line.
fn deliver<'a>(request: &'a SpeechRequest, voice: &'a ListedVoice) -> AppResult<Delivery<'a>> {
    let text_locale = if lingua_code(&voice.locale) == Some(request.language.as_str()) {
        None
    } else {
        Some(foreign_locale(&request.language, voice)?)
    };
    let speed = if understands_prosody(&voice.short_name) {
        request.tuning.speed.clamp(*SPEED.start(), *SPEED.end())
    } else {
        1.0
    };
    let style = request.tuning.style.as_deref().filter(|s| voice.style_list.iter().any(|known| known == s));
    Ok(Delivery { voice: &voice.short_name, locale: &voice.locale, text_locale, style, speed })
}

/// The locale in which a multilingual voice speaks a language that is not its own.
fn foreign_locale<'a>(language: &str, voice: &'a ListedVoice) -> AppResult<&'a str> {
    let known = find_language(language);
    // pt-BR before pt-PT: the country LINGUA shows for the language.
    let usual = known.and_then(|l| l.flag).map(|country| format!("{}-{country}", language_part(language)));
    let mut fitting = voice.secondary_locale_list.iter().filter(|l| lingua_code(l) == Some(language)).peekable();
    let first = fitting.peek().copied();
    let locale = fitting.find(|l| Some(*l) == usual.as_ref()).or(first).ok_or_else(|| {
        let name = known.map_or(language, |l| l.name);
        AppError::new(
            ErrorCode::UnsupportedLanguage,
            format!("The Azure voice {} does not speak {name}.", voice.name()),
        )
        .with_hint(format!("Choose a voice for {name} in the voice library."))
    })?;
    Ok(locale)
}

#[async_trait]
impl SpeechSynthesizer for Speaker {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }

    async fn voices(&self) -> AppResult<Vec<Voice>> {
        let list = self.load_list(&CancellationToken::new()).await?;
        let locales = count_locales(&list);
        Ok(list.iter().map(|v| v.describe(&self.connection_id, &locales)).collect())
    }

    async fn prepare(&self, _voice_id: &str) -> AppResult<()> {
        self.known_list(&CancellationToken::new()).await.map(|_| ())
    }

    async fn synthesize(&self, request: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream> {
        if !is_speakable(&request.text) {
            return Ok(SpeechStream::complete(vec![], PCM_RATE));
        }
        let list = self.known_list(cancel).await?;
        let voice = list.iter().find(|v| v.short_name == request.voice_id).ok_or_else(|| {
            AppError::new(ErrorCode::NotFound, format!("{} has no voice {}.", self.http.provider(), request.voice_id))
                .with_hint("Not every region has every voice, and Microsoft retires old ones. Choose another voice.")
        })?;
        let delivery = deliver(request, voice)?;
        let ssml = delivery.ssml(&request.text);
        let response = self
            .send(Method::POST, "v1", cancel, |r| {
                r.header(CONTENT_TYPE, "application/ssml+xml")
                    .header("X-Microsoft-OutputFormat", "raw-24khz-16bit-mono-pcm")
                    .body(ssml.clone())
            })
            .await?;
        let tempo = request.tuning.speed / delivery.speed;
        stream_pcm(self.http.clone(), response, PCM_RATE, tempo, cancel).await
    }
}

fn capabilities() -> Capabilities {
    Capabilities { streaming: true, speed: true, speaking_style: true, ..Default::default() }
}

/// The `Provider` for a Speech resource of Microsoft Azure.
pub struct AzureSpeech;

#[async_trait]
impl Provider for AzureSpeech {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            kind: ProviderKind::AzureSpeech,
            name: NAME.into(),
            summary: "Several hundred clear voices of Microsoft in nearly every language, with speaking styles for some of them. Needs an Azure account with a Speech resource.".into(),
            services: vec![ServiceDescriptor {
                service: ServiceKind::Speech,
                capabilities: capabilities(),
                models: vec![],
                default_model: None,
                languages: lingua_types::LANGUAGES.iter().map(|l| l.code.into()).collect(),
            }],
            needs_key: true,
            needs_region: true,
            custom_endpoint: true,
            default_endpoint: None,
            key_url: Some("https://portal.azure.com/#create/Microsoft.CognitiveServicesAIFoundry".into()),
            is_local: false,
            privacy_note: "The text of each line that is spoken is sent to Microsoft Azure, to the region of your resource.".into(),
        }
    }

    fn synthesizer(&self, config: &ConnectionConfig, _model: Option<&str>) -> AppResult<Arc<dyn SpeechSynthesizer>> {
        Ok(Arc::new(Speaker::new(config)?))
    }

    async fn test(&self, config: &ConnectionConfig, cancel: &CancellationToken) -> AppResult<String> {
        let voices = Speaker::new(config)?.load_list(cancel).await?.len();
        let noun = if voices == 1 { "voice" } else { "voices" };
        Ok(format!("Connected. {voices} {noun} available."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud_voice::testing::{config, pcm};
    use lingua_types::VoiceTuning;
    use serde_json::json;
    use wiremock::matchers::{body_string, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn list() -> serde_json::Value {
        json!([
            {
                "Name": "Microsoft Server Speech Text to Speech Voice (vi-VN, HoaiMyNeural)",
                "DisplayName": "HoaiMy", "LocalName": "Hoài My", "ShortName": "vi-VN-HoaiMyNeural",
                "Gender": "Female", "Locale": "vi-VN", "LocaleName": "Vietnamese (Vietnam)",
                "SampleRateHertz": "48000", "VoiceType": "Neural", "Status": "GA", "WordsPerMinute": "152"
            },
            {
                "DisplayName": "Jenny", "LocalName": "Jenny", "ShortName": "en-US-JennyNeural",
                "Gender": "Female", "Locale": "en-US", "LocaleName": "English (United States)",
                "StyleList": ["assistant", "cheerful"]
            },
            {
                "DisplayName": "Ava Multilingual", "LocalName": "Ava Multilingual",
                "ShortName": "en-US-AvaMultilingualNeural", "Gender": "Female", "Locale": "en-US",
                "LocaleName": "English (United States)", "StyleList": ["cheerful"],
                "SecondaryLocaleList": ["en-GB", "ca-ES", "pt-PT", "pt-BR", "vi-VN", "zh-CN", "zh-HK"]
            },
            {
                "DisplayName": "Emily", "LocalName": "Emily", "ShortName": "en-IE-EmilyNeural",
                "Gender": "Female", "Locale": "en-IE", "LocaleName": "English (Ireland)"
            },
            {
                "DisplayName": "Yunxi", "LocalName": "云希", "ShortName": "zh-CN-YunxiNeural",
                "Gender": "Male", "Locale": "zh-CN", "LocaleName": "Chinese (Mandarin, Simplified)"
            },
            {
                "DisplayName": "HiuMaan", "LocalName": "曉曼", "ShortName": "zh-HK-HiuMaanNeural",
                "Gender": "Female", "Locale": "zh-HK", "LocaleName": "Chinese (Cantonese, Traditional)"
            },
            {
                "DisplayName": "Ava Dragon HD Latest", "LocalName": "Ava Dragon HD Latest",
                "ShortName": "en-US-Ava:DragonHDLatestNeural", "Gender": "Female", "Locale": "en-US",
                "LocaleName": "English (United States)"
            },
            { "ShortName": "ca-ES-JoanaNeural", "Locale": "ca-ES" },
            { "ShortName": "en-US-MultiTalker-Ava-Andrew:DragonHDLatestNeural", "Locale": "en-US" }
        ])
    }

    fn voices() -> Vec<ListedVoice> {
        serde_json::from_value(list()).unwrap()
    }

    fn line(voice_id: &str, language: &str) -> SpeechRequest {
        SpeechRequest {
            text: "Hi".into(),
            language: language.into(),
            voice_id: voice_id.into(),
            tuning: VoiceTuning::default(),
        }
    }

    fn ssml(request: &SpeechRequest) -> AppResult<String> {
        let voices = voices();
        let voice = voices.iter().find(|v| v.short_name == request.voice_id).unwrap();
        deliver(request, voice).map(|d| d.ssml(&request.text))
    }

    async fn server_with_list() -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/tts/cognitiveservices/voices/list"))
            .and(header("Ocp-Apim-Subscription-Key", "test-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(list()))
            .mount(&server)
            .await;
        server
    }

    fn resource(server: &MockServer) -> ConnectionConfig {
        config(ProviderKind::AzureSpeech, &server.uri())
    }

    #[test]
    fn regions_and_endpoints_become_the_right_address() {
        let address = |region: Option<&str>, endpoint: Option<&str>| {
            let mut config = config(ProviderKind::AzureSpeech, "");
            config.connection.region = region.map(Into::into);
            config.connection.endpoint = endpoint.map(Into::into);
            base_address(&config)
        };
        for (region, expected) in [
            ("westeurope", "https://westeurope.tts.speech.microsoft.com/cognitiveservices"),
            (" Southeast Asia ", "https://southeastasia.tts.speech.microsoft.com/cognitiveservices"),
            ("usgovvirginia", "https://usgovvirginia.tts.speech.azure.us/cognitiveservices"),
            ("chinanorth3", "https://chinanorth3.tts.speech.azure.cn/cognitiveservices"),
        ] {
            assert_eq!(address(Some(region), Some(" ")).unwrap(), expected);
        }
        for (endpoint, expected) in [
            (
                "https://mine.cognitiveservices.azure.com/",
                "https://mine.cognitiveservices.azure.com/tts/cognitiveservices",
            ),
            (
                "https://eastus.api.cognitive.microsoft.com/",
                "https://eastus.tts.speech.microsoft.com/cognitiveservices",
            ),
            ("https://eastus.tts.speech.microsoft.com", "https://eastus.tts.speech.microsoft.com/cognitiveservices"),
            (
                "https://mine.cognitiveservices.azure.com/tts/cognitiveservices/voices/list",
                "https://mine.cognitiveservices.azure.com/tts/cognitiveservices",
            ),
            ("http://localhost:5000/cognitiveservices/v1", "http://localhost:5000/cognitiveservices"),
        ] {
            assert_eq!(address(None, Some(endpoint)).unwrap(), expected);
        }
        for region in ["evil.example.com/", "west-europe", "x@y", "westeuropa\u{0301}", "a#", "a/b"] {
            assert_eq!(address(Some(region), None).unwrap_err().code, ErrorCode::InvalidInput, "{region}");
        }
        assert_eq!(address(None, None).unwrap_err().code, ErrorCode::ProviderNotConfigured);
        assert_eq!(address(None, Some("http://example.com")).unwrap_err().code, ErrorCode::InvalidInput);
    }

    #[test]
    fn a_plain_line_is_plain_ssml() {
        assert_eq!(
            ssml(&line("vi-VN-HoaiMyNeural", "vi")).unwrap(),
            "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" \
             xmlns:mstts=\"https://www.w3.org/2001/mstts\" xml:lang=\"vi-VN\">\
             <voice name=\"vi-VN-HoaiMyNeural\">Hi</voice></speak>"
        );
    }

    #[test]
    fn text_cannot_leave_its_place_in_the_ssml() {
        let mut request = line("vi-VN-HoaiMyNeural", "vi");
        request.text = "</voice><audio src='x'/> \"A & B\" &amp;\u{0}\u{7}\u{fffe}\nTiếng Việt 😀".into();
        let ssml = ssml(&request).unwrap();
        let inside = ssml.split_once("Neural\">").unwrap().1.strip_suffix("</voice></speak>").unwrap();
        assert_eq!(
            inside,
            "&lt;/voice&gt;&lt;audio src=&apos;x&apos;/&gt; &quot;A &amp; B&quot; &amp;amp; Tiếng Việt 😀"
        );
    }

    #[test]
    fn style_language_and_speed_are_nested_as_azure_allows() {
        let mut request = line("en-US-AvaMultilingualNeural", "vi");
        request.tuning.style = Some("cheerful".into());
        request.tuning.speed = 1.25;
        assert!(ssml(&request).unwrap().contains(
            "xml:lang=\"en-US\"><voice name=\"en-US-AvaMultilingualNeural\"><mstts:express-as style=\"cheerful\">\
             <lang xml:lang=\"vi-VN\"><prosody rate=\"+25%\">Hi</prosody></lang></mstts:express-as></voice>"
        ));
        request.tuning.speed = 0.1;
        assert!(ssml(&request).unwrap().contains("rate=\"-50%\""));
    }

    #[test]
    fn a_style_that_the_voice_does_not_have_is_left_out() {
        for style in ["sad", "", "Cheerful", "\"/><evil"] {
            let mut request = line("en-US-JennyNeural", "en");
            request.tuning.style = Some(style.into());
            assert!(!ssml(&request).unwrap().contains("express-as"), "{style}");
        }
    }

    #[test]
    fn a_multilingual_voice_uses_the_usual_country_of_a_language() {
        for (language, locale) in [("pt", "pt-BR"), ("zh-Hans", "zh-CN"), ("yue", "zh-HK")] {
            let ssml = ssml(&line("en-US-AvaMultilingualNeural", language)).unwrap();
            assert!(ssml.contains(&format!("<lang xml:lang=\"{locale}\">")), "{ssml}");
        }
        assert!(!ssml(&line("en-US-AvaMultilingualNeural", "en")).unwrap().contains("<lang"));
        let error = ssml(&line("vi-VN-HoaiMyNeural", "en")).unwrap_err();
        assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
        assert_eq!(error.message, "The Azure voice Hoài My does not speak English.");
    }

    #[test]
    fn prosody_is_sent_only_to_voices_that_support_it() {
        for (voice, supported) in [
            ("vi-VN-HoaiMyNeural", true),
            ("en-US-AvaMultilingualNeural", true),
            ("en-US-AlloyTurboMultilingualNeural", true),
            ("en-US-AlloyMultilingualNeural", false),
            ("en-US-NovaMultilingualNeuralHD", false),
            ("en-US-Ava:DragonHDLatestNeural", false),
            ("vi-VN-Harper:MAI-Voice-2.1", false),
        ] {
            assert_eq!(understands_prosody(voice), supported, "{voice}");
        }
    }

    #[tokio::test]
    async fn the_list_becomes_voices_with_documented_facts_only() {
        let server = server_with_list().await;
        let voices = AzureSpeech.synthesizer(&resource(&server), None).unwrap().voices().await.unwrap();
        let names: Vec<_> = voices.iter().map(|v| (v.name.as_str(), v.accent.as_deref())).collect();
        assert_eq!(
            names,
            [
                ("Hoài My", None),
                ("Jenny", Some("American")),
                ("Ava Multilingual", Some("American")),
                ("Emily", Some("Ireland")),
                ("Yunxi (云希)", Some("Mandarin, Simplified")),
                ("HiuMaan (曉曼)", Some("Cantonese, Traditional")),
                ("Ava Dragon HD Latest", Some("American")),
            ]
        );
        assert_eq!(voices[0].languages, ["vi"]);
        assert_eq!(voices[0].gender, Gender::Female);
        assert_eq!(voices[1].styles, ["assistant", "cheerful"]);
        assert_eq!(voices[2].languages, ["en", "pt", "vi", "zh-Hans", "yue"]);
        assert_eq!(voices[4].gender, Gender::Male);
        assert_eq!(voices[5].languages, ["yue"]);
    }

    #[tokio::test]
    async fn speech_is_requested_in_the_documented_form() {
        let server = server_with_list().await;
        let request = line("vi-VN-HoaiMyNeural", "vi");
        Mock::given(method("POST"))
            .and(path("/tts/cognitiveservices/v1"))
            .and(header("Ocp-Apim-Subscription-Key", "test-key"))
            .and(header("Content-Type", "application/ssml+xml"))
            .and(header("X-Microsoft-OutputFormat", "raw-24khz-16bit-mono-pcm"))
            .and(body_string(ssml(&request).unwrap()))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(pcm(&[16_384, -16_384])))
            .expect(2)
            .mount(&server)
            .await;
        let speaker = AzureSpeech.synthesizer(&resource(&server), None).unwrap();
        speaker.prepare(&request.voice_id).await.unwrap();
        for _ in 0..2 {
            let stream = speaker.synthesize(&request, &CancellationToken::new()).await.unwrap();
            assert_eq!(stream.collect().await.unwrap(), (vec![0.5, -0.5], 24_000));
        }
        // The list is large, so it is loaded only once.
        assert_eq!(server.received_requests().await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn a_voice_without_native_speed_is_still_faster() {
        let server = server_with_list().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(pcm(&[500; 24_000])))
            .mount(&server)
            .await;
        let speaker = AzureSpeech.synthesizer(&resource(&server), None).unwrap();
        for (voice, shorter) in [("en-US-Ava:DragonHDLatestNeural", true), ("en-US-JennyNeural", false)] {
            let mut request = line(voice, "en");
            request.tuning.speed = 1.5;
            let stream = speaker.synthesize(&request, &CancellationToken::new()).await.unwrap();
            let samples = stream.collect().await.unwrap().0.len();
            assert_eq!(samples < 17_500, shorter, "{voice} gave {samples}");
        }
    }

    #[tokio::test]
    async fn silent_and_unknown_requests_do_not_reach_the_voice() {
        let server = server_with_list().await;
        let speaker = AzureSpeech.synthesizer(&resource(&server), None).unwrap();
        let cancel = CancellationToken::new();
        let silence = SpeechRequest { text: " …! ".into(), ..line("vi-VN-HoaiMyNeural", "vi") };
        assert!(speaker.synthesize(&silence, &cancel).await.unwrap().collect().await.unwrap().0.is_empty());
        let retired = speaker.synthesize(&line("vi-VN-An", "vi"), &cancel).await.err().unwrap();
        assert_eq!(retired.code, ErrorCode::NotFound);
        let requests = server.received_requests().await.unwrap();
        assert!(requests.iter().all(|r| r.url.path().ends_with("/voices/list")));
        cancel.cancel();
        let request = line("vi-VN-HoaiMyNeural", "vi");
        assert!(speaker.synthesize(&request, &cancel).await.err().unwrap().is_cancelled());
    }

    #[tokio::test]
    async fn the_test_counts_the_voices_or_explains_the_problem() {
        let server = server_with_list().await;
        let message = AzureSpeech.test(&resource(&server), &CancellationToken::new()).await.unwrap();
        assert_eq!(message, "Connected. 7 voices available.");

        for (body, reason) in [("", "Check the key"), (r#"{"message":"The resource is suspended."}"#, "The resource")] {
            let strict = MockServer::start().await;
            let refusal = ResponseTemplate::new(401).set_body_string(body);
            Mock::given(method("GET")).respond_with(refusal).mount(&strict).await;
            let error = AzureSpeech.test(&resource(&strict), &CancellationToken::new()).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidApiKey);
            let hint = error.hint.unwrap();
            assert!(hint.starts_with(reason) && hint.contains("the region of its Speech resource"), "{hint}");
        }
    }
}
