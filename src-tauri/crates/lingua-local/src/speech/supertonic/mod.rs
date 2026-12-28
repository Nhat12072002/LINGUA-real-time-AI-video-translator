//! Supertonic 3. Four graphs work one after the other: they decide how long the text takes, read the
//! letters, turn noise into a short form of the sound, and that into samples.
//!
//! The third graph needs nine tenths of the time. LINGUA brings its own one, which computes the same
//! with the weights of the installed file in half the time. See `scripts/models/README.md`.

mod noise;
mod styles;
mod text;

use super::models::Engine;
use super::voices::Speaker;
use super::{cannot_speak, not_loaded};
use crate::onnx::{Failure, Graph, Result, failed};
use lingua_types::{AppError, AppResult, ErrorCode};
use noise::noise;
use ort::session::Session;
use ort::value::Tensor;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use styles::Styles;
use text::Letters;

/// The estimator without its weights. See `assets/README.md`.
static ESTIMATOR: &[u8] = include_bytes!("../../../assets/supertonic_estimator.onnx");
/// It names places in this file, so it fits no other one.
const WEIGHTS: &str = "vector_estimator.int8.onnx";
const WEIGHTS_SIZE: u64 = 78_400_833;

/// Steps from noise to speech. With four of them, short Vietnamese lines lose words.
const STEPS: usize = 5;
const RATE: f32 = 44_100.0;
/// Numbers in each frame of the short form, and the samples that come out of a frame.
const CHANNELS: usize = 144;
const FRAME: usize = 3_072;
/// Seconds. Outside of these limits something is broken.
const SHORTEST: f32 = 0.1;
const LONGEST: f32 = 60.0;

struct Supertonic {
    letters: Letters,
    styles: Styles,
    duration: Session,
    encoder: Session,
    estimator: Session,
    vocoder: Session,
}

pub fn open(folder: &Path, threads: usize) -> AppResult<Box<dyn Engine>> {
    if folder.join(WEIGHTS).metadata().map_or(0, |f| f.len()) != WEIGHTS_SIZE {
        let message = "The installed files of Supertonic 3 do not fit this version of LINGUA.";
        return Err(AppError::new(ErrorCode::ModelLoadFailed, message)
            .with_hint("Delete the model in Settings, under Advanced, and download it again."));
    }
    let engine = Supertonic::load(folder, &Graph::new(threads)).map_err(|Failure(reason)| {
        tracing::error!(reason, "Supertonic could not be loaded");
        not_loaded()
    })?;
    Ok(Box::new(engine))
}

impl Supertonic {
    fn load(folder: &Path, graph: &Graph) -> Result<Self> {
        let estimator = graph
            .clone()
            // Otherwise the weights are unpacked again in every step, which takes a third longer.
            .with("session.disable_quant_qdq", "1")
            .with("session.model_external_initializers_file_folder_path", folder.to_string_lossy());
        Ok(Self {
            letters: Letters::read(&folder.join("unicode_indexer.bin"))?,
            styles: Styles::read(&folder.join("voice.bin"))?,
            duration: graph.open(&folder.join("duration_predictor.int8.onnx"))?,
            encoder: graph.open(&folder.join("text_encoder.int8.onnx"))?,
            estimator: estimator.open_bytes(ESTIMATOR)?,
            vocoder: graph.open(&folder.join("vocoder.int8.onnx"))?,
        })
    }

    fn speak(&mut self, text: &str, speaker: Speaker, language: &str, speed: f32) -> Result<Vec<f32>> {
        let letters = self.letters.numbers(text, language);
        // The graphs could also work on several lines of different lengths. A mask of ones says
        // that nothing in this line is filling.
        let mask = |length: usize| Tensor::from_array(([1, 1, length], vec![1f32; length]));
        let text_mask = mask(letters.len())?;
        let text_ids = Tensor::from_array(([1, letters.len()], letters))?;
        let sound = Tensor::from_array((styles::SOUND, self.styles.sound(speaker)))?;
        let tempo = Tensor::from_array((styles::TEMPO, self.styles.tempo(speaker)))?;

        let duration = self.duration.run(ort::inputs![
            "text_ids" => text_ids.view(),
            "style_dp" => tempo,
            "text_mask" => text_mask.view(),
        ])?;
        let seconds = duration["duration"].try_extract_tensor::<f32>()?.1.first().copied();
        let seconds = (seconds.ok_or_else(missing)? / speed).clamp(SHORTEST, LONGEST);
        let samples = (seconds * RATE) as usize;
        let frames = samples.div_ceil(FRAME);

        let mut read = self.encoder.run(ort::inputs![
            "text_ids" => text_ids,
            "style_ttl" => sound.view(),
            "text_mask" => text_mask.view(),
        ])?;
        let read = read.remove("text_emb").ok_or_else(missing)?;

        let frame_mask = mask(frames)?;
        // The noise decides about small details. A line sounds the same when it is heard again.
        let mut seed = DefaultHasher::new();
        (text, speaker).hash(&mut seed);
        let mut latent =
            Tensor::from_array(([1, CHANNELS, frames], noise(seed.finish(), CHANNELS * frames)))?.into_dyn();
        for step in 0..STEPS {
            let mut out = self.estimator.run(ort::inputs![
                "noisy_latent" => latent,
                "text_emb" => read.view(),
                "style_ttl" => sound.view(),
                "latent_mask" => frame_mask.view(),
                "text_mask" => text_mask.view(),
                "current_step" => Tensor::from_array(([1], vec![step as f32]))?,
                "total_step" => Tensor::from_array(([1], vec![STEPS as f32]))?,
            ])?;
            latent = out.remove("denoised_latent").ok_or_else(missing)?;
        }

        let out = self.vocoder.run(ort::inputs!["latent" => latent])?;
        let (_, wave) = out["wav_tts"].try_extract_tensor::<f32>()?;
        Ok(wave[..samples.min(wave.len())].to_vec())
    }
}

