//! Voices that run on this computer: Supertonic 3 for 31 languages, and the
//! small Piper voice for Vietnamese.

mod icu;
mod normalize;
mod polish;
mod sentences;
mod vietnamese;
mod voices;

use async_trait::async_trait;
use lingua_audio::dsp::stretch::stretch;
use lingua_providers::{SpeechRequest, SpeechStream, SpeechSynthesizer};
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode, Voice, find_language};
use sentences::Piece;
use sherpa_onnx::{GenerationConfig, OfflineTts, OfflineTtsConfig};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{Mutex, OwnedMutexGuard, mpsc};
use tokio_util::sync::CancellationToken;
use vietnamese::Syllables;
use voices::{PRESETS, Preset};

/// Pause after a sentence and after a comma, at normal speed.
const SENTENCE_PAUSE_MS: f32 = 220.0;
const COMMA_PAUSE_MS: f32 = 60.0;
/// Steps of the Supertonic model. More take longer and sound the same.
const STEPS: i32 = 5;

/// Effort of sentences that Supertonic cannot say as fast as others.
const SHORT: usize = 30;
const VERY_SHORT: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Model {
    Supertonic,
    Piper,
}

/// Native speeds of a voice in one language.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pace {
    /// Sounds natural and is understood best.
    normal: f32,
    /// Outside of these limits words get lost, so LINGUA changes the tempo of the audio instead.
    slowest: f32,
    fastest: f32,
}

impl Model {
    /// Best first.
    pub const ALL: [Self; 2] = [Self::Supertonic, Self::Piper];

    pub fn id(self) -> &'static str {
        match self {
            Self::Supertonic => "supertonic-3",
            Self::Piper => "piper-vi-vais1000",
        }
    }

    pub fn speaks(self, language: &str) -> bool {
        voices::languages(self).iter().any(|l| l.eq_ignore_ascii_case(language))
    }

    /// The model behind the id of a voice.
    pub fn of_voice(voice_id: &str) -> Option<Self> {
        Preset::find(voice_id).map(|p| p.model)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Supertonic => "Supertonic 3",
            Self::Piper => "Piper",
        }
    }

    fn license(self) -> &'static str {
        match self {
            Self::Supertonic => "OpenRAIL-M",
            Self::Piper => "CC BY 4.0",
        }
    }

    fn files(self) -> &'static [&'static str] {
        match self {
            Self::Supertonic => &[
                "duration_predictor.int8.onnx",
                "text_encoder.int8.onnx",
                "vector_estimator.int8.onnx",
                "vocoder.int8.onnx",
                "tts.json",
                "unicode_indexer.bin",
                "voice.bin",
            ],
            Self::Piper => &["vi_VN-vais1000-medium.onnx", "tokens.txt", "lexicon-vi.txt"],
        }
    }

    fn rate(self) -> u32 {
        match self {
            Self::Supertonic => 44_100,
            Self::Piper => 22_050,
        }
    }

    /// Measured with a recogniser on eight sentences in each language, spoken by F1 and M2.
    /// Inside of these limits about 3 % of the characters are wrong at most. Not far above
    /// `fastest` it is 10 to 50 % in most languages. Slow Vietnamese loses words and gets
    /// pauses of several seconds.
    fn pace(self, language: &str) -> Pace {
        let (normal, slowest, fastest) = match (self, language) {
            (Self::Piper, _) => (1.0, 0.7, 1.3),
            (_, "vi") => (1.4, 1.25, 1.65),
            (_, "fr") => (1.15, 0.9, 1.45),
            (_, "de" | "es") => (1.1, 0.9, 1.3),
            (_, "en" | "pt") => (1.05, 0.8, 1.25),
            (_, "it") => (1.0, 0.8, 1.25),
            (_, "id" | "ru") => (1.05, 0.9, 1.2),
            (_, "ko") => (1.0, 0.8, 1.2),
            (_, "hi") => (1.0, 0.8, 1.15),
            (_, "ja") => (0.95, 0.8, 1.1),
            // Not measured.
            _ => (1.05, 0.9, 1.2),
        };
        Pace { normal, slowest, fastest }
    }

    /// Supertonic cannot hurry through a short sentence: it says only a part of it, or nothing.
    /// Measured with the same recogniser on one to eight words, spoken by two to ten voices.
    fn pace_of(self, language: &str, piece: &Piece) -> Pace {
        let pace = self.pace(language);
        match (self, language, sentences::effort(&piece.text)) {
            // At 1.4 only 23 of 52 sentences were understood, at 1.2 102 of 116, at 1.0 111 of 118.
            (Self::Supertonic, "vi", 0..=VERY_SHORT) => Pace { normal: 1.0, slowest: 0.8, fastest: 1.0 },
            // For example Vietnamese: 27 of 28 at 1.4, 19 of 28 at 1.65.
            (Self::Supertonic, _, 0..=SHORT) => Pace { fastest: pace.normal, ..pace },
            _ => pace,
        }
    }

    /// The number that makes the model speak at `speed`.
    fn speed_setting(self, speed: f32) -> f32 {
        match self {
            Self::Supertonic => speed,
            // Piper rounds every sound up to whole frames, so its setting changes only about
            // half of the length. Measured from 0.5 to 1.8: length = 0.47 + 0.53 / setting.
            Self::Piper => 0.53 / (1.0 / speed - 0.47),
        }
    }

    fn is_installed(self, root: &Path) -> bool {
        let folder = root.join(self.id());
        self.files().iter().all(|f| folder.join(f).is_file())
    }
}

