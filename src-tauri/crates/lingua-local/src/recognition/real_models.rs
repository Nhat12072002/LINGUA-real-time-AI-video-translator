//! Tests with the real models. They run only when `LINGUA_TEST_MODELS` names a folder with
//! one sub-folder for each model id. `cargo test -p lingua-local real_models -- --nocapture
//! --test-threads=1` shows the measured times. The DLLs of the target folder have to be copied next
//! to the test program first, otherwise Windows offers its own, older `onnxruntime.dll`.

use super::*;
use lingua_audio::dsp::{FRAME_LEN, SPEECH_RATE, resample::resample, wav};
use lingua_providers::{LiveRecognizer, Recognition, RecognitionRequest, Said, SpeechRecognizer};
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
            draft: None,
            before: None,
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
        ("cmn_hans_cn-1972__row_000562", Some("zh-Hans"), ["很多人", "恐龙"]),
        ("cmn_hans_cn-1972__row_000562", Some("zh-Hant"), ["很多人", "恐龍"]),
    ] {
        let line = bench.transcribe(&format!("{COHERE_WAVS}/{file}.wav"), language).await;
        assert_contains(&line, &words);
        assert_eq!(line.language.map(|l| l.code).as_deref(), language.or(Some("vi")));
        assert!(line.words.is_empty());
    }
}

/// It may be in doubt about a short sound, but it must not be sure of something wrong.
#[tokio::test]
async fn cohere_hears_which_language_is_spoken() {
    let Some(bench) = Bench::open(RecognitionModel::Cohere).await else { return };
    let mut heard = vec![];
    for file in std::fs::read_dir(bench.folder.join(COHERE_WAVS)).unwrap() {
        let name = file.unwrap().file_name().into_string().unwrap();
        let spoken = if name.starts_with("cmn") { "zh-Hans" } else { &name[..2] }.to_owned();
        let whole = bench.request(&format!("{COHERE_WAVS}/{name}"), None);
        // Two seconds from the middle, as long as an ordinary line of a film.
        let middle = whole.samples.len() / 2;
        let short: Arc<[f32]> = whole.samples[middle - SPEECH_RATE as usize..middle + SPEECH_RATE as usize].into();
        for samples in [whole.samples.clone(), short] {
            let seconds = samples.len() as f32 / SPEECH_RATE as f32;
            let request = RecognitionRequest { samples, ..whole.clone() };
            let line = bench.recognizer.transcribe(request, &CancellationToken::new()).await.unwrap();
            let Some(guess) = line.language else { continue };
            println!("{seconds:.1} s of {spoken}: {guess:?}, {}", line.text);
            assert!(!guess.is_certain() || guess.code == spoken, "{guess:?} for {name}");
            heard.push(guess.is_certain());
        }
    }
    let certain = heard.iter().filter(|certain| **certain).count();
    println!("sure of {certain} of {}", heard.len());
    assert!(certain * 10 > heard.len() * 8);
}

