//! Loads the models and runs them on one piece of audio.

use super::RecognitionModel;
use super::cohere::Cohere;
use super::words::words;
use crate::onnx::{Graph, Result, failed};
use lingua_audio::dsp::SPEECH_RATE;
use lingua_providers::{Recognition, Said};
use lingua_types::{AppError, AppResult, ErrorCode, LANGUAGES, Language, LanguageGuess, normalize_language};
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// A loaded model.
pub trait Engine: Send {
    /// Transcribes one piece of at most [`super::split::MAX_PIECE`] samples. The model knows
    /// `language`. `draft` are words that somebody else has written for the sound, and `before` is the
    /// line that it goes on from; a model that cannot use them ignores them. `stop` ends the work early
    /// if the model can do that; the result is worthless then.
    fn transcribe(
        &mut self,
        samples: &[f32],
        language: Option<&'static Language>,
        draft: Option<&str>,
        before: Option<&Said>,
        stop: &CancellationToken,
    ) -> Result<Recognition>;

    /// The language that is spoken, without the text. `None` when the model cannot tell.
    fn language(&mut self, _samples: &[f32]) -> Result<Option<LanguageGuess>> {
        Ok(None)
    }
}

impl RecognitionModel {
    fn files(self) -> &'static [&'static str] {
        match self {
            Self::Cohere => &["cohere-encoder.int8.onnx", "cohere-decoder.int8.onnx", "tokens.txt"],
            Self::QwenAsr => &[
                "conv_frontend.onnx",
                "encoder.int8.onnx",
                "decoder.int8.onnx",
                "tokenizer/vocab.json",
                "tokenizer/merges.txt",
                "tokenizer/tokenizer_config.json",
            ],
            Self::Parakeet => &["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"],
            Self::WhisperSmall => &["small-encoder.int8.onnx", "small-decoder.int8.onnx", "small-tokens.txt"],
        }
    }

    pub(super) fn load(self, folder: &Path, threads: usize) -> AppResult<Box<dyn Engine>> {
        let load_failed = |message: String| AppError::new(ErrorCode::ModelLoadFailed, message);
        // sherpa-onnx may end the whole process when a file is missing, so look first.
        let present = |file: &&str| folder.join(file).metadata().is_ok_and(|m| m.is_file() && m.len() > 0);
        if let Some(file) = self.files().iter().find(|f| !present(f)) {
            tracing::error!(model = self.id(), file, "a model file is missing or empty");
            return Err(load_failed(format!("The speech recognition model {} is incomplete.", self.name()))
                .with_hint("Delete the model in Settings, under Advanced, and download it again."));
        }
        let engine: Result<Box<dyn Engine>> = match self {
            Self::Cohere => Cohere::load(folder, &Graph::new(threads)).map(|e| Box::new(e) as _),
            _ => Sherpa::load(self, folder, threads).map(|e| Box::new(e) as _),
        };
        engine.map_err(|failure| {
            tracing::error!(model = self.id(), reason = failure.0, "a model could not be loaded");
            load_failed(format!("The speech recognition model {} could not be loaded.", self.name())).with_hint(
                "Close other programs to free memory. If that does not help, delete the model in Settings, \
                 under Advanced, and download it again.",
            )
        })
    }
}

impl Engine for Cohere {
    fn transcribe(
        &mut self,
        samples: &[f32],
        language: Option<&'static Language>,
        draft: Option<&str>,
        before: Option<&Said>,
        stop: &CancellationToken,
    ) -> Result<Recognition> {
        let name = language.and_then(|l| RecognitionModel::Cohere.own_name(l));
        Cohere::transcribe(self, samples, name, draft, before, stop)
    }
}

/// So much of a line tells its language.
const TELLING: usize = 4 * SPEECH_RATE as usize;

/// The three models that sherpa-onnx runs. A running call cannot be stopped.
struct Sherpa {
    model: RecognitionModel,
    recognizer: OfflineRecognizer,
}

impl Sherpa {
    fn load(model: RecognitionModel, folder: &Path, threads: usize) -> Result<Self> {
        let folder = folder.to_str().ok_or_else(|| failed("the folder name is not valid Unicode"))?;
        let path = |file: &str| Some(format!("{folder}/{file}"));
        let mut config = OfflineRecognizerConfig::default();
        let c = &mut config.model_config;
        c.num_threads = i32::try_from(threads).unwrap_or(1).max(1);
        match model {
            RecognitionModel::QwenAsr => {
                c.qwen3_asr.conv_frontend = path("conv_frontend.onnx");
                c.qwen3_asr.encoder = path("encoder.int8.onnx");
                c.qwen3_asr.decoder = path("decoder.int8.onnx");
                c.qwen3_asr.tokenizer = path("tokenizer");
                c.tokens = Some(String::new());
            }
            RecognitionModel::Parakeet => {
                c.transducer.encoder = path("encoder.int8.onnx");
                c.transducer.decoder = path("decoder.int8.onnx");
                c.transducer.joiner = path("joiner.int8.onnx");
                c.tokens = path("tokens.txt");
                c.model_type = Some("nemo_transducer".into());
            }
            RecognitionModel::WhisperSmall => {
                c.whisper.encoder = path("small-encoder.int8.onnx");
                c.whisper.decoder = path("small-decoder.int8.onnx");
                c.whisper.tail_paddings = 300;
                c.tokens = path("small-tokens.txt");
            }
            RecognitionModel::Cohere => return Err(failed("sherpa-onnx cannot run this model")),
        }
        let recognizer = OfflineRecognizer::create(&config).ok_or_else(|| failed("sherpa-onnx refused the model"))?;
        Ok(Self { model, recognizer })
    }
}