/// Speaks with the models in `<root>/<model id>/`. Only one line is generated at a time.
pub struct LocalVoices {
    root: PathBuf,
    threads: usize,
    engines: Arc<Mutex<Engines>>,
}

type Engines = HashMap<Model, Engine>;

struct Engine {
    tts: OfflineTts,
    /// Only the Piper voice needs help with foreign words.
    syllables: Option<Syllables>,
}

impl LocalVoices {
    pub fn new(root: impl Into<PathBuf>, threads: usize) -> Self {
        Self { root: root.into(), threads, engines: Arc::default() }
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
            let installed = Model::ALL.map(|m| (m, m.is_installed(&root)));
            Ok(PRESETS.iter().map(|p| p.voice(installed.contains(&(p.model, true)))).collect())
        })
        .await
    }

    async fn prepare(&self, voice_id: &str) -> AppResult<()> {
        let preset = find(voice_id)?;
        let mut engines = self.engines.clone().lock_owned().await;
        let (root, threads) = (self.root.clone(), self.threads);
        blocking(move || {
            if engines.contains_key(&preset.model) {
                return Ok(());
            }
            let language = voices::languages(preset.model)[0];
            // The first run of a model is slower than the others.
            engine(&mut engines, preset.model, &root, threads)?.say("a", preset, language, 1.0).map(drop)
        })
        .await
    }

    async fn synthesize(&self, request: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream> {
        let preset = find(&request.voice_id)?;
        let language = supported(preset.model, &request.language)?;
        let engines = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(AppError::cancelled()),
            engines = self.engines.clone().lock_owned() => engines,
        };
        let (text, speed) = (request.text.clone(), request.tuning.speed);
        let (root, threads) = (self.root.clone(), self.threads);
        let first = blocking(move || {
            let mut line = Line::new(engines, preset, language, &text, speed);
            engine(&mut line.engines, preset.model, &root, threads)?;
            let first = line.next_sound()?;
            Ok((line, first))
        });
        let (mut line, first) = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(AppError::cancelled()),
            result = first => result?,
        };
        let rate = preset.model.rate();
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
        let pieces = sentences::split(&normalize::for_speech(text, language)).into();
        Self { engines, preset, language, pieces, pause_ms: 0.0, speed }
    }

    /// Generates the next piece that makes a sound, with the pause before it.
    fn next_sound(&mut self) -> AppResult<Option<Vec<f32>>> {
        let rate = self.preset.model.rate();
        while let Some(piece) = self.pieces.pop_front() {
            let pace = self.preset.model.pace_of(self.language, &piece);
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
            let pause = std::mem::replace(
                &mut self.pause_ms,
                if piece.ends_sentence { SENTENCE_PAUSE_MS } else { COMMA_PAUSE_MS },
            );
            let mut sound = vec![0.0; (pause / self.speed * rate as f32 / 1000.0) as usize];
            sound.append(&mut samples);
            return Ok(Some(sound));
        }
        Ok(None)
    }

    fn say(&self, piece: &Piece, speed: f32) -> AppResult<Vec<f32>> {
        let engine = self.engines.get(&self.preset.model).ok_or_else(not_loaded)?;
        let samples = engine.say(&piece.text, self.preset, self.language, speed)?;
        Ok(polish::polish(&samples, self.preset.model.rate()))
    }
}