impl Engine for Supertonic {
    fn say(&mut self, text: &str, speaker: Speaker, language: &str, speed: f32) -> AppResult<Vec<f32>> {
        self.speak(text, speaker, language, speed).map_err(|Failure(reason)| {
            tracing::error!(reason, "Supertonic failed");
            cannot_speak()
        })
    }
}

fn missing() -> Failure {
    failed("a graph of the voice returned nothing")
}

#[cfg(test)]
mod tests {
    use super::super::voices::Preset;
    use super::*;
    use crate::catalog;

    /// Opens the real model when `LINGUA_TEST_MODELS` names a folder with it.
    fn installed() -> Option<Box<dyn Engine>> {
        let models = std::env::var_os("LINGUA_TEST_MODELS")?;
        Some(open(&Path::new(&models).join("supertonic-3"), 4).unwrap())
    }

    fn speaker(id: &str) -> Speaker {
        Preset::find(&format!("supertonic-3/{id}")).unwrap().speaker
    }

    #[test]
    fn the_estimator_fits_the_file_of_the_catalogue() {
        let model = catalog::find("supertonic-3").unwrap();
        let weights = model.files.iter().find(|f| f.path == WEIGHTS).unwrap();
        // For other weights the estimator has to be made again, see `scripts/models/README.md`.
        assert_eq!(weights.sha256, "20cd86fa5c6effedfda0e7cffe5b0569ca401c440a0c3a1d72bf39286c0db3fd");
        assert_eq!(weights.size, WEIGHTS_SIZE);
    }

    #[test]
    fn other_weights_have_to_be_downloaded_again() {
        let folder = std::env::temp_dir().join(format!("lingua-weights-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(WEIGHTS), "another file").unwrap();
        let error = open(&folder, 1).err().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(error.code, ErrorCode::ModelLoadFailed);
        assert!(error.message.contains("do not fit") && error.hint.unwrap().contains("download it again"));
    }

    #[test]
    fn a_line_sounds_the_same_when_it_is_heard_again() {
        let Some(mut voice) = installed() else { return };
        let mut say = |id| voice.say("Anh nói gì?", speaker(id), "vi", 1.0).unwrap();
        let line = say("F1");
        assert!(line == say("F1") && line != say("M1"));
    }

    #[test]
    fn lines_are_as_long_as_with_sherpa_onnx() {
        let Some(mut voice) = installed() else { return };
        // The samples that version 2.0.4 makes. The length depends on every letter and sign.
        for (id, language, speed, text, samples) in [
            ("F1", "vi", 1.4, "Tôi đã bảo anh là chúng ta nên đi trước khi trời mưa mà.", 212_238),
            ("F1", "vi", 1.0, "Có.", 59_546),
            ("M2", "en", 1.05, "He said: “Wait – I’m coming…”", 118_186),
            ("M4", "ja", 0.95, "料理を覚えたいなら、簡単なものから始めないといけません。", 226_526),
            ("F5", "ko", 1.0, "공항에 도착했을 때 왜 나한테 전화하지 않았어?", 168_504),
            ("F3", "fr", 1.15, "Où est-elle ? À l’hôtel, j’espère.", 106_981),
        ] {
            let ours = voice.say(text, speaker(id), language, speed).unwrap().len();
            // Other processors may round a little differently.
            assert!(ours.abs_diff(samples) <= samples / 100, "{text}: {ours} instead of {samples}");
        }
    }
}
