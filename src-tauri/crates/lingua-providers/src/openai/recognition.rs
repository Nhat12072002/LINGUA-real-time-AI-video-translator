//! Speech recognition with uploaded audio.

use super::server::{Allowed, Refused, Server};
use crate::contract::{ConnectionConfig, Recognition, RecognitionRequest, SpeechRecognizer};
use crate::http::Http;
use async_trait::async_trait;
use lingua_audio::dsp::{SPEECH_RATE, wav};
use lingua_types::{AppError, AppResult, Capabilities, LanguageGuess, Word, normalize_language};
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderValue};
use reqwest::multipart::{Form, Part};
use reqwest::{Method, Response};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

/// Services refuse audio below 0.1 s, and nobody says anything in that time.
const MIN_SAMPLES: usize = SPEECH_RATE as usize / 10;
/// Whisper reads 224 tokens at most, and some services refuse a longer prompt.
const MAX_PROMPT_CHARS: usize = 400;

const PROMPT: &str = "prompt";
const FORMAT: &str = "response_format";
const GRANULARITIES: &str = "timestamp_granularities";

pub struct Recognizer {
    server: Server,
    impatient: Http,
    model: String,
    refused: Refused,
}

/// Whisper is the only family that knows the detailed answer format. Others
/// refuse it, and some servers even fail with it.
fn is_whisper(model: &str) -> bool {
    let model = model.to_lowercase();
    model.contains("whisper") || model.contains("large-v")
}

/// The successor of Whisper at OpenAI has its own parameter for the language.
fn takes_language_list(model: &str) -> bool {
    model.rsplit('/').next().is_some_and(|m| m.starts_with("gpt-transcribe"))
}

pub fn capabilities(model: &str) -> Capabilities {
    Capabilities {
        language_detection: is_whisper(model) || takes_language_list(model),
        word_timestamps: is_whisper(model),
        ..Default::default()
    }
}

impl Recognizer {
    pub fn new(server: Server, config: &ConnectionConfig, model: String) -> Self {
        Self { server, impatient: Server::impatient_http(config), model, refused: Refused::default() }
    }

    async fn request(
        &self,
        audio: &[u8],
        request: &RecognitionRequest,
        allowed: Allowed,
        cancel: &CancellationToken,
    ) -> AppResult<Answer> {
        let form = || {
            let mime = HeaderMap::from_iter([(CONTENT_TYPE, HeaderValue::from_static("audio/wav"))]);
            let file = Part::bytes(audio.to_vec()).file_name("audio.wav").headers(mime);
            let mut form = Form::new().text("model", self.model.clone());
            if let Some(language) = &request.language {
                let field = if takes_language_list(&self.model) { "languages[]" } else { "language" };
                form = form.text(field, service_language(language, &self.model).to_owned());
            }
            if let Some(prompt) = request.prompt.as_deref().filter(|_| allowed.has(PROMPT)) {
                form = form.text(PROMPT, last_chars(prompt, MAX_PROMPT_CHARS).to_owned());
            }
            let detailed = allowed.has(FORMAT);
            form = form.text(FORMAT, if detailed { "verbose_json" } else { "json" });
            if detailed && allowed.has(GRANULARITIES) {
                // Segments carry the probability that nobody spoke.
                form = form.text("timestamp_granularities[]", "word").text("timestamp_granularities[]", "segment");
            }
            // The file comes last, so that servers know the options when it arrives.
            form.part("file", file)
        };
        let http = if request.preview { &self.impatient } else { &self.server.http };
        let url = self.server.url("audio/transcriptions");
        let response = http.send(Method::POST, &url, cancel, |r| self.server.authorize(r).multipart(form())).await?;
        self.read(response, cancel).await
    }

    async fn read(&self, response: Response, cancel: &CancellationToken) -> AppResult<Answer> {
        let mime = response.headers().get(CONTENT_TYPE).and_then(|m| m.to_str().ok()).unwrap_or_default().to_owned();
        let body = self.server.http.bytes(response, cancel).await?;
        if let Ok(answer) = serde_json::from_slice::<Answer>(&body)
            && (answer.text.is_some() || !answer.segments().is_empty())
        {
            return Ok(answer);
        }
        // Some servers always send plain text.
        match String::from_utf8(body) {
            Ok(text) if mime.starts_with("text/plain") => Ok(Answer { text: Some(text), ..Default::default() }),
            _ => Err(self
                .server
                .invalid("sent no transcript.")
                .with_hint("Check that the endpoint and the model are made for speech recognition.")),
        }
    }
}

