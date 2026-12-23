//! Log-mel features in the form that NeMo-style recognisers were trained on:
//! pre-emphasis, centred STFT with a symmetric Hann window, Slaney mel filters and
//! natural logarithm. Models that hear a whole line want every mel band to have the
//! same mean and variance as well.

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::f32::consts::TAU;
use std::sync::Arc;

const RATE: f32 = 16_000.0;
const FFT: usize = 512;
pub const WINDOW: usize = 400; // 25 ms
pub const HOP: usize = 160; // 10 ms
const PRE_EMPHASIS: f32 = 0.97;
const LOG_GUARD: f32 = 1.0 / 16_777_216.0; // 2^-24

/// One triangular filter: the first FFT bin it covers and its weights from there.
struct Filter {
    first: usize,
    weights: Vec<f32>,
}

pub struct LogMel {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    filters: Vec<Filter>,
}

/// Features of one recording, stored band after band.
pub struct Features {
    pub values: Vec<f32>,
    pub bands: usize,
    pub frames: usize,
}

impl LogMel {
    pub fn new(bands: usize) -> Self {
        let window = (0..WINDOW).map(|i| 0.5 - 0.5 * (TAU * i as f32 / (WINDOW - 1) as f32).cos()).collect();
        Self { fft: FftPlanner::new().plan_fft_forward(FFT), window, filters: slaney_filters(bands) }
    }

    /// Returns `None` when the recording is too short for a statistic, or digital silence.
    pub fn compute(&self, samples: &[f32]) -> Option<Features> {
        let (bands, frames) = (self.filters.len(), samples.len() / HOP);
        if frames < 2 {
            return None;
        }
        let mut values = self.energies(samples, 0, frames);
        let mut heard = false;
        for band in values.chunks_exact_mut(frames) {
            // Measured from the first value, a band without any signal stays exactly zero.
            let base = band[0];
            let mean = base + band.iter().map(|v| v - base).sum::<f32>() / frames as f32;
            let variance = band.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / (frames - 1) as f32;
            let scale = 1.0 / (variance.sqrt() + 1e-5);
            for v in band {
                *v = (*v - mean) * scale;
                heard |= v.abs() > 1e-3;
            }
        }
        heard.then_some(Features { values, bands, frames })
    }

    /// The logarithms alone, for `count` frames from the frame `first` on, band after band.
    /// The window of a frame is centred on its start. Outside the recording there is silence.
    pub fn energies(&self, samples: &[f32], first: usize, count: usize) -> Vec<f32> {
        let rest = samples.windows(2).map(|w| w[1] - PRE_EMPHASIS * w[0]);
        let emphasised: Vec<f32> = samples.first().copied().into_iter().chain(rest).collect();
        let mut values = vec![0f32; self.filters.len() * count];
        let mut spectrum = vec![Complex32::default(); FFT];
        let mut scratch = vec![Complex32::default(); self.fft.get_inplace_scratch_len()];
        for t in 0..count {
            let from = ((first + t) * HOP) as isize - (WINDOW / 2) as isize;
            spectrum.fill(Complex32::default());
            for (i, w) in self.window.iter().enumerate() {
                let at = from + i as isize;
                if at >= 0 && (at as usize) < emphasised.len() {
                    spectrum[i].re = emphasised[at as usize] * w;
                }
            }
            self.fft.process_with_scratch(&mut spectrum, &mut scratch);
            for (b, filter) in self.filters.iter().enumerate() {
                let energy: f32 =
                    filter.weights.iter().zip(&spectrum[filter.first..]).map(|(w, c)| w * c.norm_sqr()).sum();
                values[b * count + t] = (energy + LOG_GUARD).ln();
            }
        }
        values
    }
}

fn to_mel(hz: f32) -> f32 {
    if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() * 27.0 / 6.4f32.ln() }
}

fn to_hz(mel: f32) -> f32 {
    if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * 6.4f32.ln() / 27.0).exp() }
}

