//! The voices of the Paradee family: copies of the Kokoro voices that are ten times smaller.

use super::models::Engine;
use super::sounds::Sounds;
use super::voices::Speaker;
use super::{load_failed, speech_failed};
use crate::onnx::{self, Failure, Graph, failed};
use lingua_types::AppResult;
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The network was made for 512 sounds, with a silent one at both ends.
const MOST_SOUNDS: usize = 500;

/// How each speaker of a graph pronounces the words.
pub type Accents = Vec<Arc<dyn Sounds>>;

struct Paradee {
    graph: Session,
    /// The number of every sound.
    vocabulary: HashMap<char, i64>,
    accents: Accents,
}

#[derive(Deserialize)]
struct Settings {
    vocab: HashMap<char, i64>,
}

/// Opens the graph in `folder`.
pub fn open(folder: &Path, accents: fn(&Path) -> onnx::Result<Accents>, threads: usize) -> AppResult<Box<dyn Engine>> {
    let load = || {
        let settings = std::fs::read(folder.join("config.json")).map_err(failed)?;
        let Settings { vocab } = serde_json::from_slice(&settings).map_err(failed)?;
        let graph = Graph::new(threads).eager().open(&folder.join("paradee_int8.onnx"))?;
        Ok(Paradee { graph, vocabulary: vocab, accents: accents(folder)? })
    };
    Ok(Box::new(load().map_err(load_failed)?))
}

impl Engine for Paradee {
    fn say(&mut self, text: &str, speaker: Speaker, _: &str, speed: f32) -> AppResult<Vec<f32>> {
        let mut samples = vec![];
        let number = speaker.number();
        let accent = usize::try_from(number).ok().and_then(|number| self.accents.get(number));
        let accent = accent.ok_or_else(|| speech_failed(Failure(format!("there is no speaker {number}"))))?;
        for part in parts(&accent.of(text)) {
            samples.extend(self.run(&part, number, speed).map_err(speech_failed)?);
        }
        Ok(samples)
    }
}

impl Paradee {
    fn run(&mut self, sounds: &str, speaker: i32, speed: f32) -> onnx::Result<Vec<f32>> {
        let mut ids = vec![0];
        ids.extend(sounds.chars().filter_map(|c| self.vocabulary.get(&c)));
        ids.push(0);
        let out = self.graph.run(ort::inputs![
            "input_ids" => Tensor::from_array(([1, ids.len()], ids))?,
            "speed" => Tensor::from_array(([1], vec![speed]))?,
            "voice" => Tensor::from_array(([1], vec![i64::from(speaker)]))?,
        ])?;
        Ok(out["waveform"].try_extract_tensor::<f32>()?.1.to_vec())
    }
}

/// Cuts the sounds between two words where they are too many for the network.
fn parts(sounds: &str) -> Vec<String> {
    let mut parts: Vec<String> = vec![];
    let mut length = 0;
    for word in sounds.split_inclusive(' ') {
        // Only something like a web address is a word of this length.
        let letters: Vec<char> = word.chars().collect();
        for piece in letters.chunks(MOST_SOUNDS) {
            if parts.is_empty() || length + piece.len() > MOST_SOUNDS {
                parts.push(String::new());
                length = 0;
            }
            length += piece.len();
            if let Some(part) = parts.last_mut() {
                part.extend(piece);
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_cut_between_words() {
        assert!(parts("").is_empty());
        assert_eq!(parts("wˈʌn tˈu"), ["wˈʌn tˈu"]);
        let long = "wˈʌn ".repeat(300) + &"a".repeat(1200);
        let cut = parts(&long);
        assert_eq!(cut.concat(), long);
        assert!(cut.iter().all(|part| part.chars().count() <= MOST_SOUNDS));
        assert!(cut[0].ends_with("wˈʌn "));
    }
}
