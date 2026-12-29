//! Voices that run on this computer.

pub(crate) mod icu;
mod models;
mod normalize;
mod paradee;
mod piper;
mod polish;
mod sentences;
mod sounds;
mod supertonic;
mod voices;

use crate::onnx::Failure;
use async_trait::async_trait;
use lingua_audio::dsp::stretch::stretch;
use lingua_providers::{SpeechRequest, SpeechStream, SpeechSynthesizer};
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode, Voice, find_language};
use models::{Engine, Pace};
use sentences::Piece;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{Mutex, OwnedMutexGuard, mpsc};
use tokio_util::sync::CancellationToken;
use voices::{PRESETS, Preset};

pub use models::{MODELS, Model};

/// The models with a voice that speaks the language nearly at once.
pub fn fast_models(language: &str) -> impl Iterator<Item = &'static Model> {
    let is_fast = |model: &Model| PRESETS.iter().any(|preset| preset.model().id == model.id && preset.is_fast());
    MODELS.iter().filter(move |model| model.speaks(language) && is_fast(model))
}

/// Pauses at normal speed: after a sentence, after a comma, and where a sentence had to be cut between two words.
/// Supertonic itself makes 160 to 320 ms at most commas, and a cut adds about 70 ms of quiet sound.
const SENTENCE_PAUSE_MS: f32 = 220.0;
const COMMA_PAUSE_MS: f32 = 150.0;
const WORD_PAUSE_MS: f32 = 60.0;

/// Speaks with the models in `<root>/<model id>/`. Only one line is generated at a time.
pub struct LocalVoices {
    root: PathBuf,
    threads: usize,
    engines: Arc<Mutex<Engines>>,
    /// Held while a model is loading, so that nobody loads the same one once more.
    loading: Arc<Mutex<()>>,
}

/// The loaded models by their ids.
type Engines = HashMap<&'static str, Box<dyn Engine>>;

impl LocalVoices {
    pub fn new(root: impl Into<PathBuf>, threads: usize) -> Self {
        Self { root: root.into(), threads, engines: Arc::default(), loading: Arc::default() }
    }

    /// Loads the model of a voice, unless it is loaded already. The other models can speak meanwhile.
    async fn load(&self, preset: &'static Preset, is_early: bool) -> AppResult<()> {
        let model = preset.model();
        if self.engines.lock().await.contains_key(model.id) {
            return Ok(());
        }
        let (engines, loading) = (self.engines.clone(), self.loading.clone());
        let (folder, threads) = (self.root.join(model.id), self.threads);
        // In a task of its own, because whoever waits for it may give up, and the next line needs the model too.
        let work = tokio::spawn(async move {
            let _turn = loading.lock().await;
            if engines.lock().await.contains_key(model.id) {
                return Ok(());
            }
            let engine = blocking(move || {
                let mut engine = open(model, &folder, threads)?;
                if is_early {
                    // The first run of a model is slower than the others.
                    engine.say("a", preset.speaker, model.entry().languages[0], 1.0)?;
                }
                Ok(engine)
            });
            let engine = engine.await?;
            engines.lock().await.insert(model.id, engine);
            Ok(())
        });
        work.await.map_err(stopped)?
    }

    /// All loaded models, among them the one of this voice.
    async fn engines_for(&self, preset: &'static Preset) -> AppResult<OwnedMutexGuard<Engines>> {
        loop {
            self.load(preset, false).await?;
            let engines = self.engines.clone().lock_owned().await;
            // Somebody may have freed the memory just now.
            if engines.contains_key(preset.model().id) {
                return Ok(engines);
            }
        }
    }
}

#[async_trait]
impl SpeechSynthesizer for LocalVoices {
    fn capabilities(&self) -> Capabilities {
        Capabilities { streaming: true, speed: true, ..Default::default() }
    }

    async fn voices(&self) -> AppResult<Vec<Voice>> {
        let root = self.root.clone();
        blocking(move || {
            let installed: Vec<_> = MODELS.iter().filter(|m| m.is_installed(&root)).map(|m| m.id).collect();
            Ok(PRESETS.iter().map(|p| p.voice(installed.contains(&p.model().id))).collect())
        })
        .await
    }

    async fn prepare(&self, voice_id: &str) -> AppResult<()> {
        self.load(find(voice_id)?, true).await
    }

