//! Knows what a line sounds like: whether somebody speaks at all, and whether that is a man or a woman.
//!
//! The voice detector looks at 32 milliseconds at a time, and there a violin can pass for a voice. This
//! model hears the whole line. It has learned from two million pieces of videos what they contain.

use crate::onnx::{Failure, Graph, Result, failed};
use async_trait::async_trait;
use lingua_audio::dsp::SPEECH_RATE;
use lingua_providers::{Impression, SoundJudge, log_odds};
use lingua_types::{AppError, AppResult, ErrorCode};
use ort::session::Session;
use ort::value::Tensor;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};

/// CED-Tiny, see `assets/README.md`. It says how likely each of the 527 classes of AudioSet is.
static MODEL: &[u8] = include_bytes!("../assets/ced_tiny.onnx");

// Numbers of the classes that count here.
const SPEECH: usize = 0;
const MAN: usize = 1;
const WOMAN: usize = 2;
const CHILD: usize = 3;

/// The model was trained with pieces of ten seconds.
const LONGEST: usize = 10 * SPEECH_RATE as usize;
/// A line that is shorter than this gets silence before and behind it. Without that the model heard no
/// speech in half of all the single words that it was tested with.
const SHORT: usize = 3 * SPEECH_RATE as usize;
const SILENCE_AROUND: usize = SPEECH_RATE as usize;
/// This silence makes a voice sound more like that of a man. In 2,900 short lines of women it was this much,
/// in log odds.
const SILENCE_SOUNDS_MALE: f32 = 1.0;

/// Judges lines with a model that is a part of the program. Loads on first use.
#[derive(Default)]
pub struct SoundModel {
    engine: Arc<Mutex<Option<Engine>>>,
}

struct Engine {
    session: Session,
    spectrum: Spectrum,
}

impl SoundModel {
    /// Runs `work` with the loaded engine, away from the async tasks.
    async fn with_engine<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Engine) -> Result<T> + Send + 'static,
    ) -> AppResult<T> {
        let engine = self.engine.clone();
        let done = tokio::task::spawn_blocking(move || {
            let mut engine = engine.lock().unwrap_or_else(|e| e.into_inner());
            if engine.is_none() {
                *engine = Some(Engine::load()?);
            }
            engine.as_mut().map_or_else(|| Err(failed("the model is not loaded")), work)
        });
        done.await.map_err(failed).and_then(|result| result).map_err(|Failure(reason)| {
            AppError::new(ErrorCode::ModelLoadFailed, format!("The sound of a line could not be judged: {reason}"))
        })
    }
}

#[async_trait]
impl SoundJudge for SoundModel {
    async fn prepare(&self) -> AppResult<()> {
        // The first run of a model is slower than the others.
        self.with_engine(|engine| engine.judge(&[0.0; SPEECH_RATE as usize]).map(drop)).await
    }

    async fn judge(&self, samples: Arc<[f32]>) -> AppResult<Impression> {
        self.with_engine(move |engine| engine.judge(&samples)).await
    }

    async fn release(&self) {
        let engine = self.engine.clone();
        // Waits for a running computation, so it must not block the async task.
        let _ = tokio::task::spawn_blocking(move || engine.lock().unwrap_or_else(|e| e.into_inner()).take()).await;
    }
}

impl Engine {
    fn load() -> Result<Self> {
        // It works beside the recogniser, which needs much longer for the same line.
        Ok(Self { session: Graph::new(1).open_bytes(MODEL)?, spectrum: Spectrum::new() })
    }

    fn judge(&mut self, samples: &[f32]) -> Result<Impression> {
        let samples = &samples[..samples.len().min(LONGEST)];
        let (around, correction) = if samples.len() < SHORT { (SILENCE_AROUND, SILENCE_SOUNDS_MALE) } else { (0, 0.0) };
        let silence = vec![0.0; around];
        let values = self.spectrum.decibels(&[&silence, samples, &silence].concat());
        let input = Tensor::from_array(([1, BANDS, values.len() / BANDS], values))?;
        let output = self.session.run(ort::inputs!["feats" => input])?;
        let (_, classes) = output["prob"].try_extract_tensor::<f32>()?;
        let odds = |class: usize| classes.get(class).copied().map(log_odds).ok_or_else(|| failed("a class is missing"));
        let higher = odds(WOMAN)?.max(odds(CHILD)?);
        Ok(Impression { speech: odds(SPEECH)?, man: odds(MAN)? - higher - correction })
    }
}

const BANDS: usize = 64;
const WINDOW: usize = 512; // 32 ms
const HOP: usize = 160; // 10 ms
/// Energy of silence, and the largest distance to the loudest value, both in decibels.
const SILENCE: f32 = 1e-10;
const RANGE_DB: f32 = 120.0;

/// The mel spectrum that the model was trained with. It is the one of Kaldi without pre-emphasis, and in
/// decibels.
struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// For each band the first frequency of the spectrum that belongs to it, and the weights from there.
    bands: Vec<(usize, Vec<f32>)>,
}

