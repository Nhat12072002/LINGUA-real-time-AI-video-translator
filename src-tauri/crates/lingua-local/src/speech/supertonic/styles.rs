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
    let of = |voice: usize| &all[voice * length..][..length];
    match speaker {
        Speaker::One(voice) => of(voice).to_vec(),
        Speaker::Between(one, other) => of(one).iter().zip(of(other)).map(|(a, b)| (a + b) / 2.0).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mixture_is_halfway_between_two_voices() {
        // Every number of a voice is the number of the voice.
        let voices = |length| (0..VOICES * length).map(|i| (i / length) as f32).collect();
        let styles = Styles { sounds: voices(SOUND_LENGTH), tempos: voices(TEMPO_LENGTH) };
        assert_eq!(styles.sound(Speaker::One(9)), vec![9.0; SOUND_LENGTH]);
        assert_eq!(styles.sound(Speaker::Between(1, 6)), vec![3.5; SOUND_LENGTH]);
        assert_eq!(styles.tempo(Speaker::Between(1, 6)), vec![3.5; TEMPO_LENGTH]);
    }

    #[test]
    fn a_damaged_file_is_an_error() {
        assert!(Styles::read(Path::new("no such file")).is_err());
        assert!(Styles::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
    }
}
