use std::f64::consts::PI;

/// Streaming sample-rate converter for mono audio.
///
/// A polyphase windowed-sinc filter. Any pair of integer rates works, and the
/// output does not depend on how the input is cut into blocks.
pub struct Resampler {
    up: usize,
    down: usize,
    /// `up` filters of `taps` coefficients each.
    bank: Vec<f32>,
    taps: usize,
    /// Input that is still needed. Starts with silence so the first output is aligned.
    history: Vec<f32>,
    /// Position of the next output sample, in units of 1/`up` input samples,
    /// relative to the start of `history`.
    position: usize,
}

/// Zero crossings of the sinc on each side. More means a steeper filter.
const HALF_WIDTH: usize = 16;
const KAISER_BETA: f64 = 8.0;

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        assert!(from > 0 && to > 0, "sample rates must be positive");
        let g = gcd(from, to);
        let (up, down) = ((to / g) as usize, (from / g) as usize);
        // Below the lower Nyquist limit of the two rates, with room for the slope.
        let cutoff = 0.94 * (up as f64 / down as f64).min(1.0);
        let half = (HALF_WIDTH as f64 / cutoff).ceil() as usize;
        let taps = 2 * half;
        let mut bank = Vec::with_capacity(up * taps);
        for phase in 0..up {
            let frac = phase as f64 / up as f64;
            let row: Vec<f64> = (0..taps)
                .map(|k| {
                    let t = k as f64 - (half as f64 - 1.0) - frac;
                    cutoff * sinc(cutoff * t) * kaiser(t / half as f64)
                })
                .collect();
            // Unity gain for every phase keeps a constant signal constant.
            let sum: f64 = row.iter().sum();
            bank.extend(row.iter().map(|c| (c / sum) as f32));
        }
        Self { up, down, bank, taps, history: vec![0.0; half - 1], position: 0 }
    }

    pub fn is_passthrough(&self) -> bool {
        self.up == self.down
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.is_passthrough() {
            out.extend_from_slice(input);
            return;
        }
        self.history.extend_from_slice(input);
        loop {
            let start = self.position / self.up;
            let Some(window) = self.history.get(start..start + self.taps) else { break };
            let phase = self.position % self.up;
            let filter = &self.bank[phase * self.taps..][..self.taps];
            out.push(window.iter().zip(filter).map(|(a, b)| a * b).sum());
            self.position += self.down;
        }
        let used = (self.position / self.up).min(self.history.len());
        self.history.drain(..used);
        self.position -= used * self.up;
    }

    /// Pushes out the samples that are still inside the filter.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        if !self.is_passthrough() {
            self.process(&vec![0.0; self.taps / 2], out);
        }
    }
}

/// Converts a complete recording.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    let mut out = Vec::with_capacity(input.len() * to as usize / from as usize + 8);
    let mut r = Resampler::new(from, to);
    r.process(input, &mut out);
    r.finish(&mut out);
    out
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

fn kaiser(x: f64) -> f64 {
    if x.abs() >= 1.0 { 0.0 } else { bessel_i0(KAISER_BETA * (1.0 - x * x).sqrt()) / bessel_i0(KAISER_BETA) }
}

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-12 {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::testing::{sine, tone};

    #[test]
    fn keeps_speech_and_removes_what_would_alias() {
        for (from, to) in [(48_000, 16_000), (44_100, 16_000), (22_050, 48_000), (24_000, 48_000), (16_000, 48_000)] {
            let out = resample(&sine(1000.0, 0.5, from, 0.5), from, to);
            let expected = to as usize / 2;
            assert!(out.len().abs_diff(expected) < 80, "{from}->{to}: {} samples", out.len());
            let middle = &out[out.len() / 4..out.len() * 3 / 4];
            let level = tone(middle, 1000.0, to);
            assert!((level - 0.5).abs() < 0.01, "{from}->{to}: level {level}");
        }
        // 10 kHz does not exist at 16 kHz and must not fold back to 6 kHz.
        let out = resample(&sine(10_000.0, 0.5, 48_000, 0.5), 48_000, 16_000);
        let residue = crate::dsp::peak(&out[200..out.len() - 200]);
        assert!(residue < 0.001, "aliased: {residue}");
    }

    #[test]
    fn block_size_does_not_matter() {
        let input = sine(440.0, 0.8, 44_100, 0.3);
        let mut whole = vec![];
        Resampler::new(44_100, 16_000).process(&input, &mut whole);
        for size in [1, 7, 160, 441, 5000] {
            let (mut parts, mut r) = (vec![], Resampler::new(44_100, 16_000));
            input.chunks(size).for_each(|c| r.process(c, &mut parts));
            assert_eq!(parts, whole, "block size {size}");
        }
    }

    #[test]
    fn stays_aligned_with_the_input() {
        // A click must come out at the matching time, otherwise subtitles drift.
        let mut input = vec![0.0; 48_000];
        input[24_000] = 1.0;
        let out = resample(&input, 48_000, 16_000);
        let at = out.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert!(at.abs_diff(8_000) <= 1, "click moved to {at}");
    }
}