impl Spectrum {
    fn new() -> Self {
        let window = (0..WINDOW).map(|i| 0.5 - 0.5 * (TAU * i as f32 / WINDOW as f32).cos()).collect();
        let mel = |hz: f32| 1127.0 * (1.0 + hz / 700.0).ln();
        let step = mel(SPEECH_RATE as f32 / 2.0) / (BANDS + 1) as f32;
        let place = |bin: usize| mel(bin as f32 * SPEECH_RATE as f32 / WINDOW as f32) / step;
        let band = |b: usize| {
            // A triangle between the middles of the bands on both sides.
            let weight = |bin: usize| 1.0 - (place(bin) - (b + 1) as f32).abs();
            let first = (0..WINDOW / 2).find(|bin| weight(*bin) > 0.0).unwrap_or_default();
            (first, (first..WINDOW / 2).map(weight).take_while(|w| *w > 0.0).collect())
        };
        Self { fft: FftPlanner::new().plan_fft_forward(WINDOW), window, bands: (0..BANDS).map(band).collect() }
    }

    /// All moments of the first band, then all of the second one, and so on.
    fn decibels(&self, samples: &[f32]) -> Vec<f32> {
        let count = (samples.len() + HOP / 2) / HOP;
        let mut values = vec![0f32; BANDS * count];
        let mut spectrum = vec![Complex32::default(); WINDOW];
        let mut scratch = vec![Complex32::default(); self.fft.get_inplace_scratch_len()];
        for t in 0..count {
            let from = (t * HOP + HOP / 2) as isize - (WINDOW / 2) as isize;
            for (i, (bin, weight)) in spectrum.iter_mut().zip(&self.window).enumerate() {
                *bin = Complex32::new(samples[mirrored(from + i as isize, samples.len())] * weight, 0.0);
            }
            self.fft.process_with_scratch(&mut spectrum, &mut scratch);
            for (b, (first, weights)) in self.bands.iter().enumerate() {
                let energy: f32 = weights.iter().zip(&spectrum[*first..]).map(|(w, c)| w * c.norm_sqr()).sum();
                values[b * count + t] = 10.0 * energy.max(SILENCE).log10();
            }
        }
        let loudest = values.iter().copied().fold(0.0, f32::max);
        values.iter_mut().for_each(|v| *v = v.max(loudest - RANGE_DB));
        values
    }
}

/// Before its beginning and after its end, the sound is continued with its mirror image.
fn mirrored(at: isize, length: usize) -> usize {
    let length = length as isize;
    let at = at.rem_euclid(2 * length);
    (if at < length { at } else { 2 * length - 1 - at }) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vad::tests::spoken_sample;

    /// Steps of a melody with overtones.
    fn melody() -> Vec<f32> {
        let note = |i: usize| [262.0, 330.0, 392.0, 523.0][i / 4_000 % 4];
        let overtone = |i: usize, n: f32| (TAU * note(i) * n * i as f32 / 16_000.0).sin() / n;
        let wave = |i: usize| [1.0, 2.0, 3.0, 4.0].iter().map(|n| overtone(i, *n)).sum::<f32>();
        (0..32_000).map(|i| 0.1 * wave(i) * (1.0 - (i % 4_000) as f32 / 4_000.0)).collect()
    }

    #[test]
    fn the_sound_goes_on_like_in_a_mirror() {
        let places: Vec<usize> = (-4..7).map(|at| mirrored(at, 3)).collect();
        assert_eq!(places, [2, 2, 1, 0, 0, 1, 2, 2, 1, 0, 0]);
    }

    #[test]
    fn a_tone_is_in_its_band() {
        let tone: Vec<f32> = (0..16_000).map(|i| 0.5 * (TAU * 1_000.0 * i as f32 / 16_000.0).sin()).collect();
        let values = Spectrum::new().decibels(&tone);
        assert_eq!(values.len(), BANDS * 100);
        let at = |band: usize| values[band * 100 + 50];
        let loudest = (0..BANDS).max_by(|a, b| at(*a).total_cmp(&at(*b))).unwrap();
        // 1000 Hz are 1000 mel, and a band is 43.7 mel wide.
        assert_eq!(loudest, 22);
        assert!(at(loudest) - at(50) > 60.0, "{} and {}", at(loudest), at(50));
    }

    #[tokio::test]
    async fn speech_is_told_from_music_and_a_man_from_a_woman() {
        let model = SoundModel::default();
        model.prepare().await.unwrap();
        let man = spoken_sample();
        let judged = model.judge(man.clone().into()).await.unwrap();
        println!("a man: {judged:?}");
        assert!(judged.speech > 0.0 && judged.man > 2.0, "{judged:?}");
        // Played faster and higher, the voice becomes the one of a woman.
        let higher = lingua_audio::dsp::resample::resample(&man, 16_000, 11_000);
        let woman = model.judge(higher.into()).await.unwrap();
        println!("a higher voice: {woman:?}");
        assert!(woman.man < judged.man - 2.0, "{woman:?}");
        for other in [melody(), vec![0.0; 32_000], vec![], man[..160].to_vec()] {
            let judged = model.judge(other.into()).await.unwrap();
            assert!(judged.speech < -2.0, "{judged:?}");
        }
        model.release().await;
        assert!(model.judge(man.into()).await.unwrap().speech > 0.0, "loads again after a release");
    }
}
