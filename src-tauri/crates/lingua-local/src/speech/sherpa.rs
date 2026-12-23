//! Voices that sherpa-onnx runs.

use super::models::Engine;
use super::vietnamese::Syllables;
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

/// The Vietnamese voice. It needs help with foreign words.
struct Piper {
    tts: OfflineTts,
    syllables: Syllables,
}

pub fn open_piper(folder: &Path, threads: usize) -> AppResult<Box<dyn Engine>> {
    let file = |name: &str| Some(folder.join(name).to_string_lossy().into_owned());
    let mut config = OfflineTtsConfig::default();
    config.model.vits.model = file("vi_VN-vais1000-medium.onnx");
    config.model.vits.tokens = file("tokens.txt");
    config.model.vits.lexicon = file("lexicon-vi.txt");
    let list = std::fs::read_to_string(folder.join("lexicon-vi.txt")).map_err(|_| not_loaded())?;
    Ok(Box::new(Piper { tts: create(config, threads)?, syllables: Syllables::parse(&list) }))
}

impl Engine for Piper {
    fn say(&mut self, text: &str, speaker: Speaker, _: &str, speed: f32) -> AppResult<Vec<f32>> {
        let config = GenerationConfig { sid: speaker.number(), speed: piper_setting(speed), ..Default::default() };
        generate(&self.tts, &self.syllables.respell(text), config)
    }
}

/// The number that makes Piper speak at `speed`. It rounds every sound up to whole frames, so its
/// setting changes only about half of the length. Measured from 0.5 to 1.8:
/// length = 0.47 + 0.53 / setting.
fn piper_setting(speed: f32) -> f32 {
    0.53 / (1.0 / speed - 0.47)
}

fn create(mut config: OfflineTtsConfig, threads: usize) -> AppResult<OfflineTts> {
    config.model.num_threads = threads as i32;
    OfflineTts::create(&config).ok_or_else(not_loaded)
}

fn generate(tts: &OfflineTts, text: &str, config: GenerationConfig) -> AppResult<Vec<f32>> {
    let audio = tts.generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>).ok_or_else(cannot_speak)?;
    Ok(audio.samples().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_speed_can_be_set() {
        assert!((piper_setting(1.0) - 1.0).abs() < 1e-3);
        assert!([0.7, 1.3].iter().all(|speed| (0.5..2.0).contains(&piper_setting(*speed))));
    }
}