/// Splits the wanted speed into the part the model can do clearly and the rest.
fn share_speed(pace: Pace, speed: f32) -> (f32, f32) {
    let wanted = pace.normal * speed;
    let native = wanted.clamp(pace.slowest, pace.fastest);
    (native, wanted / native)
}

/// The loaded model. Loads it when it is needed for the first time.
fn engine<'a>(engines: &'a mut Engines, model: Model, root: &Path, threads: usize) -> AppResult<&'a Engine> {
    Ok(match engines.entry(model) {
        Entry::Occupied(loaded) => loaded.into_mut(),
        Entry::Vacant(empty) => empty.insert(Engine::load(model, &root.join(model.id()), threads)?),
    })
}

impl Engine {
    fn load(model: Model, folder: &Path, threads: usize) -> AppResult<Self> {
        if !folder.is_dir() {
            return Err(AppError::new(
                ErrorCode::ModelNotInstalled,
                format!("The voices of {} are not installed.", model.name()),
            )
            .with_hint("Download the model in Settings, under Models."));
        }
        // sherpa-onnx ends the whole program when it cannot read a file.
        if !model.files().iter().all(|f| folder.join(f).is_file()) {
            return Err(not_loaded());
        }
        let file = |name: &str| Some(folder.join(name).to_string_lossy().into_owned());
        let mut config = OfflineTtsConfig::default();
        config.model.num_threads = threads as i32;
        let mut syllables = None;
        match model {
            Model::Supertonic => {
                let supertonic = &mut config.model.supertonic;
                supertonic.duration_predictor = file("duration_predictor.int8.onnx");
                supertonic.text_encoder = file("text_encoder.int8.onnx");
                supertonic.vector_estimator = file("vector_estimator.int8.onnx");
                supertonic.vocoder = file("vocoder.int8.onnx");
                supertonic.tts_json = file("tts.json");
                supertonic.unicode_indexer = file("unicode_indexer.bin");
                supertonic.voice_style = file("voice.bin");
            }
            Model::Piper => {
                config.model.vits.model = file("vi_VN-vais1000-medium.onnx");
                config.model.vits.tokens = file("tokens.txt");
                config.model.vits.lexicon = file("lexicon-vi.txt");
                let list = std::fs::read_to_string(folder.join("lexicon-vi.txt")).map_err(|_| not_loaded())?;
                syllables = Some(Syllables::parse(&list));
            }
        }
        let tts = OfflineTts::create(&config).ok_or_else(not_loaded)?;
        Ok(Self { tts, syllables })
    }

    fn say(&self, text: &str, preset: &Preset, language: &str, speed: f32) -> AppResult<Vec<f32>> {
        let respelled = self.syllables.as_ref().map(|s| s.respell(text));
        let config = GenerationConfig {
            sid: preset.speaker,
            speed: preset.model.speed_setting(speed),
            num_steps: STEPS,
            extra: Some([("lang".to_owned(), language.into())].into()),
            ..Default::default()
        };
        let audio = self
            .tts
            .generate_with_config(respelled.as_deref().unwrap_or(text), &config, None::<fn(&[f32], f32) -> bool>)
            .ok_or_else(|| AppError::new(ErrorCode::ProviderFailed, "The local voice could not speak this line."))?;
        Ok(audio.samples().to_vec())
    }
}

