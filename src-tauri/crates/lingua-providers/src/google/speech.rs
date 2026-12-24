//! Cloud Text-to-Speech.

use super::Api;
use crate::contract::{ConnectionConfig, SpeechRequest, SpeechStream, SpeechSynthesizer};
use crate::terms::escape;
use async_trait::async_trait;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use lingua_audio::dsp::stretch::stretch;
use lingua_audio::dsp::wav;
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode, Gender, Voice, normalize_language};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

const ENDPOINT: &str = "https://texttospeech.googleapis.com";

pub fn capabilities() -> Capabilities {
    Capabilities { speed: true, speaking_style: true, ..Default::default() }
}

/// LINGUA languages with at least one voice.
pub const LANGUAGES: &[&str] = &[
    "vi", "en", "zh-Hans", "zh-Hant", "ja", "ko", "th", "fr", "de", "es", "pt", "it", "ru", "ar", "hi", "id", "ms",
    "nl", "pl", "tr", "uk", "cs", "sv", "da", "fi", "no", "el", "hu", "ro", "bg", "sk", "hr", "sr", "lt", "lv", "et",
    "sl", "he", "ur", "bn", "ta", "te", "tl", "yue",
];

/// The only voices with speaking styles.
const STYLED_VOICES: &[&str] = &["en-US-Neural2-F", "en-US-Neural2-J"];
const STYLES: &[&str] = &["apologetic", "calm", "empathetic", "firm", "lively"];
/// The first generation of Chirp. It may refuse a request with a speed.
const FIRST_CHIRP: &str = "Chirp-HD";

pub struct GoogleVoices {
    api: Api,
    connection_id: String,
}

impl GoogleVoices {
    pub fn new(config: &ConnectionConfig) -> AppResult<Self> {
        let api = Api::new(config, ENDPOINT, "Cloud Text-to-Speech API")?;
        Ok(Self { api, connection_id: config.connection.id.clone() })
    }

    pub async fn list(&self, cancel: &CancellationToken) -> AppResult<Vec<Voice>> {
        let answer: VoiceList = self.api.get("/v1/voices", cancel).await?;
        Ok(answer.voices.iter().filter_map(|v| describe(v, &self.connection_id)).collect())
    }
}