impl Engine for Sherpa {
    fn transcribe(
        &mut self,
        samples: &[f32],
        language: Option<&'static Language>,
        _draft: Option<&str>,
        _before: Option<&Said>,
        _stop: &CancellationToken,
    ) -> Result<Recognition> {
        let seconds = samples.len() as f32 / SPEECH_RATE as f32;
        let stream = self.recognizer.create_stream();
        if let Some(name) = language.and_then(|l| self.model.own_name(l))
            && self.model != RecognitionModel::Parakeet
        {
            stream.set_option("language", name);
        }
        match self.model {
            RecognitionModel::QwenAsr => stream.set_option("max_new_tokens", &qwen_budget(seconds).to_string()),
            RecognitionModel::WhisperSmall => {
                // The defaults cut off languages that need many tokens, such as Thai and Hindi.
                stream.set_option("max_tokens_per_second", "20");
                stream.set_option("max_context_tokens", "-1");
                if language.is_none() {
                    stream.set_option("language_candidates", &whisper_candidates());
                    stream.set_option("top_k_langs", "99");
                }
            }
            _ => {}
        }
        stream.accept_waveform(SPEECH_RATE as i32, samples);
        self.recognizer.decode(&stream);
        let result = stream.get_result().ok_or_else(|| failed("sherpa-onnx returned no result"))?;
        let detected = normalize_language(&result.lang).filter(|_| language.is_none()).map(|code| LanguageGuess {
            code: code.to_owned(),
            confidence: result.lang_probs.iter().find(|p| p.lang == result.lang).map(|p| p.prob),
        });
        Ok(Recognition {
            text: result.text.trim().to_owned(),
            language: detected,
            words: words(
                &result.tokens,
                &result.timestamps.unwrap_or_default(),
                &result.durations.unwrap_or_default(),
                seconds,
            ),
        })
    }

    fn language(&mut self, samples: &[f32]) -> Result<Option<LanguageGuess>> {
        let beginning = &samples[..samples.len().min(TELLING)];
        if self.model != RecognitionModel::QwenAsr {
            return Ok(self.transcribe(beginning, None, None, None, &CancellationToken::new())?.language);
        }
        // Each answer begins with the name of the language and a mark, and sherpa-onnx cuts both off. Before the
        // mark is written, it takes the name for text. The name has one token, or a few of them.
        for tokens in ["2", "3", "4"] {
            let stream = self.recognizer.create_stream();
            stream.set_option("max_new_tokens", tokens);
            stream.accept_waveform(SPEECH_RATE as i32, beginning);
            self.recognizer.decode(&stream);
            let answer = stream.get_result().ok_or_else(|| failed("sherpa-onnx returned no result"))?.text;
            let guess = named_language(&answer);
            if guess.is_some() || !answer.trim().starts_with("language") {
                return Ok(guess);
            }
        }
        Ok(None)
    }
}

/// The language at the beginning of an answer of Qwen3-ASR, for example "language Thai".
fn named_language(answer: &str) -> Option<LanguageGuess> {
    let code = normalize_language(answer.trim().strip_prefix("language ")?)?;
    Some(LanguageGuess { code: code.to_owned(), confidence: None })
}

/// Longest text of Qwen3-ASR in tokens. Audio takes 13 tokens per second, and audio, prompt and
/// text share 512 places.
fn qwen_budget(seconds: f32) -> usize {
    ((seconds * 20.0) as usize).clamp(32, 224)
}

/// Whisper may only pick languages that LINGUA can name. Otherwise noise often becomes Nynorsk or Welsh.
fn whisper_candidates() -> String {
    let mut names: Vec<_> = LANGUAGES.iter().filter_map(|l| RecognitionModel::WhisperSmall.own_name(l)).collect();
    names.sort_unstable();
    // sherpa-onnx refuses the list when a code occurs twice, and both kinds of Chinese are "zh".
    names.dedup();
    names.join(",")
}

#[cfg(test)]
mod tests {
    use super::super::split::MAX_PIECE;
    use super::*;

    #[test]
    fn a_missing_file_is_reported_before_the_model_is_opened() {
        let folder = std::env::temp_dir().join(format!("lingua-recognition-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // An empty file is as bad as none.
        std::fs::write(folder.join("encoder.int8.onnx"), b"").unwrap();
        for model in RecognitionModel::ALL {
            let error = model.load(&folder, 1).err().unwrap();
            assert_eq!(error.code, ErrorCode::ModelLoadFailed);
            assert!(error.message.contains(model.name()), "{}", error.message);
            assert!(error.hint.unwrap().contains("download it again"));
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn whisper_candidates_are_unique() {
        let list = whisper_candidates();
        let mut names: Vec<_> = list.split(',').collect();
        assert!(names.contains(&"zh") && names.contains(&"vi") && !names.contains(&"yue"));
        let all = names.len();
        names.dedup();
        assert_eq!(names.len(), all);
    }

    #[test]
    fn qwen_names_the_language_before_the_text() {
        let code = |answer| named_language(answer).map(|guess| guess.code);
        assert_eq!(code("language Thai").as_deref(), Some("th"));
        assert_eq!(code("language Chinese").as_deref(), Some("zh-Hans"));
        assert_eq!(code("language Filipino ").as_deref(), Some("tl"));
        for nothing in ["language", "language Filip", "language None", "Thai", ""] {
            assert_eq!(code(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn the_text_of_the_longest_piece_fits_into_qwen() {
        let seconds = MAX_PIECE as f32 / SPEECH_RATE as f32;
        assert!(seconds as usize * 13 + qwen_budget(seconds) < 512 - 20);
        assert_eq!(qwen_budget(0.5), 32);
    }
}
