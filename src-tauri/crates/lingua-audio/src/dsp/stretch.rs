/// Changes the tempo of speech without changing its pitch (WSOLA).
///
/// Works on a stream, so a voice can be sped up while it is still being
/// generated. `speed` above 1 makes the result shorter.
pub struct Stretcher {
    speed: f64,
    overlap: usize,
    hop: usize,
    search: usize,
    /// Input that is still needed.
    input: Vec<f32>,
    /// Where the natural continuation of the output starts in `input`.
    follow: usize,
    /// Where the next piece should start in `input` to keep the tempo.
    target: f64,
    started: bool,
}

impl Stretcher {
    /// Speeds outside [`Stretcher::RANGE`] sound broken and are limited.
    pub const RANGE: (f32, f32) = (0.4, 3.0);

    pub fn new(rate: u32, speed: f32) -> Self {
        let ms = |n: usize| n * rate as usize / 1000;
        let mut stretcher = Self {
            speed: 1.0,
            overlap: ms(12),
            hop: ms(30),
            search: ms(8),
            input: vec![],
            follow: 0,
            target: 0.0,
            started: false,
        };
        stretcher.set_speed(speed);
        stretcher
    }

    pub fn is_neutral(&self) -> bool {
        (self.speed - 1.0).abs() < 0.02
    }

    /// Counts for everything that is pushed from now on. The voice goes on without a break.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(Self::RANGE.0, Self::RANGE.1) as f64;
    }

    pub fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        if self.is_neutral() {
            // Something is left when the speed was another one before.
            self.finish(out);
            out.extend_from_slice(samples);
            return;
        }
        self.input.extend_from_slice(samples);
        if !self.started {
            if self.input.len() < self.hop {
                return;
            }
            out.extend_from_slice(&self.input[..self.hop]);
            self.follow = self.hop;
            self.target = self.hop as f64 * self.speed;
            self.started = true;
        }
        loop {
            let center = self.target as usize;
            let (from, to) = (center.saturating_sub(self.search), center + self.search);
            if to + self.hop + self.overlap > self.input.len() || self.follow + self.overlap > self.input.len() {
                break;
            }
            // Pick the start that continues the waveform most smoothly.
            let reference = &self.input[self.follow..self.follow + self.overlap];
            let mut best = (center, f32::MIN);
            for at in (from..=to).step_by(2) {
                let score = similarity(reference, &self.input[at..at + self.overlap]);
                if score > best.1 {
                    best = (at, score);
                }
            }
            let start = best.0;
            for i in 0..self.overlap {
                let t = i as f32 / self.overlap as f32;
                out.push(self.input[self.follow + i] * (1.0 - t) + self.input[start + i] * t);
            }
            out.extend_from_slice(&self.input[start + self.overlap..start + self.hop]);
            self.follow = start + self.hop;
            self.target += self.hop as f64 * self.speed;
        }
        // Forget what neither side can reach any more.
        let used = self.follow.min((self.target as usize).saturating_sub(self.search)).min(self.input.len());
        self.input.drain(..used);
        self.follow -= used;
        self.target -= used as f64;
    }

    /// Emits what is left at the end of the line.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        let rest = self.follow.min(self.input.len());
        out.extend_from_slice(&self.input[rest..]);
        self.input.clear();
        (self.follow, self.target, self.started) = (0, 0.0, false);
    }
}

/// Stretches a complete recording.
pub fn stretch(input: &[f32], rate: u32, speed: f32) -> Vec<f32> {
    let mut s = Stretcher::new(rate, speed);
    let mut out = Vec::with_capacity((input.len() as f64 / s.speed) as usize + s.hop);
    s.push(input, &mut out);
    s.finish(&mut out);
    out
}

fn similarity(reference: &[f32], candidate: &[f32]) -> f32 {
    let (mut cross, mut energy) = (0.0, 1e-9);
    for (a, b) in reference.iter().zip(candidate).step_by(2) {
        cross += a * b;
        energy += b * b;
    }
    cross / energy.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::testing::{sine, tone};

    #[test]
    fn length_follows_the_speed_and_pitch_stays() {
        let input = sine(200.0, 0.5, 24_000, 3.0);
        for speed in [0.8, 1.25, 1.5, 2.0] {
            let out = stretch(&input, 24_000, speed);
            let ratio = input.len() as f32 / out.len() as f32;
            assert!((ratio / speed - 1.0).abs() < 0.06, "speed {speed} gave {ratio}");
            let middle = &out[out.len() / 4..out.len() / 4 + 24_000 / 2];
            assert!(tone(middle, 200.0, 24_000) > 0.4, "pitch changed at speed {speed}");
            assert!(crate::dsp::peak(&out) < 0.56, "clicks at speed {speed}");
        }
    }

    #[test]
    fn a_stream_gives_the_same_result_as_one_block() {
        let input = sine(180.0, 0.5, 24_000, 1.0);
        let whole = stretch(&input, 24_000, 1.3);
        for size in [100, 777, 6000] {
            let (mut s, mut out) = (Stretcher::new(24_000, 1.3), vec![]);
            input.chunks(size).for_each(|c| s.push(c, &mut out));
            s.finish(&mut out);
            assert_eq!(out.len(), whole.len(), "chunk size {size}");
        }
    }

    #[test]
    fn the_speed_changes_in_the_middle_without_a_click() {
        let input = sine(200.0, 0.5, 24_000, 3.0);
        let (mut s, mut out, mut lengths) = (Stretcher::new(24_000, 1.0), vec![], vec![]);
        for (second, speed) in input.chunks(24_000).zip([1.0, 1.35, 1.0]) {
            s.set_speed(speed);
            second.chunks(480).for_each(|piece| s.push(piece, &mut out));
            lengths.push(out.len());
        }
        s.finish(&mut out);
        assert_eq!(lengths[0], 24_000);
        let faster = (lengths[1] - lengths[0]) as f32 / 24_000.0;
        assert!((faster - 1.0 / 1.35).abs() < 0.06, "the second one took {faster} s");
        let step = |wave: &[f32]| wave.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        assert!(step(&out) < 1.3 * step(&input), "the voice clicks");
        let all = 24_000.0 * (2.0 + 1.0 / 1.35);
        assert!((out.len() as f32 / all - 1.0).abs() < 0.03, "{} samples, not {all}", out.len());
    }

    #[test]
    fn neutral_speed_and_tiny_input_are_untouched() {
        let input = sine(200.0, 0.5, 24_000, 1.0);
        assert_eq!(stretch(&input, 24_000, 1.0), input);
        assert_eq!(stretch(&input[..100], 24_000, 1.5), &input[..100]);
        assert!(stretch(&[], 24_000, 1.5).is_empty());
    }
}