#[derive(Deserialize)]
struct VoiceList {
    #[serde(default)]
    voices: Vec<ListedVoice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedVoice {
    name: String,
    #[serde(default)]
    language_codes: Vec<String>,
    #[serde(default)]
    ssml_gender: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Body<'a> {
    input: Input<'a>,
    voice: VoiceSelection<'a>,
    audio_config: AudioConfig,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Input<'a> {
    Text(&'a str),
    Ssml(String),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VoiceSelection<'a> {
    language_code: &'a str,
    name: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioConfig {
    audio_encoding: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    speaking_rate: Option<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Audio {
    #[serde(default)]
    audio_content: String,
}

#[async_trait]
impl SpeechSynthesizer for GoogleVoices {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }

    async fn voices(&self) -> AppResult<Vec<Voice>> {
        self.list(&CancellationToken::new()).await
    }

    async fn synthesize(&self, request: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream> {
        let name = request.voice_id.as_str();
        let Some(VoiceName { locale, family, .. }) = VoiceName::parse(name) else {
            return Err(AppError::new(ErrorCode::NotFound, "Google Cloud has no such voice.")
                .with_hint("Choose another voice."));
        };
        let style = request.tuning.style.as_deref().filter(|style| styles(name).contains(style));
        let input = match style {
            Some(style) => Input::Ssml(format!(
                "<speak><google:style name=\"{style}\">{}</google:style></speak>",
                escape(&request.text)
            )),
            None => Input::Text(&request.text),
        };
        // The natural speed is left out, in case a voice does not accept the setting.
        let speed = request.tuning.speed;
        let knows_speed = family != FIRST_CHIRP;
        let speaking_rate = (knows_speed && (speed - 1.0).abs() > 0.005).then(|| speed.clamp(0.25, 2.0));
        let body = Body {
            input,
            voice: VoiceSelection { language_code: locale, name },
            // Uncompressed WAV at the natural sample rate of the voice.
            audio_config: AudioConfig { audio_encoding: "LINEAR16", speaking_rate },
        };
        let audio: Audio = self.api.post("/v1/text:synthesize", &body, cancel).await?;
        let unusable = |reason: &str| {
            let provider = self.api.http.provider();
            AppError::new(ErrorCode::InvalidResponse, format!("{provider} sent no usable audio ({reason})."))
                .with_hint("Try the line again, or choose another voice.")
        };
        let file = BASE64_STANDARD.decode(audio.audio_content).map_err(|_| unusable("damaged data"))?;
        let (samples, rate) = wav::decode(&file)?;
        if samples.is_empty() {
            return Err(unusable("empty"));
        }
        if knows_speed {
            return Ok(SpeechStream::complete(samples, rate));
        }
        let samples = tokio::task::spawn_blocking(move || stretch(&samples, rate, speed))
            .await
            .map_err(|e| AppError::internal(format!("The speed of the voice could not be changed: {e}")))?;
        Ok(SpeechStream::complete(samples, rate))
    }
}

/// `vi-VN-Chirp3-HD-Kore` is the voice Kore of the family Chirp 3 HD for the locale `vi-VN`.
struct VoiceName<'a> {
    locale: &'a str,
    family: &'a str,
    speaker: &'a str,
}

impl<'a> VoiceName<'a> {
    fn parse(name: &'a str) -> Option<Self> {
        let language = name.find('-')?;
        let region = language + 1 + name[language + 1..].find('-')?;
        let (family, speaker) = name[region + 1..].rsplit_once('-')?;
        Some(Self { locale: &name[..region], family, speaker })
    }
}

/// `None` for voices that LINGUA cannot use.
fn describe(listed: &ListedVoice, connection_id: &str) -> Option<Voice> {
    // Gemini voices have no locale in their name. They need more rights than an API key gives.
    let VoiceName { locale, family, speaker } = VoiceName::parse(&listed.name)?;
    if family == "Polyglot" {
        // Google offers these only at its regional addresses.
        return None;
    }
    let mut languages: Vec<String> = vec![];
    for code in listed.language_codes.iter().filter_map(|code| normalize_language(code)) {
        if !languages.iter().any(|l| l == code) {
            languages.push(code.into());
        }
    }
    if languages.is_empty() {
        return None;
    }
    let (family_name, description, tag) = describe_family(family);
    Some(Voice {
        connection_id: connection_id.into(),
        voice_id: listed.name.clone(),
        // Newer voices have a real name, older ones only a letter.
        name: if speaker.len() > 1 { speaker.into() } else { format!("{family_name} {speaker}") },
        provider_name: "Google Cloud".into(),
        languages,
        accent: accent(locale).map(Into::into),
        gender: match listed.ssml_gender.as_str() {
            "MALE" => Gender::Male,
            "FEMALE" => Gender::Female,
            "NEUTRAL" => Gender::Neutral,
            _ => Gender::Unknown,
        },
        age: None,
        description: Some(description.map_or_else(|| format!("{family_name} voice."), Into::into)),
        tags: tag.into_iter().map(Into::into).collect(),
        styles: styles(&listed.name).iter().map(|s| s.to_string()).collect(),
        installed: true,
        model_id: None,
        license: None,
        favorite: false,
    })
}

/// Name, description and tag of a voice family. The facts come from Google's page about voice types.
fn describe_family(family: &str) -> (&str, Option<&'static str>, Option<&'static str>) {
    match family {
        "Chirp3-HD" => (
            "Chirp 3 HD",
            Some("Chirp 3 HD, Google's latest generation, made for conversations."),
            Some("conversational"),
        ),
        FIRST_CHIRP => ("Chirp HD", None, None),
        "Studio" => ("Studio", Some("Studio voice, made for narration and news."), Some("narrator")),
        "Neural2" => ("Neural2", Some("Neural2 voice for general use."), None),
        "Wavenet" => ("WaveNet", Some("WaveNet voice for general use, trained on recordings of people."), None),
        "Standard" => ("Standard", Some("Standard voice, the least expensive kind."), None),
        other => (other, None, None),
    }
}

fn styles(voice_id: &str) -> &'static [&'static str] {
    if STYLED_VOICES.contains(&voice_id) { STYLES } else { &[] }
}

/// Only for languages that Google offers with more than one accent.
fn accent(locale: &str) -> Option<&'static str> {
    Some(match locale {
        "en-US" | "es-US" => "American",
        "en-GB" => "British",
        "en-AU" => "Australian",
        "en-IN" => "Indian",
        "es-ES" | "fr-FR" | "pt-PT" => "European",
        "fr-CA" => "Canadian",
        "pt-BR" => "Brazilian",
        "nl-BE" => "Belgian",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::config;
    use super::*;
    use lingua_types::VoiceTuning;
    use serde_json::{Value, json};
    use std::time::Duration;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn listed(name: &str, languages: &[&str], gender: &str) -> Option<Voice> {
        let voice =
            json!({ "name": name, "languageCodes": languages, "ssmlGender": gender, "naturalSampleRateHertz": 24000 });
        describe(&serde_json::from_value(voice).unwrap(), "g")
    }

    fn request(voice: &str, tuning: VoiceTuning) -> SpeechRequest {
        SpeechRequest { text: "R&D <3".into(), language: "en".into(), voice_id: voice.into(), tuning }
    }

    fn audio(samples: &[f32], rate: u32) -> ResponseTemplate {
        let content = BASE64_STANDARD.encode(wav::encode(samples, rate));
        ResponseTemplate::new(200).set_body_json(json!({ "audioContent": content }))
    }

    async fn exchange(request: &SpeechRequest, answer: ResponseTemplate) -> (AppResult<SpeechStream>, Value) {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/text:synthesize"))
            .and(header("x-goog-api-key", "AIza-test"))
            .respond_with(answer)
            .mount(&server)
            .await;
        let voices = GoogleVoices::new(&config(Some(server.uri()))).unwrap();
        let result = voices.synthesize(request, &CancellationToken::new()).await;
        let sent = server.received_requests().await.unwrap()[0].body_json().unwrap();
        (result, sent)
    }

    #[test]
    fn a_voice_is_described_with_documented_facts() {
        let kore = listed("vi-VN-Chirp3-HD-Kore", &["vi-VN"], "FEMALE").unwrap();
        assert_eq!((kore.name.as_str(), kore.gender), ("Kore", Gender::Female));
        assert_eq!((kore.voice_id.as_str(), kore.connection_id.as_str()), ("vi-VN-Chirp3-HD-Kore", "g"));
        assert_eq!(kore.languages, ["vi"]);
        assert_eq!((kore.accent, kore.tags), (None, vec!["conversational".to_owned()]));
        assert!(kore.styles.is_empty());

        let british = listed("en-GB-Wavenet-B", &["en-GB"], "MALE").unwrap();
        assert_eq!((british.name.as_str(), british.accent.as_deref()), ("WaveNet B", Some("British")));
        assert_eq!(listed("en-US-Neural2-F", &["en-US"], "FEMALE").unwrap().styles, STYLES);
        let unknown = listed("en-US-Quantum-A", &["en-US"], "SSML_VOICE_GENDER_UNSPECIFIED").unwrap();
        assert_eq!((unknown.gender, unknown.description.as_deref()), (Gender::Unknown, Some("Quantum voice.")));
    }

    #[test]
    fn voice_locales_become_lingua_languages() {
        for (locale, want) in [
            ("cmn-CN", "zh-Hans"),
            ("cmn-TW", "zh-Hant"),
            ("yue-HK", "yue"),
            ("nb-NO", "no"),
            ("fil-PH", "tl"),
            ("ar-XA", "ar"),
            ("he-IL", "he"),
        ] {
            assert_eq!(listed(&format!("{locale}-Standard-A"), &[locale], "MALE").unwrap().languages, [want]);
        }
    }

    #[test]
    fn unusable_voices_are_left_out() {
        assert!(listed("Kore", &["en-US"], "FEMALE").is_none(), "a Gemini voice");
        assert!(listed("en-US-Polyglot-1", &["en-US"], "MALE").is_none());
        assert!(listed("eu-ES-Standard-A", &["eu-ES"], "FEMALE").is_none(), "LINGUA has no Basque");
        assert!(listed("é", &[], "").is_none());
    }

    #[tokio::test]
    async fn speech_is_decoded_at_the_rate_of_the_voice() {
        let line = request("cmn-CN-Chirp3-HD-Kore", VoiceTuning::default());
        let (stream, sent) = exchange(&line, audio(&[0.5, -0.5, 0.25], 24_000)).await;
        let (samples, rate) = stream.unwrap().collect().await.unwrap();
        assert_eq!((samples.len(), rate), (3, 24_000));
        assert!((samples[0] - 0.5).abs() < 0.001);
        assert_eq!(
            sent,
            json!({
                "input": { "text": "R&D <3" },
                "voice": { "languageCode": "cmn-CN", "name": "cmn-CN-Chirp3-HD-Kore" },
                "audioConfig": { "audioEncoding": "LINEAR16" }
            })
        );
    }

    #[tokio::test]
    async fn speed_and_style_are_sent_only_where_they_exist() {
        let tuning = |speed, style: &str| VoiceTuning { speed, style: Some(style.into()), ..Default::default() };
        let (_, sent) = exchange(&request("en-US-Neural2-F", tuning(1.5, "calm")), audio(&[0.1], 24_000)).await;
        assert_eq!(sent["audioConfig"]["speakingRate"], 1.5);
        assert_eq!(
            sent["input"],
            json!({ "ssml": "<speak><google:style name=\"calm\">R&amp;D &lt;3</google:style></speak>" })
        );
        for (voice, style) in [("en-US-Neural2-A", "calm"), ("en-US-Neural2-F", "\"><break/>")] {
            let (_, sent) = exchange(&request(voice, tuning(9.0, style)), audio(&[0.1], 24_000)).await;
            assert_eq!(sent["input"], json!({ "text": "R&D <3" }));
            assert_eq!(sent["audioConfig"]["speakingRate"], 2.0);
        }
    }

    #[tokio::test]
    async fn the_first_generation_of_chirp_gets_its_speed_from_lingua() {
        let line = request("en-US-Chirp-HD-F", VoiceTuning { speed: 2.0, ..Default::default() });
        let (stream, sent) = exchange(&line, audio(&[0.1; 24_000], 24_000)).await;
        assert_eq!(sent["audioConfig"], json!({ "audioEncoding": "LINEAR16" }));
        let (samples, rate) = stream.unwrap().collect().await.unwrap();
        assert_eq!(rate, 24_000);
        assert!((10_000..14_000).contains(&samples.len()), "{}", samples.len());
    }

    #[tokio::test]
    async fn broken_audio_and_refusals_are_errors() {
        let line = request("en-US-Neural2-A", VoiceTuning::default());
        let content = |c: &str| ResponseTemplate::new(200).set_body_json(json!({ "audioContent": c }));
        for (answer, code) in [
            (content("%%%"), ErrorCode::InvalidResponse),
            (content("AAAA"), ErrorCode::InvalidResponse),
            (audio(&[], 24_000), ErrorCode::InvalidResponse),
            (ResponseTemplate::new(200).set_body_json(json!({})), ErrorCode::InvalidResponse),
            (ResponseTemplate::new(403), ErrorCode::InvalidApiKey),
        ] {
            assert_eq!(exchange(&line, answer).await.0.err().unwrap().code, code);
        }
        let voices = GoogleVoices::new(&config(Some("http://127.0.0.1:9".into()))).unwrap();
        let unknown = voices.synthesize(&request("Kore", VoiceTuning::default()), &CancellationToken::new()).await;
        assert_eq!(unknown.err().unwrap().code, ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn cancelling_ends_a_slow_request() {
        let server = MockServer::start().await;
        let slow = audio(&[0.1], 24_000).set_delay(Duration::from_secs(4));
        Mock::given(method("POST")).respond_with(slow).mount(&server).await;
        let voices = GoogleVoices::new(&config(Some(server.uri()))).unwrap();
        let cancel = CancellationToken::new();
        let line = request("en-US-Neural2-A", VoiceTuning::default());
        let (result, ()) = tokio::join!(voices.synthesize(&line, &cancel), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel.cancel();
        });
        assert!(result.err().unwrap().is_cancelled());
    }
}