    async fn synthesize(&self, request: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream> {
        let preset = find(&request.voice_id)?;
        let language = supported(preset.model(), &request.language)?;
        let engines = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(AppError::cancelled()),
            engines = self.engines_for(preset) => engines?,
        };
        let (text, speed) = (request.text.clone(), request.tuning.speed);
        let first = blocking(move || {
            let mut line = Line::new(engines, preset, language, &text, speed);
            let first = line.next_sound()?;
            Ok((line, first))
        });
        let (mut line, first) = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(AppError::cancelled()),
            result = first => result?,
        };
        let rate = preset.model().rate;
        let Some(first) = first else { return Ok(SpeechStream::complete(vec![], rate)) };
        if line.pieces.is_empty() {
            return Ok(SpeechStream::complete(first, rate));
        }

        let (sound, chunks) = mpsc::channel(SpeechStream::CAPACITY);
        let _ = sound.try_send(Ok(first));
        let cancel = cancel.clone();
        tokio::task::spawn_blocking(move || {
            // A closed channel means that nobody listens any more.
            while !sound.is_closed() {
                let next = if cancel.is_cancelled() { Err(AppError::cancelled()) } else { line.next_sound() };
                let failed = next.is_err();
                let Some(chunk) = next.transpose() else { break };
                if sound.blocking_send(chunk).is_err() || failed {
                    break;
                }
            }
        });
        Ok(SpeechStream { rate, chunks })
    }

    async fn release(&self) {
        // A model that is loading would come into the memory afterwards.
        let _turn = self.loading.lock().await;
        let mut engines = self.engines.clone().lock_owned().await;
        // Freeing hundreds of megabytes takes a moment.
        let _ = tokio::task::spawn_blocking(move || engines.clear()).await;
    }
}

/// One request while it is spoken. Holds the models, so that lines follow each other.
struct Line {
    engines: OwnedMutexGuard<Engines>,
    preset: &'static Preset,
    language: &'static str,
    pieces: VecDeque<Piece>,
    /// Silence before the next piece.
    pause_ms: f32,
    speed: f32,
}

impl Line {
    fn new(
        engines: OwnedMutexGuard<Engines>,
        preset: &'static Preset,
        language: &'static str,
        text: &str,
        speed: f32,
    ) -> Self {
        let speed = if speed.is_finite() { speed.clamp(0.5, 2.0) } else { 1.0 };
        let pieces = sentences::split(&normalize::for_speech(text, language), language).into();
        Self { engines, preset, language, pieces, pause_ms: 0.0, speed }
    }

    /// Generates the next piece that makes a sound, with the pause before it.
    fn next_sound(&mut self) -> AppResult<Option<Vec<f32>>> {
        let model = self.preset.model();
        let rate = model.rate;
        while let Some(piece) = self.pieces.pop_front() {
            let pace = model.pace(self.language, &piece);
            let (native, mut rest) = share_speed(pace, self.speed);
            let mut samples = self.say(&piece, native)?;
            if polish::is_too_short(&samples, rate, sentences::effort(&piece.text)) {
                let again = self.say(&piece, pace.slowest)?;
                if again.len() > samples.len() {
                    samples = again;
                    rest *= native / pace.slowest;
                }
            }
            if samples.is_empty() {
                continue;
            }
            if (rest - 1.0).abs() > 0.01 {
                samples = stretch(&samples, rate, rest);
            }
            let pause = std::mem::replace(&mut self.pause_ms, pause_after(&piece));
            let mut sound = vec![0.0; (pause / self.speed * rate as f32 / 1000.0) as usize];
            sound.append(&mut samples);
            return Ok(Some(sound));
        }
        Ok(None)
    }

    fn say(&mut self, piece: &Piece, speed: f32) -> AppResult<Vec<f32>> {
        let model = self.preset.model();
        let engine = self.engines.get_mut(model.id).ok_or_else(not_loaded)?;
        let samples = engine.say(&piece.text, self.preset.speaker, self.language, speed)?;
        Ok(polish::polish(&samples, model.rate))
    }
}

fn pause_after(piece: &Piece) -> f32 {
    match piece.text.chars().next_back() {
        _ if piece.ends_sentence => SENTENCE_PAUSE_MS,
        Some(last) if last.is_alphanumeric() => WORD_PAUSE_MS,
        _ => COMMA_PAUSE_MS,
    }
}

