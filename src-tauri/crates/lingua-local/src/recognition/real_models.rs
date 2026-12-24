//! Tests with the real models. They run only when `LINGUA_TEST_MODELS` names a folder with
//! one sub-folder for each model id. `cargo test -p lingua-local real_models -- --nocapture
//! --test-threads=1` shows the measured times. The DLLs of the target folder have to be copied next
//! to the test program first, otherwise Windows offers its own, older `onnxruntime.dll`.

use super::*;
use lingua_audio::dsp::{SPEECH_RATE, resample::resample, wav};
use lingua_providers::{Recognition, RecognitionRequest, SpeechRecognizer};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const COHERE_WAVS: &str = "cohere-transcribe-2-nano/test_wavs";
const PARAKEET_WAVS: &str = "parakeet-tdt-0.6b-v3/test_wavs";

struct Bench {
    folder: PathBuf,
    recognizer: Arc<LocalRecognizer>,
}

impl Bench {
    /// `None` when there are no models to test with.
    async fn open(model: RecognitionModel) -> Option<Self> {
        let folder = PathBuf::from(std::env::var_os("LINGUA_TEST_MODELS")?);
        let recognizer = Arc::new(LocalRecognizer::new(model, folder.join(model.id()), 4));
        let started = Instant::now();
        recognizer.prepare().await.unwrap();
        println!("{}: ready after {} ms", model.id(), started.elapsed().as_millis());
        Some(Self { folder, recognizer })
    }

    fn request(&self, file: &str, language: Option<&str>) -> RecognitionRequest {
        let (samples, rate) = wav::decode(&std::fs::read(self.folder.join(file)).unwrap()).unwrap();
        RecognitionRequest {
            samples: resample(&samples, rate, SPEECH_RATE).into(),
            language: language.map(Into::into),
            prompt: None,
            words: true,
            preview: false,
        }
    }

    async fn transcribe(&self, file: &str, language: Option<&str>) -> Recognition {
        let request = self.request(file, language);
        let seconds = request.samples.len() as f32 / SPEECH_RATE as f32;
        let started = Instant::now();
        let line = self.recognizer.transcribe(request, &CancellationToken::new()).await.unwrap();
        let took = started.elapsed().as_secs_f32();
        println!("{seconds:.1} s in {:.0} ms, factor {:.2}: {}", took * 1000.0, took / seconds, line.text);
        line
    }
}

#[track_caller]
fn assert_contains(line: &Recognition, words: &[&str]) {
    for word in words {
        assert!(line.text.contains(word), "\"{word}\" is missing in \"{}\"", line.text);
    }
}

#[tokio::test]
async fn cohere_writes_what_was_said() {
    let Some(bench) = Bench::open(RecognitionModel::Cohere).await else { return };
    for (file, language, words) in [
        ("vi_vn-1675__row_000005", Some("vi"), ["danh từ", "chữ viết hoa"]),
        ("vi_vn-1675__row_000005", None, ["danh từ", "chữ viết hoa"]),
        ("en_us-1671__row_000110", Some("en"), ["Congress", "pornography"]),
        ("ko_kr-1679__row_000071", Some("ko"), ["콘서트", "취소"]),
        ("cmn_hans_cn-1972__row_000562", Some("zh-Hant"), ["很多人", "恐龙"]),
    ] {
        let line = bench.transcribe(&format!("{COHERE_WAVS}/{file}.wav"), language).await;
        assert_contains(&line, &words);
        assert_eq!(line.language.map(|l| l.code).as_deref(), language);
        assert!(line.words.is_empty());
    }
}

#[tokio::test]
async fn cohere_gives_the_model_back_when_a_finished_line_comes() {
    let Some(bench) = Bench::open(RecognitionModel::Cohere).await else { return };
    let mut preview = bench.request(&format!("{COHERE_WAVS}/en_us-1852__row_000300.wav"), Some("en"));
    preview.preview = true;
    let recognizer = bench.recognizer.clone();
    let running = tokio::spawn(async move { recognizer.transcribe(preview, &CancellationToken::new()).await });
    tokio::time::sleep(Duration::from_millis(100)).await;

    let line = bench.transcribe(&format!("{PARAKEET_WAVS}/en.wav"), Some("en")).await;
    assert_contains(&line, &["country"]);
    assert!(running.await.unwrap().unwrap_err().is_cancelled());
}

