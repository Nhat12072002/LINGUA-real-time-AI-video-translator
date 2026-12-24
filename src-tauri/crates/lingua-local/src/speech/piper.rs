//! The voices of the Piper project: one graph that turns sounds into audio.

use super::models::Engine;
use super::sounds::Sounds;
use super::voices::Speaker;
use super::{icu, load_failed, speech_failed};
use crate::onnx::{self, Graph, failed};
use lingua_types::AppResult;
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

/// The value inside of the graph that holds the length of every sound, in frames.
const LENGTHS: &str = "/Ceil_output_0";
/// Samples of a frame.
const FRAME: usize = 256;
/// A line with fewer letters of sound is said after a lead-in.
const SHORT: usize = 20;

struct Piper {
    graph: Session,
    settings: Settings,
    sounds: Box<dyn Sounds>,
    /// The voices learned from whole sentences and mumble when they get a single word. So they say
    /// these sounds before it, and LINGUA cuts them off again.
    lead_in: String,
}

/// The part of the `.onnx.json` file that is needed to speak.
#[derive(Deserialize)]
struct Settings {
    num_speakers: usize,
    inference: Inference,
    /// The number of every sound. Some have two letters.
    phoneme_id_map: HashMap<String, Vec<i64>>,
}

#[derive(Deserialize)]
struct Inference {
    noise_scale: f32,
    length_scale: f32,
    noise_w: f32,
}

/// Opens the voice `name` in `folder`. `sounds` reads the pronunciation of its language from there.
/// `lead_in` is the beginning of a sentence, with a comma at its end.
pub fn open(
    folder: &Path,
    name: &str,
    sounds: fn(&Path) -> onnx::Result<Box<dyn Sounds>>,
    lead_in: &str,
    threads: usize,
) -> AppResult<Box<dyn Engine>> {
    let load = || {
        let settings = std::fs::read(folder.join(format!("{name}.onnx.json"))).map_err(failed)?;
        let settings = serde_json::from_slice(&settings).map_err(failed)?;
        let graph = Graph::new(threads).eager().quick_to_open();
        let graph = graph.open_with_output(&folder.join(format!("{name}.onnx")), LENGTHS)?;
        let sounds = sounds(folder)?;
        let lead_in = sounds.of(lead_in) + " ";
        Ok(Piper { graph, settings, sounds, lead_in })
    };
    Ok(Box::new(load().map_err(load_failed)?))
}

impl Engine for Piper {
    fn say(&mut self, text: &str, speaker: Speaker, _: &str, speed: f32) -> AppResult<Vec<f32>> {
        let sounds = self.sounds.of(text);
        if sounds.is_empty() {
            return Ok(vec![]);
        }
        let mut ids = self.settings.ids("^");
        if sounds.chars().count() < SHORT {
            ids.extend(self.settings.ids(&self.lead_in));
        }
        let before = ids.len();
        ids.extend(self.settings.ids(&sounds));
        ids.extend(self.settings.id("$"));
        self.run(ids, before, speaker, speed).map_err(speech_failed)
    }
}

impl Piper {
    /// The audio without the first `before` sounds.
    fn run(&mut self, ids: Vec<i64>, before: usize, speaker: Speaker, speed: f32) -> onnx::Result<Vec<f32>> {
        let Inference { noise_scale, length_scale, noise_w } = self.settings.inference;
        let mut inputs = ort::inputs![
            "input_lengths" => Tensor::from_array(([1], vec![ids.len() as i64]))?,
            "input" => Tensor::from_array(([1, ids.len()], ids))?,
            "scales" => Tensor::from_array(([3], vec![noise_scale, length_scale * length(speed), noise_w]))?,
        ];
        if self.settings.num_speakers > 1 {
            inputs.push(("sid".into(), Tensor::from_array(([1], vec![i64::from(speaker.number())]))?.into()));
        }
        let out = self.graph.run(inputs)?;
        let samples = out["output"].try_extract_tensor::<f32>()?.1;
        let lengths = out[LENGTHS].try_extract_tensor::<f32>()?.1;
        let start = FRAME * lengths.iter().take(before).sum::<f32>() as usize;
        Ok(samples.get(start..).unwrap_or_default().to_vec())
    }
}

/// The factor for the length of every sound that makes the voice speak at `speed`. The graph rounds
/// every sound up to whole frames, so the factor changes only about half of the length. Measured
/// from 0.6 to 1.75: length = 0.43 + 0.57 * factor.
fn length(speed: f32) -> f32 {
    ((1.0 / speed - 0.43) / 0.57).clamp(0.4, 3.0)
}

impl Settings {
    fn id(&self, sound: &str) -> impl Iterator<Item = i64> {
        self.phoneme_id_map.get(sound).into_iter().flatten().copied()
    }

    /// The numbers of the sounds, with an empty one behind each of them.
    fn ids(&self, sounds: &str) -> Vec<i64> {
        let sounds = icu::decompose(sounds);
        let mut ids = vec![];
        let mut rest = &sounds[..];
        while let Some(c) = rest.chars().next() {
            // "aɪ" is one sound for the newer voices.
            let two = rest.char_indices().nth(2).map_or(rest.len(), |(end, _)| end);
            let length = if self.phoneme_id_map.contains_key(&rest[..two]) { two } else { c.len_utf8() };
            let sound = match &rest[..length] {
                "…" | "—" => ",",
                sound => sound,
            };
            if self.phoneme_id_map.contains_key(sound) {
                ids.extend(self.id(sound).chain(self.id("_")));
            }
            rest = &rest[length..];
        }
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_speed_has_a_length() {
        assert!((length(1.0) - 1.0).abs() < 1e-3);
        assert!(length(1.3) < 0.7 && length(0.7) > 1.5);
        assert!([0.1, 5.0].iter().all(|speed| (0.4..=3.0).contains(&length(*speed))));
    }

    #[test]
    fn every_sound_gets_its_number() {
        let settings: Settings = serde_json::from_str(
            r#"{"num_speakers": 1, "inference": {"noise_scale": 0.5, "length_scale": 1, "noise_w": 0.3}, "audio": {},
                "phoneme_id_map": {"_": [0], "^": [1], "$": [2], " ": [3], ",": [4], "a": [5], "ɪ": [6], "aɪ": [7],
                "̃": [8]}}"#,
        )
        .unwrap();
        assert_eq!(settings.ids("a ɪ"), [5, 0, 3, 0, 6, 0]);
        assert_eq!(settings.ids("aɪa"), [7, 0, 5, 0]);
        assert_eq!(settings.ids("ã…x"), [5, 0, 8, 0, 4, 0]);
        assert_eq!(settings.ids(""), [] as [i64; 0]);
    }
}
