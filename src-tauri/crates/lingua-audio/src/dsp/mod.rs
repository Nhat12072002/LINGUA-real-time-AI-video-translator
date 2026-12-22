//! Signal processing without any dependency on Windows, so all of it is unit tested.

pub mod level;
pub mod pitch;
pub mod resample;
pub mod segmenter;
pub mod stretch;
pub mod wav;

/// Sample rate of everything that goes to a recogniser.
pub const SPEECH_RATE: u32 = 16_000;
/// Samples per voice-detector frame at [`SPEECH_RATE`], 32 ms.
pub const FRAME_LEN: usize = 512;

/// Averages interleaved channels into one.
pub fn downmix(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    match channels {
        0 => {}
        1 => out.extend_from_slice(interleaved),
        2 => out.extend(interleaved.chunks_exact(2).map(|f| (f[0] + f[1]) * 0.5)),
        n => out.extend(interleaved.chunks_exact(n).map(|f| f.iter().sum::<f32>() / n as f32)),
    }
}

pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[cfg(test)]
pub(crate) mod testing {
    use std::f32::consts::TAU;

    pub fn sine(freq: f32, amplitude: f32, rate: u32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| amplitude * (TAU * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    /// Amplitude of one frequency.
    pub fn tone(samples: &[f32], freq: f32, rate: u32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, s) in samples.iter().enumerate() {
            let p = std::f64::consts::TAU * freq as f64 * i as f64 / rate as f64;
            re += *s as f64 * p.cos();
            im += *s as f64 * p.sin();
        }
        (2.0 * (re * re + im * im).sqrt() / samples.len() as f64) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_averages_every_layout() {
        let mut out = vec![];
        downmix(&[1.0, 0.0, 0.5, 0.5], 2, &mut out);
        assert_eq!(out, [0.5, 0.5]);
        out.clear();
        downmix(&[0.6, 0.0, 0.0, 0.0, 0.0, 0.0], 6, &mut out);
        assert!((out[0] - 0.1).abs() < 1e-6);
        out.clear();
        downmix(&[0.25, -0.25], 1, &mut out);
        assert_eq!(out, [0.25, -0.25]);
    }
}