#[async_trait]
impl SpeechRecognizer for Recognizer {
    fn capabilities(&self) -> Capabilities {
        capabilities(&self.model)
    }

    async fn transcribe(&self, request: RecognitionRequest, cancel: &CancellationToken) -> AppResult<Recognition> {
        if request.samples.len() < MIN_SAMPLES {
            return Ok(Recognition::default());
        }
        let samples = request.samples.clone();
        let audio = tokio::task::spawn_blocking(move || wav::encode(&samples, SPEECH_RATE))
            .await
            .map_err(|e| AppError::internal(format!("The audio could not be prepared: {e}")))?;

        let whisper = is_whisper(&self.model);
        let words = request.words && !request.preview && whisper;
        let wanted = [(PROMPT, request.prompt.is_some()), (FORMAT, whisper), (GRANULARITIES, words)];
        let wanted = wanted.into_iter().filter_map(|(name, on)| on.then_some(name)).collect();
        let answer = self.refused.adapt(wanted, |allowed| self.request(&audio, &request, allowed, cancel)).await?;
        Ok(answer.into_recognition(request.language.as_deref(), words))
    }
}

fn last_chars(text: &str, count: usize) -> &str {
    let start = text.char_indices().rev().nth(count - 1).map_or(0, |(at, _)| at);
    text[start..].trim()
}

fn service_language<'a>(code: &'a str, model: &str) -> &'a str {
    match (code, takes_language_list(model)) {
        ("zh-Hans", true) => "zh-cn",
        ("zh-Hant", true) => "zh-tw",
        ("zh-Hans" | "zh-Hant", false) => "zh",
        // Cantonese came with the third large model.
        ("yue", false) if !model.contains("large-v3") => "zh",
        (code, _) => code,
    }
}

/// The formats of all services in one. Every field is optional.
#[derive(Debug, Default, Deserialize)]
struct Answer {
    text: Option<String>,
    language: Option<String>,
    languages: Option<Vec<DetectedLanguage>>,
    words: Option<Vec<TimedWord>>,
    segments: Option<Vec<Segment>>,
}

#[derive(Debug, Deserialize)]
struct DetectedLanguage {
    code: String,
}

#[derive(Debug, Deserialize)]
struct TimedWord {
    #[serde(alias = "text")]
    word: String,
    /// Seconds.
    start: f64,
    end: f64,
}

#[derive(Debug, Deserialize)]
struct Segment {
    #[serde(default)]
    text: String,
    no_speech_prob: Option<f32>,
    avg_logprob: Option<f32>,
    words: Option<Vec<TimedWord>>,
}

impl Segment {
    /// The rule of Whisper: a likely pause counts only when the text is a bad guess.
    fn is_silent(&self) -> bool {
        match (self.no_speech_prob, self.avg_logprob) {
            (Some(silence), Some(confidence)) => silence > 0.6 && confidence < -1.0,
            (Some(silence), None) => silence > 0.9,
            _ => false,
        }
    }
}

impl Answer {
    fn segments(&self) -> &[Segment] {
        self.segments.as_deref().unwrap_or_default()
    }

    fn into_recognition(self, requested: Option<&str>, words: bool) -> Recognition {
        let segments = self.segments();
        if !segments.is_empty() && segments.iter().all(Segment::is_silent) {
            return Recognition::default();
        }
        let text = match &self.text {
            Some(text) => text.trim().to_owned(),
            None => segments.iter().map(|s| s.text.as_str()).collect::<String>().trim().to_owned(),
        };
        if text.is_empty() {
            return Recognition::default();
        }
        let reported = self.language.as_deref().or_else(|| self.languages.as_ref()?.first().map(|l| l.code.as_str()));
        let language = reported
            .and_then(language_code)
            .map(|code| LanguageGuess { code: precise(code, requested).to_owned(), confidence: None });
        let timed: Vec<_> = match self.words {
            _ if !words => vec![],
            Some(list) if !list.is_empty() => list,
            _ => self.segments.unwrap_or_default().into_iter().flat_map(|s| s.words.unwrap_or_default()).collect(),
        };
        Recognition { text, language, words: timed.into_iter().filter_map(TimedWord::into_word).collect() }
    }
}

