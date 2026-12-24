//! The families of voices: how fast each one speaks clearly, and what runs it.

use super::sentences::{self, Piece};
use super::sounds::{Chinese, French, German, Spanish, Vietnamese, english_accents};
use super::voices::{Preset, Speaker};
use super::{paradee, piper, sherpa};
use crate::catalog::{self, CatalogEntry};
use lingua_types::AppResult;
use std::path::Path;

/// Effort of sentences that Supertonic cannot say as fast as others.
const SHORT: usize = 30;
const VERY_SHORT: usize = 15;

pub struct Model {
    /// Entry of the catalogue, and the first part of the voice ids.
    pub id: &'static str,
    pub name: &'static str,
    /// Samples for each second.
    pub rate: u32,
    /// For a piece of this effort in a language.
    pace: fn(language: &str, effort: usize) -> Pace,
    open: fn(folder: &Path, threads: usize) -> AppResult<Box<dyn Engine>>,
}

/// A model in memory.
pub trait Engine: Send {
    /// Speaks a piece of a line. `speed` stays inside the limits of [`Pace`].
    fn say(&mut self, text: &str, speaker: Speaker, language: &str, speed: f32) -> AppResult<Vec<f32>>;
}

/// Native speeds of a voice in one language.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    /// Sounds natural and is understood best.
    pub normal: f32,
    /// Outside of these limits words get lost, so LINGUA changes the tempo of the audio instead.
    pub slowest: f32,
    pub fastest: f32,
}

/// Measured with a recogniser on 11 lines for every voice, 20 in Vietnamese. At 0.7 at most 1.3 % of the
/// characters were wrong and at 1.3 at most 2.6 %. At 1.5 it was up to 4.6 %.
const PIPER_PACE: Pace = Pace { normal: 1.0, slowest: 0.7, fastest: 1.3 };

/// Best first.
pub static MODELS: &[Model] = &[
    Model {
        id: "supertonic-3",
        name: "Supertonic 3",
        rate: 44_100,
        pace: supertonic_pace,
        open: sherpa::open_supertonic,
    },
    Model {
        id: "piper-vi-vais1000",
        name: "Piper",
        rate: 22_050,
        pace: |_, _| PIPER_PACE,
        open: |folder, threads| piper::open(folder, "vi_VN-vais1000-medium", Vietnamese::read, "Tôi nói rồi,", threads),
    },
    Model {
        id: "paradee-en",
        name: "Paradee",
        rate: 24_000,
        // At 1.4 the recogniser missed the first small word of some lines.
        pace: |_, _| Pace { normal: 1.0, slowest: 0.7, fastest: 1.3 },
        open: |folder, threads| {
            // Heart, Isabella, Puck and Fable.
            let accents = |folder: &Path| english_accents(folder).map(|[us, gb]| vec![us.clone(), gb.clone(), us, gb]);
            paradee::open(folder, accents, threads)
        },
    },
    Model {
        id: "paradee-zh",
        name: "Paradee",
        rate: 24_000,
        // The recogniser understood everything from 0.6 to 1.2. At 1.3 short sounds lose a frame, and the
        // voice is as fast as it should be at 1.5.
        pace: |_, _| Pace { normal: 1.0, slowest: 0.7, fastest: 1.2 },
        open: |folder, threads| {
            // The graph has an English voice, too. LINGUA uses only the second speaker.
            let accents = |folder: &Path| Chinese::read(folder).map(|chinese| vec![chinese.clone(), chinese]);
            paradee::open(folder, accents, threads)
        },
    },
    Model {
        id: "piper-de-thorsten",
        name: "Piper",
        rate: 22_050,
        pace: |_, _| PIPER_PACE,
        open: |folder, threads| {
            piper::open(folder, "de_DE-thorsten-medium", |_| Ok(Box::new(German::new()?)), "Ich sage dir,", threads)
        },
    },
    Model {
        id: "piper-de-kerstin",
        name: "Piper",
        rate: 22_050,
        pace: |_, _| PIPER_PACE,
        open: |folder, threads| {
            piper::open(folder, "de_DE-kerstin-medium", |_| Ok(Box::new(German::new()?)), "Ich sage dir,", threads)
        },
    },
    Model {
        id: "piper-fr-siwis",
        name: "Piper",
        rate: 22_050,
        pace: |_, _| PIPER_PACE,
        open: |folder, threads| {
            piper::open(folder, "fr_FR-siwis-medium", |_| Ok(Box::new(French::new()?)), "Je te dis,", threads)
        },
    },
    Model {
        id: "piper-fr-upmc",
        name: "Piper",
        rate: 22_050,
        pace: |_, _| PIPER_PACE,
        open: |folder, threads| {
            piper::open(folder, "fr_FR-upmc-medium", |_| Ok(Box::new(French::new()?)), "Je te dis,", threads)
        },
    },
    Model {
        id: "piper-es-davefx",
        name: "Piper",
        rate: 22_050,
        pace: |_, _| PIPER_PACE,
        open: |folder, threads| {
            piper::open(folder, "es_ES-davefx-medium", |_| Ok(Box::new(Spanish)), "Yo te digo,", threads)
        },
    },
    Model {
        id: "piper-es-sharvard",
        name: "Piper",
        rate: 22_050,
        pace: |_, _| PIPER_PACE,
        open: |folder, threads| {
            piper::open(folder, "es_ES-sharvard-medium", |_| Ok(Box::new(Spanish)), "Yo te digo,", threads)
        },
    },
];

