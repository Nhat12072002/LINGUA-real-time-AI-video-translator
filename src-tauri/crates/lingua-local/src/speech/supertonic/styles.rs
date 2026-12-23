//! The voices of the model. Two tables of numbers make a voice.

use super::super::voices::Speaker;
use crate::onnx::{Result, failed};
use std::path::Path;

const VOICES: usize = 10;
/// Shapes of the tables: how the voice sounds, and how fast it speaks.
pub const SOUND: [usize; 3] = [1, 50, 256];
pub const TEMPO: [usize; 3] = [1, 8, 16];
const SOUND_LENGTH: usize = 50 * 256;
const TEMPO_LENGTH: usize = 8 * 16;
/// The file begins with six numbers of 8 bytes, the shapes of what follows.
const HEAD: usize = 48;

pub struct Styles {
    /// All voices one after the other.
    sounds: Vec<f32>,
    tempos: Vec<f32>,
}

impl Styles {
    pub fn read(file: &Path) -> Result<Self> {
        let bytes = std::fs::read(file).map_err(failed)?;
        let numbers = bytes.get(HEAD..).unwrap_or_default().as_chunks().0;
        let mut sounds: Vec<_> = numbers.iter().map(|n| f32::from_le_bytes(*n)).collect();
        if sounds.len() != VOICES * (SOUND_LENGTH + TEMPO_LENGTH) {
            return Err(failed("the list of the voices is damaged"));
        }
        let tempos = sounds.split_off(VOICES * SOUND_LENGTH);
        Ok(Self { sounds, tempos })
    }

    pub fn sound(&self, speaker: Speaker) -> Vec<f32> {
        table(&self.sounds, SOUND_LENGTH, speaker)
    }

    pub fn tempo(&self, speaker: Speaker) -> Vec<f32> {
        table(&self.tempos, TEMPO_LENGTH, speaker)
    }
}

fn table(all: &[f32], length: usize, speaker: Speaker) -> Vec<f32> {
    let from = speaker.number() as usize % VOICES * length;
    all[from..from + length].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_file_is_an_error() {
        assert!(Styles::read(Path::new("no such file")).is_err());
        assert!(Styles::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
    }
}
