//! Voices that sherpa-onnx runs.

use super::models::Engine;
use super::voices::Speaker;
use super::{cannot_speak, not_loaded};
use lingua_types::AppResult;
use sherpa_onnx::{GenerationConfig, OfflineTts, OfflineTtsConfig};
use std::path::Path;

/// Steps of the Supertonic model. More take longer and sound the same.
const STEPS: i32 = 5;

struct Supertonic(OfflineTts);

pub fn open_supertonic(folder: &Path, threads: usize) -> AppResult<Box<dyn Engine>> {
    let file = |name: &str| Some(folder.join(name).to_string_lossy().into_owned());
    let mut config = OfflineTtsConfig::default();
    let supertonic = &mut config.model.supertonic;
    supertonic.duration_predictor = file("duration_predictor.int8.onnx");
    supertonic.text_encoder = file("text_encoder.int8.onnx");
    supertonic.vector_estimator = file("vector_estimator.int8.onnx");
    supertonic.vocoder = file("vocoder.int8.onnx");
    supertonic.tts_json = file("tts.json");
    supertonic.unicode_indexer = file("unicode_indexer.bin");
    supertonic.voice_style = file("voice.bin");
    Ok(Box::new(Supertonic(create(config, threads)?)))
}

impl Engine for Supertonic {
    fn say(&mut self, text: &str, speaker: Speaker, language: &str, speed: f32) -> AppResult<Vec<f32>> {
        let extra = Some([("lang".to_owned(), language.into())].into());
        generate(
            &self.0,
            text,
            GenerationConfig { sid: speaker.number(), speed, num_steps: STEPS, extra, ..Default::default() },
        )
    }
}

fn create(mut config: OfflineTtsConfig, threads: usize) -> AppResult<OfflineTts> {
    config.model.num_threads = threads as i32;
    OfflineTts::create(&config).ok_or_else(not_loaded)
}

fn generate(tts: &OfflineTts, text: &str, config: GenerationConfig) -> AppResult<Vec<f32>> {
    let audio = tts.generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>).ok_or_else(cannot_speak)?;
    Ok(audio.samples().to_vec())
}