impl Model {
    pub fn find(id: &str) -> Option<&'static Self> {
        MODELS.iter().find(|m| m.id == id)
    }

    /// The model behind the id of a voice.
    pub fn of_voice(voice_id: &str) -> Option<&'static Self> {
        Preset::find(voice_id).map(|p| p.model())
    }

    pub fn entry(&self) -> &'static CatalogEntry {
        catalog::find(self.id).expect("every voice model is in the catalogue")
    }

    pub fn speaks(&self, language: &str) -> bool {
        self.entry().languages.iter().any(|l| l.eq_ignore_ascii_case(language))
    }

    pub fn is_installed(&self, root: &Path) -> bool {
        self.is_complete(&root.join(self.id))
    }

    /// Whether all files are there. Some libraries end the whole program when one is missing.
    pub fn is_complete(&self, folder: &Path) -> bool {
        self.entry().files.iter().all(|f| folder.join(f.path).is_file())
    }

    pub fn open(&self, folder: &Path, threads: usize) -> AppResult<Box<dyn Engine>> {
        (self.open)(folder, threads)
    }

    pub fn pace(&self, language: &str, piece: &Piece) -> Pace {
        (self.pace)(language, sentences::effort(&piece.text))
    }
}

/// Measured with a recogniser on eight sentences in each language, spoken by F1 and M2.
/// Inside of these limits about 3 % of the characters are wrong at most. Not far above
/// `fastest` it is 10 to 50 % in most languages. Slow Vietnamese loses words and gets
/// pauses of several seconds.
///
/// Supertonic cannot hurry through a short sentence: it says only a part of it, or nothing.
/// Measured with the same recogniser on one to eight words, spoken by two to ten voices.
fn supertonic_pace(language: &str, effort: usize) -> Pace {
    let (normal, slowest, fastest) = match language {
        // At 1.4 only 23 of 52 very short sentences were understood, at 1.2 102 of 116, at 1.0 111 of 118.
        "vi" if effort <= VERY_SHORT => (1.0, 0.8, 1.0),
        "vi" => (1.4, 1.25, 1.65),
        "fr" => (1.15, 0.9, 1.45),
        "de" | "es" => (1.1, 0.9, 1.3),
        "en" | "pt" => (1.05, 0.8, 1.25),
        "it" => (1.0, 0.8, 1.25),
        "id" | "ru" => (1.05, 0.9, 1.2),
        "ko" => (1.0, 0.8, 1.2),
        "hi" => (1.0, 0.8, 1.15),
        "ja" => (0.95, 0.8, 1.1),
        // Not measured.
        _ => (1.05, 0.9, 1.2),
    };
    // For example Vietnamese: 27 of 28 at 1.4, 19 of 28 at 1.65.
    Pace { normal, slowest, fastest: if effort <= SHORT { normal } else { fastest } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_has_voices_and_files_to_download() {
        for model in MODELS {
            assert!(!model.entry().languages.is_empty() && !model.entry().files.is_empty(), "{}", model.id);
            assert!(super::super::voices::PRESETS.iter().any(|p| p.model().id == model.id), "{}", model.id);
        }
    }

    #[test]
    fn damaged_files_are_an_error_and_not_a_crash() {
        for model in MODELS.iter().filter(|model| model.id != "supertonic-3") {
            let folder = std::env::temp_dir().join(format!("lingua-{}-{}", model.id, std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            for damage in [&b""[..], b"{}", b"\0\xff not a model \n"] {
                for file in model.entry().files {
                    std::fs::write(folder.join(file.path), damage).unwrap();
                }
                assert!(model.open(&folder, 1).is_err(), "{}", model.id);
            }
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }

    #[test]
    fn the_normal_pace_is_inside_of_the_limits() {
        for model in MODELS {
            for language in model.entry().languages {
                for effort in [1, VERY_SHORT, SHORT, 100] {
                    let Pace { normal, slowest, fastest } = (model.pace)(language, effort);
                    assert!(slowest < normal && normal <= fastest, "{} {language}", model.id);
                }
            }
        }
    }
}
