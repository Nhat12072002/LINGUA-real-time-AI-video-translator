//! Voice prints: a list of numbers that is similar for two lines of one person.

use crate::onnx::Failure;
use crate::vad::SileroDetector;
use async_trait::async_trait;
use lingua_audio::dsp::{FRAME_LEN, SPEECH_RATE};
use lingua_providers::{SpeakerIdentifier, VoiceDetector};
use lingua_types::{AppError, AppResult, ErrorCode};
use sherpa_onnx::{SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Less speech than this says nothing about a voice.
const LEAST_SPEECH: usize = SPEECH_RATE as usize / 2;
/// Probability from which a frame counts as speech.
const SPEECH: f32 = 0.4;
/// Frames kept around speech. Only longer pauses are left out: cutting every
/// short one doubled the share of lines that did not match their own speaker.
const MARGIN: usize = 4;

/// Computes voice prints with a CAM++ model. Loads on first use.
pub struct VoicePrints {
    model: PathBuf,
    threads: usize,
    engine: Arc<Mutex<Option<Engine>>>,
}

struct Engine {
    extractor: SpeakerEmbeddingExtractor,
    detector: SileroDetector,
}

impl VoicePrints {
    pub fn new(model_file: impl Into<PathBuf>, threads: usize) -> Self {
        Self { model: model_file.into(), threads, engine: Arc::default() }
    }

    /// Runs `work` with the loaded engine, away from the async tasks.
    async fn with_engine<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Engine) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let (engine, model, threads) = (self.engine.clone(), self.model.clone(), self.threads);
        tokio::task::spawn_blocking(move || {
            let mut engine = engine.lock().unwrap_or_else(|e| e.into_inner());
            if engine.is_none() {
                *engine = Some(Engine::load(&model, threads)?);
            }
            engine.as_mut().map_or_else(|| Err(failed("the model is not loaded")), work)
        })
        .await
        .map_err(failed)?
    }
}

#[async_trait]
impl SpeakerIdentifier for VoicePrints {
    async fn prepare(&self) -> AppResult<()> {
        // The first run of a model is slower than the others.
        self.with_engine(|engine| engine.print(&[0.0; SPEECH_RATE as usize]).map(drop)).await
    }

    async fn voice_print(&self, samples: Arc<[f32]>) -> AppResult<Option<Vec<f32>>> {
        self.with_engine(move |engine| {
            let speech = engine.speech(&samples).map_err(|Failure(reason)| failed(reason))?;
            speech.map(|s| engine.print(&s)).transpose()
        })
        .await
    }

    async fn release(&self) {
        let engine = self.engine.clone();
        // Waits for a running computation, so it must not block the async task.
        let _ = tokio::task::spawn_blocking(move || engine.lock().unwrap_or_else(|e| e.into_inner()).take()).await;
    }
}

impl Engine {
    fn load(model: &Path, threads: usize) -> AppResult<Self> {
        // sherpa-onnx ends the whole program when it cannot read the file.
        if !model.is_file() {
            return Err(not_loaded());
        }
        let config = SpeakerEmbeddingExtractorConfig {
            model: Some(model.to_string_lossy().into_owned()),
            num_threads: threads as i32,
            ..Default::default()
        };
        let extractor = SpeakerEmbeddingExtractor::create(&config).ok_or_else(not_loaded)?;
        Ok(Self { extractor, detector: SileroDetector::new(SPEECH)? })
    }

    /// The line without long pauses, or `None` when hardly anything was said.
    fn speech(&mut self, samples: &[f32]) -> crate::onnx::Result<Option<Vec<f32>>> {
        self.detector.reset();
        let (frames, _) = samples.as_chunks::<FRAME_LEN>();
        let spoken = frames
            .iter()
            .map(|f| Ok(self.detector.probability(f)? >= SPEECH))
            .collect::<crate::onnx::Result<Vec<bool>>>()?;
        if spoken.iter().filter(|s| **s).count() * FRAME_LEN < LEAST_SPEECH {
            return Ok(None);
        }
        let kept = near_speech(&spoken, MARGIN);
        Ok(Some(frames.iter().zip(kept).filter(|(_, kept)| *kept).flat_map(|(f, _)| *f).collect()))
    }

    fn print(&self, samples: &[f32]) -> AppResult<Vec<f32>> {
        let stream = self.extractor.create_stream().ok_or_else(|| failed("no stream"))?;
        stream.accept_waveform(SPEECH_RATE as i32, samples);
        stream.input_finished();
        self.extractor.compute(&stream).ok_or_else(|| failed("no result"))
    }
}

/// Marks every frame that is at most `margin` frames away from speech.
fn near_speech(spoken: &[bool], margin: usize) -> Vec<bool> {
    (0..spoken.len())
        .map(|i| spoken[i.saturating_sub(margin)..(i + margin + 1).min(spoken.len())].contains(&true))
        .collect()
}

fn not_loaded() -> AppError {
    AppError::new(ErrorCode::ModelLoadFailed, "The model that recognises speakers could not be loaded.")
        .with_hint("Delete the model in Settings, under Advanced, and download it again.")
}

fn failed(reason: impl std::fmt::Display) -> AppError {
    AppError::internal(format!("The voice could not be analysed: {reason}."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vad::tests::spoken_sample;

    #[test]
    fn only_long_pauses_are_left_out() {
        let spoken = [false, false, false, true, false, false, true, false, false];
        assert_eq!(near_speech(&spoken, 1), [false, false, true, true, true, true, true, true, false]);
        assert!(near_speech(&[], 1).is_empty());
    }

    #[tokio::test]
    async fn a_missing_model_is_an_error_and_not_a_crash() {
        let prints = VoicePrints::new("missing.onnx", 1);
        assert_eq!(prints.prepare().await.unwrap_err().code, ErrorCode::ModelLoadFailed);
    }

    #[tokio::test]
    async fn voices_can_be_told_apart() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let folder = Path::new(&models).join("campplus");
        let file = std::fs::read_dir(folder).unwrap().flatten().map(|f| f.path()).find(|f| f.extension().is_some());
        let prints = VoicePrints::new(file.unwrap(), 2);
        prints.prepare().await.unwrap();
        let voice = spoken_sample();
        let print = |s: Vec<f32>| {
            let prints = &prints;
            async move { prints.voice_print(s.into()).await.unwrap() }
        };
        let whole = print(voice.clone()).await.unwrap();
        assert_eq!(whole.len(), 192);
        let similarity = |a: &[f32], b: &[f32]| {
            let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(p, q)| p * q).sum::<f32>();
            dot(a, b) / (dot(a, a) * dot(b, b)).sqrt()
        };
        // Silence around the line must not change who speaks.
        let padded = [vec![0.0; 24_000], voice.clone(), vec![0.0; 24_000]].concat();
        assert!(similarity(&whole, &print(padded).await.unwrap()) > 0.8);
        // Played faster and higher, it sounds like someone else.
        let other = lingua_audio::dsp::resample::resample(&voice, 16_000, 10_500);
        assert!(similarity(&whole, &print(other).await.unwrap()) < 0.6);

        assert_eq!(print(vec![0.0; 32_000]).await, None, "silence has no voice");
        assert_eq!(print(voice[8_000..13_000].to_vec()).await, None, "too short");
        prints.release().await;
        assert!(print(voice).await.is_some(), "loads again after a release");
    }
}