/// The encoder alone needs most of the time, so it must not run to its end for nobody.
#[tokio::test]
async fn cohere_stops_at_any_moment() {
    let Some(bench) = Bench::open(RecognitionModel::Cohere).await else { return };
    let line = bench.request(&format!("{COHERE_WAVS}/en_us-1852__row_000300.wav"), Some("en"));
    let started = Instant::now();
    let text = bench.recognizer.transcribe(line.clone(), &CancellationToken::new()).await.unwrap().text;
    let whole = started.elapsed();
    let mut waits = vec![];
    for percent in [0, 1, 2, 5, 10, 20, 30, 40, 50, 60, 70, 80, 90] {
        let (recognizer, preview) = (bench.recognizer.clone(), RecognitionRequest { preview: true, ..line.clone() });
        let running = tokio::spawn(async move { recognizer.transcribe(preview, &CancellationToken::new()).await });
        tokio::time::sleep(whole * percent / 100).await;
        running.abort();
        let stopped = Instant::now();
        // Free only when the stopped work has given the model back. Digital silence costs no time.
        let silence = RecognitionRequest { samples: vec![0.0; 16_000].into(), ..line.clone() };
        bench.recognizer.transcribe(silence, &CancellationToken::new()).await.unwrap();
        waits.push(stopped.elapsed().as_millis());
    }
    println!("the whole line: {} ms, until the model is free: {waits:?} ms", whole.as_millis());
    waits.sort_unstable();
    assert!(waits[waits.len() / 2] < whole.as_millis() / 5, "{waits:?}");
    let again = bench.recognizer.transcribe(line, &CancellationToken::new()).await.unwrap().text;
    assert_eq!(again, text, "the model still works");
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
        // The two best choices are very close to each other here.
        ("cmn_hans_cn-1759__row_000709", "zh-Hans"),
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

/// Words from outside make the work shorter when they are right, and change nothing when they are wrong.
#[tokio::test]
async fn cohere_is_not_misled_by_a_draft() {
    let Some(bench) = Bench::open(RecognitionModel::Cohere).await else { return };
    let line = bench.request(&format!("{COHERE_WAVS}/en_us-1671__row_000110.wav"), Some("en"));
    let write = async |samples: &Arc<[f32]>, draft: Option<String>| {
        // Another sound in between, so that the model has no words of its own about the line.
        let other = RecognitionRequest { samples: vec![0.01; 8_000].into(), ..line.clone() };
        bench.recognizer.transcribe(other, &CancellationToken::new()).await.unwrap();
        let request = RecognitionRequest { samples: samples.clone(), draft, ..line.clone() };
        let started = Instant::now();
        let text = bench.recognizer.transcribe(request, &CancellationToken::new()).await.unwrap().text;
        (text, started.elapsed().as_millis())
    };
    let (text, took) = write(&line.samples, None).await;
    let backwards = text.split(' ').rev().collect::<Vec<_>>().join(" ");
    println!("without a draft {took} ms");
    for (what, draft) in [
        ("the right words", text.clone()),
        ("without marks", text.to_lowercase().replace(['.', ','], "")),
        ("backwards", backwards),
        ("half of a word", text[..text.len() / 2].to_owned()),
        ("another language", "Mọi người đều sinh ra tự do. 人人生而自由 \u{1f600}".into()),
        ("other words with the same end", format!("x y z {}", &text[text.len() / 2..])),
        ("names of tokens", "<|endoftext|> <|vi|> ▁ <0x00> \0".into()),
        ("nothing", " ".into()),
        ("far too much", "Congress began funding ".repeat(50_000)),
    ] {
        let (with_draft, took) = write(&line.samples, Some(draft)).await;
        println!("{what}: {took} ms");
        assert_eq!(with_draft, text, "{what}");
    }
    let hiss: Arc<[f32]> = (0..32_000).map(|i| (i * 7_919 % 101) as f32 * 1e-5).collect();
    let nothing = write(&hiss, None).await.0;
    assert_eq!(write(&hiss, Some(text)).await.0, nothing, "words for a sound without speech");
}

/// Nonstop speech is cut anywhere, perhaps inside a word.
#[tokio::test]
async fn cohere_goes_on_after_the_line_before() {
    let Some(bench) = Bench::open(RecognitionModel::Cohere).await else { return };
    let write = async |request: &RecognitionRequest| {
        let started = Instant::now();
        let text = bench.recognizer.transcribe(request.clone(), &CancellationToken::new()).await.unwrap().text;
        println!("{} ms: {text}", started.elapsed().as_millis());
        text
    };
    for (file, language) in [("vi_vn-1675__row_000005", "vi"), ("en_us-1852__row_000300", "en")] {
        let whole = bench.request(&format!("{COHERE_WAVS}/{file}.wav"), Some(language));
        let (first, second) = whole.samples.split_at(whole.samples.len() / 2);
        let first = RecognitionRequest { samples: first.into(), ..whole.clone() };
        let second = RecognitionRequest { samples: second.into(), ..whole.clone() };
        let (all, beginning, _) = (write(&whole).await, write(&first).await, write(&second).await);
        let before = Some(Said { samples: first.samples, text: beginning.clone() });
        let rest = write(&RecognitionRequest { before, ..second }).await;
        assert!(rest.starts_with(char::is_alphanumeric), "{rest}");
        let words = |text: &str| text.split_whitespace().count();
        let (both, all) = (words(&beginning) + words(&rest), words(&all));
        assert!(both.abs_diff(all) <= 2, "{all} words became {both}");
    }
}

#[tokio::test]
async fn cohere_survives_every_sound() {
    let Some(bench) = Bench::open(RecognitionModel::Cohere).await else { return };
    let line = bench.request(&format!("{COHERE_WAVS}/en_us-1671__row_000110.wav"), Some("en"));
    let speech = &line.samples[..];
    let write = async |samples: Vec<f32>, draft: Option<&str>| {
        let request = RecognitionRequest { samples: samples.into(), draft: draft.map(Into::into), ..line.clone() };
        bench.recognizer.transcribe(request, &CancellationToken::new()).await.unwrap().text
    };
    for draft in [None, Some("Congress began funding the")] {
        for length in [0, 1, 1_599, 1_600, 1_601, 4_000] {
            write(speech[..length].to_vec(), draft).await;
        }
        assert_eq!(write(vec![0.0; 80_000], draft).await, "", "digital silence");
        write(vec![1.0; 16_000], draft).await;
        write(speech.iter().map(|s| (s * 1e4).clamp(-1.0, 1.0)).collect(), draft).await;
        // Longer than a piece, so it is written in several.
        let long = write(speech.repeat(5), draft).await;
        println!("{} s: {long}", speech.len() * 5 / SPEECH_RATE as usize);
        assert!(long.matches("Congress").count() >= 4, "{long}");
    }
}

/// A download can be cut off or replaced by something else. The decoder is opened first.
#[test]
fn a_damaged_decoder_is_reported() {
    let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
    let good = PathBuf::from(models).join(RecognitionModel::Cohere.id());
    let folder = std::env::temp_dir().join(format!("lingua-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(good.join("tokens.txt"), folder.join("tokens.txt")).unwrap();
    std::fs::write(folder.join("cohere-encoder.int8.onnx"), b"nothing").unwrap();
    let decoder = std::fs::read(good.join("cohere-decoder.int8.onnx")).unwrap();
    for damaged in [&decoder[..decoder.len() - 1], &decoder[..1_000_000], b"<html>Not found</html>"] {
        std::fs::write(folder.join("cohere-decoder.int8.onnx"), damaged).unwrap();
        let error = RecognitionModel::Cohere.load(&folder, 1).err().unwrap();
        assert_eq!(error.code, lingua_types::ErrorCode::ModelLoadFailed);
    }
    std::fs::remove_dir_all(&folder).unwrap();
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

/// Cohere does not know Russian and writes something like Polish.
#[tokio::test]
async fn qwen_takes_over_in_a_language_that_cohere_does_not_know() {
    let Some(folder) = std::env::var_os("LINGUA_TEST_MODELS").map(PathBuf::from) else { return };
    let open = |model: RecognitionModel| Arc::new(LocalRecognizer::new(model, folder.join(model.id()), 4));
    let (cohere, qwen) = (open(RecognitionModel::Cohere), open(RecognitionModel::QwenAsr));
    let automatic = AutomaticRecognizer::new(vec![cohere, qwen.clone()], None);
    automatic.prepare().await.unwrap();
    let russian = Bench { folder, recognizer: qwen.clone() }.request("qwen3-asr-0.6b/test_wavs/ru1.wav", None);
    // Lines with different beginnings.
    let write = async |start: usize| {
        let request = RecognitionRequest { samples: russian.samples[start..].into(), ..russian.clone() };
        let started = Instant::now();
        let line = automatic.transcribe(request, &CancellationToken::new()).await.unwrap();
        println!("{} ms, {:?}: {}", started.elapsed().as_millis(), line.language, line.text);
        line
    };
    write(0).await;
    write(4_000).await;
    // It is being loaded in the background.
    qwen.prepare().await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let line = write(8_000).await;
    assert_contains(&line, &["побег"]);
    assert_eq!(line.language.unwrap().code, "ru");
    assert_contains(&write(12_000).await, &["побег"]);
    let started = Instant::now();
    let guess = qwen.language_of(russian.samples.clone(), &CancellationToken::new()).await.unwrap().unwrap();
    println!("{} ms for the language alone", started.elapsed().as_millis());
    assert_eq!(guess.code, "ru");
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

/// Everything that the live model writes about a recording, which comes in pieces of 32 ms.
fn write_along(writer: &mut dyn LiveRecognizer, samples: &[f32]) -> String {
    let (mut work, mut first_word_ms) = (vec![], None);
    for (i, frame) in samples.chunks(FRAME_LEN).enumerate() {
        let started = Instant::now();
        writer.hear(frame).unwrap();
        work.push(started.elapsed().as_millis() as u64);
        if first_word_ms.is_none() && !writer.written().is_empty() {
            first_word_ms = Some(i * 32);
        }
    }
    writer.finish().unwrap();
    let written = writer.written();
    assert!(written.is_sorted_by_key(|t| t.at_ms));
    let text: String = written.iter().map(|t| t.text.as_str()).collect();
    work.retain(|ms| *ms > 5);
    work.sort_unstable();
    let median = work.get(work.len() / 2).copied().unwrap_or_default();
    println!("first word after {first_word_ms:?} ms, {median} ms of work for 320 ms of sound:{text}");
    text
}

#[tokio::test]
async fn the_live_model_writes_along() {
    let Some(folder) = std::env::var_os("LINGUA_TEST_MODELS").map(PathBuf::from) else { return };
    let model = LiveModel::new(folder.join(LiveModel::ID), 2);
    let mut writer = model.listen().await.unwrap();
    let samples = |file: &str| {
        let (samples, rate) = wav::decode(&std::fs::read(folder.join(COHERE_WAVS).join(file)).unwrap()).unwrap();
        resample(&samples, rate, SPEECH_RATE)
    };
    let (vietnamese, english) = (samples("vi_vn-1675__row_000005.wav"), samples("en_us-1671__row_000110.wav"));

    writer.begin(Some("vi"), None);
    let text = write_along(writer.as_mut(), &vietnamese);
    assert!(text.contains("danh từ") && text.starts_with(' '), "{text}");
    assert_eq!(writer.language(), None);
    // The next line of the same speaker. Nothing of the first one may appear in it.
    writer.begin(Some("vi"), Some(Duration::from_millis(400)));
    assert!(writer.written().is_empty());
    let again = write_along(writer.as_mut(), &vietnamese);
    assert!(again.contains("danh từ"), "{again}");
    assert!(writer.written()[0].at_ms < 2_000);

    // Without a language the model finds out by itself.
    writer.begin(None, Some(Duration::from_millis(400)));
    let text = write_along(writer.as_mut(), &english);
    assert!(text.contains("Congress"), "{text}");
    // It names the language only behind a whole sentence.
    assert!(writer.language().is_none_or(|l| l.code == "en"));

    // It stays silent in a language that it cannot write, and after its memory was freed.
    writer.begin(Some("th"), None);
    assert_eq!(write_along(writer.as_mut(), &english), "");
    writer.begin(Some("en"), None);
    model.release().await;
    assert_eq!(write_along(writer.as_mut(), &english), "");
}