/// Splits the wanted speed into the part the model can do clearly and the rest.
fn share_speed(pace: Pace, speed: f32) -> (f32, f32) {
    let wanted = pace.normal * speed;
    let native = wanted.clamp(pace.slowest, pace.fastest);
    (native, wanted / native)
}

fn open(model: &Model, folder: &Path, threads: usize) -> AppResult<Box<dyn Engine>> {
    if !folder.is_dir() {
        let message = format!("The voices of {} are not installed.", model.name);
        return Err(AppError::new(ErrorCode::ModelNotInstalled, message)
            .with_hint("Download the model in Settings, under Advanced."));
    }
    if !model.is_complete(folder) {
        return Err(not_loaded());
    }
    model.open(folder, threads)
}

fn find(voice_id: &str) -> AppResult<&'static Preset> {
    Preset::find(voice_id).ok_or_else(|| {
        AppError::new(ErrorCode::NotFound, "The selected voice does not exist any more.")
            .with_hint("Choose another voice in the voice library.")
    })
}

fn supported(model: &Model, language: &str) -> AppResult<&'static str> {
    model.entry().languages.iter().copied().find(|l| l.eq_ignore_ascii_case(language)).ok_or_else(|| {
        let name = find_language(language).map_or(language, |l| l.name);
        AppError::new(ErrorCode::UnsupportedLanguage, format!("The selected voice does not speak {name}."))
            .with_hint("Choose a voice for this language in the voice library.")
    })
}

fn not_loaded() -> AppError {
    AppError::new(ErrorCode::ModelLoadFailed, "The local voice could not be loaded.")
        .with_hint("Delete the model in Settings, under Advanced, and download it again.")
}

fn cannot_speak() -> AppError {
    AppError::new(ErrorCode::ProviderFailed, "The local voice could not speak this line.")
}

fn load_failed(Failure(reason): Failure) -> AppError {
    tracing::error!(reason, "a voice could not be loaded");
    not_loaded()
}

fn speech_failed(Failure(reason): Failure) -> AppError {
    tracing::error!(reason, "a voice could not speak");
    cannot_speak()
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(work).await.map_err(stopped)?
}