impl TimedWord {
    fn into_word(self) -> Option<Word> {
        let text = self.word.trim();
        let ms = |seconds: f64| (seconds.max(0.0) * 1000.0).round() as i64;
        let (start_ms, end_ms) = (ms(self.start), ms(self.end));
        (!text.is_empty()).then(|| Word { text: text.to_owned(), start_ms, end_ms: end_ms.max(start_ms) })
    }
}

fn language_code(reported: &str) -> Option<&'static str> {
    // Whisper has its own names for two languages.
    match reported.to_lowercase().as_str() {
        "myanmar" => Some("my"),
        "nynorsk" => Some("no"),
        _ => normalize_language(reported),
    }
}

/// Services know only one kind of Chinese. The request knows better which one it is.
fn precise<'a>(reported: &'a str, requested: Option<&'a str>) -> &'a str {
    let chinese = |code: &str| code.starts_with("zh") || code == "yue";
    match requested {
        Some(requested) if chinese(requested) && chinese(reported) => requested,
        _ => reported,
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::Fake;
    use super::*;
    use lingua_types::ErrorCode;

    const PATH: &str = "/v1/audio/transcriptions";

    fn request() -> RecognitionRequest {
        RecognitionRequest {
            samples: vec![0.25; 4_000].into(),
            language: Some("vi".into()),
            prompt: Some("Xin chào Lan.".into()),
            words: true,
            preview: false,
        }
    }

    fn recognizer(fake: &Fake, compatible: bool, model: &str) -> Recognizer {
        let config = fake.config();
        Recognizer::new(Server::new(&config, compatible).unwrap(), &config, model.into())
    }

    /// Name and value of the text fields, and the bytes of the file.
    fn fields(body: &[u8]) -> (Vec<(String, String)>, Vec<u8>) {
        let line_end = body.windows(2).position(|w| w == b"\r\n").unwrap();
        let boundary = [b"\r\n", &body[..line_end]].concat();
        let body = [b"\r\n", body].concat();
        let starts: Vec<_> =
            (0..body.len()).filter(|i| body[*i..].starts_with(&boundary)).map(|i| i + boundary.len()).collect();
        let (mut texts, mut file) = (vec![], vec![]);
        for pair in starts.windows(2) {
            let part = &body[pair[0]..pair[1] - boundary.len()];
            let split = part.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let head = String::from_utf8_lossy(&part[..split]).to_string();
            let name = head.split("name=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
            let value = part[split + 4..].to_vec();
            if name == "file" {
                assert!(head.contains("filename=\"audio.wav\"") && head.contains("audio/wav"), "{head}");
                file = value;
            } else {
                texts.push((name, String::from_utf8(value).unwrap()));
            }
        }
        (texts, file)
    }

    async fn sent_fields(fake: &Fake) -> Vec<Vec<(String, String)>> {
        fake.bodies().await.iter().map(|b| fields(b).0).collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[tokio::test]
    async fn the_current_openai_model_gets_its_own_parameters() {
        let fake = Fake::start().await;
        fake.post(PATH, r#"{"text":" Xin chào. ","languages":[{"code":"vi"}]}"#).await;
        let r = recognizer(&fake, false, "gpt-transcribe");
        let result = r.transcribe(request(), &CancellationToken::new()).await.unwrap();
        assert_eq!(result.text, "Xin chào.");
        assert_eq!(result.language, Some(LanguageGuess { code: "vi".into(), confidence: None }));
        assert!(!r.capabilities().word_timestamps && result.words.is_empty());

        let sent = &fake.mock.received_requests().await.unwrap()[0];
        assert_eq!(sent.headers["authorization"], "Bearer test-key");
        let (texts, file) = fields(&sent.body);
        assert_eq!(
            texts,
            pairs(&[
                ("model", "gpt-transcribe"),
                ("languages[]", "vi"),
                ("prompt", "Xin chào Lan."),
                ("response_format", "json"),
            ])
        );
        let (samples, rate) = wav::decode(&file).unwrap();
        assert_eq!((samples.len(), rate), (4_000, 16_000));
    }

    #[tokio::test]
    async fn whisper_reports_words_and_the_language_by_name() {
        let fake = Fake::start().await;
        let body = r#"{"task":"transcribe","language":"english","duration":1.5,"text":"Hi there",
            "words":[{"word":"Hi","start":0.0,"end":0.32},{"word":" there","start":0.32,"end":0.7004}],
            "segments":[{"id":0,"text":" Hi there","no_speech_prob":0.01,"avg_logprob":-0.2}]}"#;
        fake.post(PATH, body).await;
        let r = recognizer(&fake, true, "whisper-large-v3-turbo");
        let mut request = request();
        request.language = None;
        let result = r.transcribe(request.clone(), &CancellationToken::new()).await.unwrap();
        assert_eq!(result.language.unwrap().code, "en");
        let words: Vec<_> = result.words.iter().map(|w| (w.text.as_str(), w.start_ms, w.end_ms)).collect();
        assert_eq!(words, [("Hi", 0, 320), ("there", 320, 700)]);

        // A preview needs no word times.
        request.preview = true;
        assert!(r.transcribe(request, &CancellationToken::new()).await.unwrap().words.is_empty());
        let sent = sent_fields(&fake).await;
        let granularity = |f: &[(String, String)]| {
            f.iter().filter(|(n, _)| n == "timestamp_granularities[]").map(|(_, v)| v.clone()).collect::<Vec<_>>()
        };
        assert_eq!(granularity(&sent[0]), ["word", "segment"]);
        assert!(granularity(&sent[1]).is_empty());
        assert!(sent[1].contains(&("response_format".into(), "verbose_json".into())));
        assert!(sent[1].iter().all(|(name, _)| name != "language"));
    }

    #[test]
    fn every_answer_format_is_understood() {
        let read = |json: &str| serde_json::from_str::<Answer>(json).unwrap().into_recognition(None, true);
        assert_eq!(read(r#"{"text":"Hi"}"#), Recognition { text: "Hi".into(), ..Default::default() });
        assert_eq!(read(r#"{"text":"Hi","language":"","languages":[]}"#).language, None);
        assert_eq!(read(r#"{"text":"Hi","language":null,"words":null,"segments":null}"#).text, "Hi");
        assert_eq!(read(r#"{"segments":[{"text":" One."},{"text":" Two."}]}"#).text, "One. Two.");
        // LocalAI puts words into the segments and calls them text.
        let nested = read(r#"{"text":"Hi","segments":[{"text":"Hi","words":[{"text":"Hi","start":1.5,"end":1.2}]}]}"#);
        assert_eq!(nested.words, [Word { text: "Hi".into(), start_ms: 1500, end_ms: 1500 }]);
        assert_eq!(read(r#"{"text":"Hi","language":"myanmar"}"#).language.unwrap().code, "my");
    }

    #[test]
    fn silence_becomes_an_empty_text_but_quiet_speech_does_not() {
        let text = |silence: f32, confidence: f32| {
            let json = format!(
                r#"{{"text":"Thank you.","language":"en","segments":[{{"text":"Thank you.","no_speech_prob":{silence},"avg_logprob":{confidence}}}]}}"#
            );
            serde_json::from_str::<Answer>(&json).unwrap().into_recognition(None, false)
        };
        assert_eq!(text(0.95, -1.4), Recognition::default());
        assert_eq!(text(0.95, -0.2).text, "Thank you.");
        assert_eq!(text(0.1, -1.4).text, "Thank you.");
    }

    #[test]
    fn languages_are_mapped_in_both_directions() {
        for (code, model, want) in [
            ("zh-Hans", "gpt-transcribe", "zh-cn"),
            ("zh-Hant", "gpt-transcribe", "zh-tw"),
            ("yue", "gpt-transcribe", "yue"),
            ("zh-Hant", "whisper-1", "zh"),
            ("yue", "whisper-1", "zh"),
            ("yue", "whisper-large-v3", "yue"),
            ("ja", "whisper-1", "ja"),
        ] {
            assert_eq!(service_language(code, model), want);
        }
        assert_eq!(precise("zh-Hans", Some("zh-Hant")), "zh-Hant");
        assert_eq!(precise("zh-Hans", Some("yue")), "yue");
        assert_eq!(precise("zh-Hans", None), "zh-Hans");
        assert_eq!(precise("en", Some("zh-Hant")), "en");
    }

    #[tokio::test]
    async fn a_refused_format_is_dropped_once_and_for_all() {
        let fake = Fake::start().await;
        let refusal = r#"{"error":{"message":"response_format must be json or text"}}"#;
        fake.post_times(PATH, 1, 400, refusal).await;
        fake.post(PATH, r#"{"text":"Hi"}"#).await;
        let r = recognizer(&fake, true, "my-whisper");
        for _ in 0..2 {
            assert_eq!(r.transcribe(request(), &CancellationToken::new()).await.unwrap().text, "Hi");
        }
        let formats: Vec<_> = sent_fields(&fake)
            .await
            .into_iter()
            .map(|f| (f.iter().find(|(n, _)| n == "response_format").unwrap().1.clone(), f.len()))
            .collect();
        assert_eq!(formats, [("verbose_json".into(), 6), ("json".to_string(), 4), ("json".to_string(), 4)]);
    }

    #[tokio::test]
    async fn plain_text_is_accepted_and_other_pages_are_not() {
        for (body, mime, good) in [
            ("Hi there\n", "text/plain; charset=utf-8", true),
            ("<html>Hello</html>", "text/html", false),
            (r#"{"error":"Unexpected endpoint"}"#, "application/json", false),
        ] {
            let fake = Fake::start().await;
            fake.post_raw(PATH, body.as_bytes(), mime).await;
            let result = recognizer(&fake, true, "m").transcribe(request(), &CancellationToken::new()).await;
            match good {
                true => assert_eq!(result.unwrap().text, "Hi there"),
                false => assert_eq!(result.unwrap_err().code, ErrorCode::InvalidResponse),
            }
        }
    }

    #[tokio::test]
    async fn a_preview_is_never_repeated() {
        for (preview, requests) in [(true, 1), (false, 2)] {
            let fake = Fake::start().await;
            fake.post_times(PATH, 9, 503, "{}").await;
            let mut config = fake.config();
            config.connection.max_retries = 1;
            let r = Recognizer::new(Server::new(&config, true).unwrap(), &config, "m".into());
            let error = r.transcribe(RecognitionRequest { preview, ..request() }, &CancellationToken::new()).await;
            assert_eq!(error.unwrap_err().code, ErrorCode::ProviderFailed);
            assert_eq!(fake.bodies().await.len(), requests);
        }
    }

    #[tokio::test]
    async fn a_moment_of_sound_is_not_sent() {
        let fake = Fake::start().await;
        let request = RecognitionRequest { samples: vec![0.1; 1_000].into(), ..request() };
        let result = recognizer(&fake, true, "m").transcribe(request, &CancellationToken::new()).await;
        assert_eq!(result.unwrap(), Recognition::default());
        assert!(fake.bodies().await.is_empty());
    }

    #[tokio::test]
    async fn cancelling_ends_the_wait() {
        let fake = Fake::start().await;
        fake.post_slow(PATH).await;
        let r = recognizer(&fake, true, "m");
        let cancel = CancellationToken::new();
        let stop = async {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            cancel.cancel();
        };
        let (result, ()) = tokio::join!(r.transcribe(request(), &cancel), stop);
        assert!(result.unwrap_err().is_cancelled());
    }

    #[test]
    fn a_long_prompt_keeps_its_end() {
        assert_eq!(last_chars("một hai ba", 5), "ai ba");
        assert_eq!(last_chars("short", 400), "short");
        assert_eq!(last_chars("", 400), "");
    }
}