/// While a line is spoken it comes again and again, each time a little longer. The text of the last
/// time makes the next one faster, and must not change it.
#[tokio::test]
async fn cohere_writes_a_growing_line_like_one_it_has_never_heard() {
    let Some(bench) = Bench::open(RecognitionModel::Cohere).await else { return };
    for (file, language) in [
        ("vi_vn-1675__row_000005", "vi"),
        ("en_us-1671__row_000110", "en"),
        ("ja_jp-1744__row_000641", "ja"),
        ("fr_fr-1765__row_000184", "fr"),
    ] {
        let line = bench.request(&format!("{COHERE_WAVS}/{file}.wav"), Some(language));
        let write = async |samples: &[f32]| {
            let request = RecognitionRequest { samples: samples.into(), ..line.clone() };
            let started = Instant::now();
            let text = bench.recognizer.transcribe(request, &CancellationToken::new()).await.unwrap().text;
            (text, started.elapsed().as_millis())
        };
        let line = &line.samples[..line.samples.len().min(6 * SPEECH_RATE as usize)];
        // Every sound is new here, so nothing is known about it.
        let mut new = vec![];
        let lengths: Vec<_> = (28_800..line.len()).step_by(28_800).chain([line.len()]).collect();
        for length in &lengths {
            write(&[0.01; 8_000]).await;
            new.push(write(&line[..*length]).await);
        }
        write(&[0.01; 8_000]).await;
        for (length, (text, took)) in lengths.iter().zip(new) {
            let known = write(&line[..*length]).await;
            println!("{} ms of {language}: {took} ms, after a shorter one {} ms", length / 16, known.1);
            assert_eq!(known.0, text);
        }
    }
}

#[tokio::test]
async fn qwen_writes_what_was_said() {
    let Some(bench) = Bench::open(RecognitionModel::QwenAsr).await else { return };
    let japanese = bench.transcribe("qwen3-asr-0.6b/test_wavs/ja1.wav", Some("ja")).await;
    assert_contains(&japanese, &["運動神経", "要求"]);
    let detected = bench.transcribe("qwen3-asr-0.6b/test_wavs/ja1.wav", None).await;
    assert_contains(&detected, &["運動神経", "要求"]);
    assert_eq!(detected.language, None);
    let vietnamese = bench.transcribe(&format!("{COHERE_WAVS}/vi_vn-1675__row_000005.wav"), Some("vi")).await;
    assert_contains(&vietnamese, &["luôn bắt đầu bằng"]);
}

#[tokio::test]
async fn parakeet_writes_what_was_said_and_when() {
    let Some(bench) = Bench::open(RecognitionModel::Parakeet).await else { return };
    let line = bench.transcribe(&format!("{PARAKEET_WAVS}/en.wav"), Some("en")).await;
    assert_contains(&line, &["Ask not what your country can do for you"]);
    let joined: Vec<_> = line.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(joined.join(" "), line.text);
    assert!(line.words.iter().all(|w| w.start_ms < w.end_ms));
    assert!(line.words.windows(2).all(|w| w[0].end_ms <= w[1].start_ms));

    assert_contains(&bench.transcribe(&format!("{PARAKEET_WAVS}/de.wav"), None).await, &["Wurst"]);
    assert_contains(&bench.transcribe("qwen3-asr-0.6b/test_wavs/ru1.wav", Some("ru")).await, &["Барсук", "побег"]);
}

#[tokio::test]
async fn parakeet_joins_the_pieces_of_a_long_recording() {
    let Some(bench) = Bench::open(RecognitionModel::Parakeet).await else { return };
    let line = bench.transcribe(&format!("{COHERE_WAVS}/en_us-1852__row_000300.wav"), Some("en")).await;
    assert_contains(&line, &["use of blogs", "perspectives"]);
    let joined: Vec<_> = line.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(joined.join(" "), line.text);
    assert!(line.words.windows(2).all(|w| w[0].end_ms <= w[1].start_ms));
    assert!(line.words.last().unwrap().end_ms > 18_000);
}

#[tokio::test]
async fn whisper_writes_what_was_said_and_names_the_language() {
    let Some(bench) = Bench::open(RecognitionModel::WhisperSmall).await else { return };
    for (file, language, words) in [
        (format!("{PARAKEET_WAVS}/de.wav"), "de", ["Ende", "Wurst"]),
        ("qwen3-asr-0.6b/test_wavs/ja1.wav".into(), "ja", ["運動", "要求"]),
    ] {
        let line = bench.transcribe(&file, None).await;
        assert_contains(&line, &words);
        let guess = line.language.unwrap();
        assert_eq!(guess.code, language);
        assert!(guess.confidence.unwrap() > 0.8, "{:?}", guess.confidence);
    }
    let requested = bench.transcribe(&format!("{PARAKEET_WAVS}/fr.wav"), Some("fr")).await;
    assert_eq!(requested.language.unwrap().confidence, None);
}