fn stopped(error: tokio::task::JoinError) -> AppError {
    AppError::internal(format!("The local voice stopped unexpectedly: {error}."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recognition::{LocalRecognizer, RecognitionModel};
    use lingua_audio::dsp::{SPEECH_RATE, peak, resample::resample, rms};
    use lingua_providers::{RecognitionRequest, SpeechRecognizer};
    use lingua_types::VoiceTuning;
    use std::time::Instant;

    fn request(voice: &str, language: &str, text: &str, speed: f32) -> SpeechRequest {
        SpeechRequest {
            text: text.into(),
            language: language.into(),
            voice_id: voice.into(),
            tuning: VoiceTuning { speed, ..Default::default() },
        }
    }

    /// The installed voices of the test computer, if there are any.
    fn installed() -> Option<LocalVoices> {
        std::env::var_os("LINGUA_TEST_MODELS").map(|models| LocalVoices::new(models, 4))
    }

    async fn code(voices: &LocalVoices, voice: &str, language: &str) -> ErrorCode {
        let result = voices.synthesize(&request(voice, language, "Hi", 1.0), &CancellationToken::new()).await;
        result.err().unwrap().code
    }

    #[test]
    fn the_model_does_only_the_speed_it_can_do_clearly() {
        let pace = Pace { normal: 1.0, slowest: 0.8, fastest: 1.25 };
        assert_eq!(share_speed(pace, 1.2), (1.2, 1.0));
        assert_eq!(share_speed(pace, 2.0), (1.25, 1.6));
        assert_eq!(share_speed(pace, 0.5), (0.8, 0.625));
    }

    #[test]
    fn a_comma_is_a_shorter_pause_than_the_end_of_a_sentence() {
        let pauses = |text: &str| sentences::split(text, "vi").iter().map(pause_after).collect::<Vec<_>>();
        let text = "Nếu ngày mai trời không mưa nữa, chúng ta sẽ lên núi từ sáng sớm.";
        assert_eq!(pauses(text), [COMMA_PAUSE_MS, SENTENCE_PAUSE_MS]);
        assert_eq!(pauses(&"word ".repeat(40)), [WORD_PAUSE_MS, SENTENCE_PAUSE_MS]);
    }

    #[test]
    fn short_sentences_are_not_hurried() {
        let pace =
            |model, language, text| Model::find(model).unwrap().pace(language, &sentences::split(text, language)[0]);
        let supertonic = |language, text| pace("supertonic-3", language, text);
        // The model speaks slower, and the tempo of the audio does the rest.
        assert_eq!(share_speed(supertonic("vi", "Có."), 1.5), (1.0, 1.5));
        assert_eq!(share_speed(supertonic("vi", "Chúng ta phải đi ngay."), 1.0), (1.4, 1.0));
        assert_eq!(share_speed(supertonic("fr", "Il faut partir."), 1.2), (1.15, 1.2));
        assert_eq!(share_speed(supertonic("ja", "早く逃げて！"), 0.9), (0.95 * 0.9, 1.0));
        let long = "Chúng ta phải rời khỏi nơi này trước khi trời sáng.";
        assert_eq!(share_speed(supertonic("vi", long), 1.1), (1.4 * 1.1, 1.0));
        let piper = |text| pace("piper-vi-vais1000", "vi", text);
        assert_eq!(piper("Có."), piper(long));
    }

    #[tokio::test]
    async fn voices_are_listed_before_they_are_installed() {
        let voices = LocalVoices::new("no such folder", 1);
        let all = voices.voices().await.unwrap();
        assert_eq!(all.len(), PRESETS.len());
        assert!(all.iter().all(|v| !v.installed && v.model_id.is_some() && v.license.is_some()));
        assert!(all.iter().any(|v| v.speaks("vi")) && all.iter().all(|v| !v.speaks("th")));
    }

    #[tokio::test]
    async fn a_line_that_cannot_be_spoken_says_why() {
        let voices = LocalVoices::new("no such folder", 1);
        assert_eq!(code(&voices, "supertonic-3/F1", "en").await, ErrorCode::ModelNotInstalled);
        assert_eq!(code(&voices, "supertonic-3/F1", "zh-Hans").await, ErrorCode::UnsupportedLanguage);
        assert_eq!(code(&voices, "piper-vi-vais1000/vais1000", "en").await, ErrorCode::UnsupportedLanguage);
        assert_eq!(code(&voices, "supertonic-3/F9", "en").await, ErrorCode::NotFound);
        assert_eq!(voices.prepare("supertonic-3/F1").await.unwrap_err().code, ErrorCode::ModelNotInstalled);
        let cancel = CancellationToken::new();
        cancel.cancel();
        let cancelled = voices.synthesize(&request("supertonic-3/F1", "en", "Hi", 1.0), &cancel).await;
        assert!(cancelled.err().unwrap().is_cancelled());
    }

    #[tokio::test]
    async fn an_incomplete_model_is_an_error_and_not_a_crash() {
        let root = std::env::temp_dir().join(format!("lingua-incomplete-{}", std::process::id()));
        std::fs::create_dir_all(root.join("supertonic-3")).unwrap();
        let result = code(&LocalVoices::new(&root, 1), "supertonic-3/F1", "en").await;
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(result, ErrorCode::ModelLoadFailed);
    }

    /// Says something without a model.
    struct Hum;

    impl Engine for Hum {
        fn say(&mut self, _: &str, _: voices::Speaker, _: &str, _: f32) -> AppResult<Vec<f32>> {
            Ok((0..12_000).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect())
        }
    }

    #[tokio::test]
    async fn a_voice_speaks_while_another_one_is_loading() {
        let voices = LocalVoices::new("no such folder", 1);
        voices.engines.lock().await.insert("piper-vi-vais1000", Box::new(Hum));
        let loading = voices.loading.lock().await;
        let line = request("piper-vi-vais1000/vais1000", "vi", "Chào anh.", 1.0);
        let sound = voices.synthesize(&line, &CancellationToken::new()).await.unwrap().collect().await.unwrap();
        assert!(!sound.0.is_empty());

        // The memory is free only when nothing can come into it any more.
        let moment = std::time::Duration::from_millis(50);
        assert!(tokio::time::timeout(moment, voices.release()).await.is_err());
        assert!(!voices.engines.lock().await.is_empty());
        drop(loading);
        voices.release().await;
        assert!(voices.engines.lock().await.is_empty());
    }

    #[tokio::test]
    async fn sentences_arrive_one_after_the_other() {
        let Some(voices) = installed() else { return };
        let line = request("piper-vi-vais1000/vais1000", "vi", "Chào anh. Anh khỏe không? Tôi tên là David.", 1.0);
        let mut stream = voices.synthesize(&line, &CancellationToken::new()).await.unwrap();
        assert_eq!(stream.rate, 22_050);
        let mut chunks = vec![];
        while let Some(chunk) = stream.chunks.recv().await {
            chunks.push(chunk.unwrap());
        }
        assert_eq!(chunks.len(), 3);
        for chunk in &chunks {
            assert_eq!((chunk[0], chunk[chunk.len() - 1]), (0.0, 0.0), "clicks");
            assert!(
                (0.2..1.0).contains(&peak(chunk)) && (0.04..0.15).contains(&rms(chunk)),
                "{} {}",
                peak(chunk),
                rms(chunk)
            );
        }
        let music = request("piper-vi-vais1000/vais1000", "vi", "♪ ...", 1.0);
        let silent = voices.synthesize(&music, &CancellationToken::new()).await.unwrap();
        assert!(silent.collect().await.unwrap().0.is_empty());
    }

    #[tokio::test]
    async fn unusual_text_is_never_a_failure() {
        let Some(voices) = installed() else { return };
        let say = async |text: &str, speed| {
            let line = request("supertonic-3/F2-M1", "vi", text, speed);
            let stream = voices.synthesize(&line, &CancellationToken::new()).await.unwrap();
            let (samples, rate) = stream.collect().await.unwrap();
            assert!(samples.iter().all(|s| s.abs() <= 1.0), "{text}");
            samples.len() as f32 / rate as f32
        };
        for nothing in ["", "  \n ", "?!…", "«» — ♪ ", "😀🎉"] {
            assert_eq!(say(nothing, 1.0).await, 0.0, "{nothing:?}");
        }
        for speed in [0.0, 100.0, f32::NAN] {
            assert!((0.1..3.0).contains(&say("Vâng.", speed).await), "{speed}");
        }
        for text in [
            "😀 Vâng 🎉",
            "สวัสดีครับ",
            "你好，世界",
            "\u{0}a\u{200d}\u{fffd}",
            "1.234.567,89 km/h",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ] {
            assert!(say(text, 2.0).await < 20.0, "{text:?}");
        }
    }

    #[tokio::test]
    async fn speed_changes_the_length() {
        let Some(voices) = installed() else { return };
        let mut lengths = vec![];
        for speed in [0.5, 1.0, 2.0] {
            let line = request("supertonic-3/F1", "en", "We have to leave this place before the sun comes up.", speed);
            let (samples, rate) =
                voices.synthesize(&line, &CancellationToken::new()).await.unwrap().collect().await.unwrap();
            assert_eq!(rate, 44_100);
            lengths.push(samples.len() as f32 / rate as f32);
        }
        // The model chooses its pauses anew every time.
        assert!(lengths[0] > 1.4 * lengths[1] && lengths[1] > 1.4 * lengths[2], "{lengths:?}");
    }

    #[tokio::test]
    async fn short_lines_are_never_silent() {
        let Some(voices) = installed() else { return };
        let mut totals = vec![];
        for (speed, shortest) in [(1.0, 0.2), (2.0, 0.1)] {
            let mut total = 0.0;
            for voice in ["supertonic-3/F1", "supertonic-3/M1"] {
                for text in ["Có.", "Đi!", "Vâng.", "Không!"] {
                    let line = request(voice, "vi", text, speed);
                    let stream = voices.synthesize(&line, &CancellationToken::new()).await.unwrap();
                    let (samples, rate) = stream.collect().await.unwrap();
                    let length = samples.len() as f32 / rate as f32;
                    assert!(length > shortest, "{voice} {text} at {speed}: {length} s");
                    total += length;
                }
            }
            totals.push(total);
        }
        // One word varies too much to compare it alone.
        assert!(totals[0] > 1.5 * totals[1], "{totals:?}");
    }

    #[tokio::test]
    async fn a_recogniser_understands_every_word() {
        let Some(voices) = installed() else { return };
        let model = RecognitionModel::Cohere;
        let folder = Path::new(&std::env::var_os("LINGUA_TEST_MODELS").unwrap()).join(model.id());
        let recogniser = LocalRecognizer::new(model, folder, 4);
        let letters = |text: &str| text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        for (voice, language, text) in [
            ("F1", "vi", "Không ai biết chuyện gì đã xảy ra với anh ấy sau đêm hôm đó."),
            ("M2", "vi", "Mày điên à? Bỏ súng xuống ngay!"),
            ("M2", "en", "She opened the window, looked down at the street, and smiled for the first time in weeks."),
            ("F1", "ko", "공항에 도착했을 때 왜 나한테 전화하지 않았어?"),
        ] {
            let line = request(&format!("supertonic-3/{voice}"), language, text, 1.0);
            let stream = voices.synthesize(&line, &CancellationToken::new()).await.unwrap();
            let (samples, rate) = stream.collect().await.unwrap();
            let request = RecognitionRequest {
                samples: resample(&samples, rate, SPEECH_RATE).into(),
                language: Some(language.into()),
                prompt: None,
                words: false,
                preview: false,
                draft: None,
                before: None,
            };
            let heard = recogniser.transcribe(request, &CancellationToken::new()).await.unwrap().text;
            assert_eq!(letters(&heard), letters(text));
        }
    }

    #[tokio::test]
    async fn quick_voices_obey_the_speed_and_survive_every_text() {
        let Some(voices) = installed() else { return };
        for voice in voices.voices().await.unwrap() {
            if !voice.installed || voice.provider_name == "Supertonic 3" {
                continue;
            }
            let (id, language) = (voice.voice_id.as_str(), voice.languages[0].as_str());
            let (line, word) = match language {
                "vi" => ("Cô ấy mở cửa sổ, nhìn xuống đường và mỉm cười lần đầu tiên sau nhiều tuần.", "Vâng."),
                "de" => ("Sie öffnete das Fenster, sah auf die Straße und lächelte zum ersten Mal.", "Ja."),
                "fr" => ("Elle a ouvert la fenêtre, a regardé la rue et a souri pour la première fois.", "Oui."),
                "es" => ("Ella abrió la ventana, miró hacia la calle y sonrió por primera vez.", "Sí."),
                "zh-Hans" => ("她打开窗户，看着下面的街道，几个星期以来第一次露出了微笑。", "好的。"),
                _ => ("She opened the window, looked down at the street, and smiled for the first time.", "Yes."),
            };
            let length = async |text: &str, speed| {
                let line = request(id, language, text, speed);
                let stream = voices.synthesize(&line, &CancellationToken::new()).await.unwrap();
                let (samples, rate) = stream.collect().await.unwrap();
                assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{id} {text}");
                samples.len() as f32 / rate as f32
            };
            let normal = length(line, 1.0).await;
            for speed in [0.5, 0.7, 1.3, 2.0] {
                let real = normal / length(line, speed).await;
                // The models round every sound to whole frames, so this is never exact.
                assert!((real / speed - 1.0).abs() < 0.25, "{id}: {real} instead of {speed}");
            }
            assert!(length(word, 1.0).await > 0.15, "{id} {word}");
            for text in
                ["", "?!…", "👋", "12345678901234567890", "Zxqv'Ŋß-\u{301}", "مرحبا 你好 Привет", &"a".repeat(400)]
            {
                length(text, 1.0).await;
            }
        }
    }

    #[tokio::test]
    async fn nobody_listening_ends_the_line() {
        let Some(voices) = installed() else { return };
        let text = "Tôi sẽ kể cho anh nghe một câu chuyện rất dài về ngôi nhà cũ. ".repeat(30);
        for voice in ["piper-vi-vais1000/vais1000", "supertonic-3/F1"] {
            let long = request(voice, "vi", &text, 1.0);
            let short = request(voice, "vi", "Chào anh.", 1.0);
            drop(voices.synthesize(&long, &CancellationToken::new()).await.unwrap());

            let cancel = CancellationToken::new();
            let stream = voices.synthesize(&long, &cancel).await.unwrap();
            cancel.cancel();
            assert!(stream.collect().await.unwrap_err().is_cancelled());

            let start = Instant::now();
            let next = voices.synthesize(&short, &CancellationToken::new()).await.unwrap();
            assert!(!next.collect().await.unwrap().0.is_empty());
            assert!(start.elapsed().as_secs() < 10, "the next line waited for a line that nobody hears");
        }
        voices.release().await;
        assert!(voices.engines.lock().await.is_empty());
    }
}