fn find(voice_id: &str) -> AppResult<&'static Preset> {
    Preset::find(voice_id).ok_or_else(|| {
        AppError::new(ErrorCode::NotFound, "The selected voice does not exist any more.")
            .with_hint("Choose another voice in the voice library.")
    })
}

fn supported(model: Model, language: &str) -> AppResult<&'static str> {
    voices::languages(model).iter().copied().find(|l| l.eq_ignore_ascii_case(language)).ok_or_else(|| {
        let name = find_language(language).map_or(language, |l| l.name);
        AppError::new(ErrorCode::UnsupportedLanguage, format!("The selected voice does not speak {name}."))
            .with_hint("Choose a voice for this language in the voice library.")
    })
}

fn not_loaded() -> AppError {
    AppError::new(ErrorCode::ModelLoadFailed, "The local voice could not be loaded.")
        .with_hint("Delete the model in Settings, under Models, and download it again.")
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| AppError::internal(format!("The local voice stopped unexpectedly: {e}.")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_audio::dsp::{peak, rms};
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
    fn short_sentences_are_not_hurried() {
        let pace = |model: Model, language, text| model.pace_of(language, &sentences::split(text)[0]);
        let (supertonic, piper) = (Model::Supertonic, Model::Piper);
        // The model speaks slower, and the tempo of the audio does the rest.
        assert_eq!(share_speed(pace(supertonic, "vi", "Có."), 1.5), (1.0, 1.5));
        assert_eq!(share_speed(pace(supertonic, "vi", "Chúng ta phải đi ngay."), 1.0), (1.4, 1.0));
        assert_eq!(share_speed(pace(supertonic, "fr", "Il faut partir."), 1.2), (1.15, 1.2));
        assert_eq!(share_speed(pace(supertonic, "ja", "早く逃げて！"), 0.9), (0.95 * 0.9, 1.0));
        let long = "Chúng ta phải rời khỏi nơi này trước khi trời sáng.";
        assert_eq!(pace(supertonic, "vi", long), supertonic.pace("vi"));
        assert_eq!(pace(piper, "vi", "Có."), piper.pace("vi"));
    }

    #[test]
    fn every_speed_can_be_set() {
        assert!((Model::Piper.speed_setting(1.0) - 1.0).abs() < 1e-3);
        for language in voices::languages(Model::Supertonic) {
            for model in [Model::Supertonic, Model::Piper] {
                let pace = model.pace(language);
                assert!(pace.slowest < pace.normal && pace.normal < pace.fastest);
                for speed in [pace.slowest, pace.fastest] {
                    assert!((0.5..2.0).contains(&model.speed_setting(speed)), "{language}");
                }
            }
        }
    }

    #[tokio::test]
    async fn voices_are_listed_before_they_are_installed() {
        let voices = LocalVoices::new("no such folder", 1);
        let all = voices.voices().await.unwrap();
        assert_eq!(all.len(), 11);
        assert!(all.iter().all(|v| !v.installed && v.model_id.is_some() && v.license.is_some()));
        assert!(all.iter().filter(|v| v.speaks("vi")).count() == 11 && all.iter().all(|v| !v.speaks("th")));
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
    async fn nobody_listening_ends_the_line() {
        let Some(voices) = installed() else { return };
        let text = "Tôi sẽ kể cho anh nghe một câu chuyện rất dài về ngôi nhà cũ. ".repeat(30);
        let long = request("piper-vi-vais1000/vais1000", "vi", &text, 1.0);
        let short = request("piper-vi-vais1000/vais1000", "vi", "Chào anh.", 1.0);
        drop(voices.synthesize(&long, &CancellationToken::new()).await.unwrap());

        let cancel = CancellationToken::new();
        let stream = voices.synthesize(&long, &cancel).await.unwrap();
        cancel.cancel();
        assert!(stream.collect().await.unwrap_err().is_cancelled());

        let start = Instant::now();
        let next = voices.synthesize(&short, &CancellationToken::new()).await.unwrap();
        assert!(!next.collect().await.unwrap().0.is_empty());
        assert!(start.elapsed().as_secs() < 5, "the next line waited for a line that nobody hears");
        voices.release().await;
        assert!(voices.engines.lock().await.is_empty());
    }
}