fn slaney_filters(bands: usize) -> Vec<Filter> {
    let step = to_mel(RATE / 2.0) / (bands + 1) as f32;
    let bin_hz = RATE / FFT as f32;
    (0..bands)
        .map(|b| {
            let [left, centre, right] = [0, 1, 2].map(|i| to_hz((b + i) as f32 * step));
            let weight = |hz: f32| {
                let slope = if hz <= centre { (hz - left) / (centre - left) } else { (right - hz) / (right - centre) };
                slope.max(0.0) * 2.0 / (right - left)
            };
            let first = ((left / bin_hz).floor() as usize + 1).min(FFT / 2);
            let last = ((right / bin_hz).ceil() as usize).min(FFT / 2 + 1);
            Filter { first, weights: (first..last.max(first)).map(|i| weight(i as f32 * bin_hz)).collect() }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, seconds: f32) -> Vec<f32> {
        (0..(RATE * seconds) as usize).map(|i| 0.3 * (TAU * hz * i as f32 / RATE).sin()).collect()
    }

    #[test]
    fn a_tone_shows_up_in_its_own_band() {
        let mel = LogMel::new(128);
        // Half silence, half tone: the band of the tone changes most.
        let mut audio = vec![0.0; 8_000];
        audio.extend(tone(1_000.0, 0.5));
        let f = mel.compute(&audio).unwrap();
        assert_eq!((f.bands, f.frames, f.values.len()), (128, 100, 12_800));
        let expected = (to_mel(1_000.0) / to_mel(8_000.0) * 129.0) as usize - 1;
        let energy = |b: usize| -> f32 {
            let filter = &mel.filters[b];
            let hz = (filter.first as f32 + filter.weights.len() as f32 / 2.0) * RATE / FFT as f32;
            (hz - 1_000.0).abs()
        };
        assert!(energy(expected) < 60.0, "band {expected} is {} Hz away", energy(expected));
        let row = &f.values[expected * 100..(expected + 1) * 100];
        assert!(row[80] > 0.5 && row[10] < -0.5);
    }

    #[test]
    fn every_band_is_normalised() {
        let mut seed = 7u32;
        let noise: Vec<f32> = (0..16_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 16) as f32 / 65_536.0 - 0.5
            })
            .collect();
        let f = LogMel::new(128).compute(&noise).unwrap();
        for band in f.values.chunks_exact(f.frames) {
            let mean = band.iter().sum::<f32>() / f.frames as f32;
            let variance = band.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / (f.frames - 1) as f32;
            assert!(mean.abs() < 1e-3 && (variance - 1.0).abs() < 1e-2, "mean {mean}, variance {variance}");
        }
    }

    #[test]
    fn a_piece_has_the_same_energies_as_the_whole() {
        let mel = LogMel::new(80);
        let audio: Vec<f32> = tone(440.0, 0.3).into_iter().zip(tone(3_100.0, 0.3)).map(|(a, b)| a + b).collect();
        let whole = mel.energies(&audio, 0, 30);
        // Two frames before the first one are enough for its window.
        let piece = mel.energies(&audio[8 * HOP..], 2, 5);
        for band in 0..80 {
            assert_eq!(whole[band * 30 + 10..][..5], piece[band * 5..][..5]);
        }
        assert!(mel.energies(&[], 0, 3).iter().all(|v| *v == LOG_GUARD.ln()));
    }

    #[test]
    fn silence_and_tiny_input_give_nothing() {
        let mel = LogMel::new(80);
        assert!(mel.compute(&[0.0; 16_000]).is_none());
        assert!(mel.compute(&[0.1; 200]).is_none());
        assert!(mel.compute(&[]).is_none());
    }

    #[test]
    fn mel_scale_round_trips() {
        for hz in [50.0, 999.0, 1_000.0, 4_321.0, 8_000.0] {
            assert!((to_hz(to_mel(hz)) / hz - 1.0).abs() < 1e-4);
        }
    }
}
