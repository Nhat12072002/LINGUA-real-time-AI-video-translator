use super::{peak, rms};

/// Brings dialogue to a steady level before it is analysed.
///
/// Films whisper and shout, and players run at any volume. The gain follows the
/// loudness of the signal quickly when it gets louder and slowly when it gets
/// quieter. Near silence keeps the last gain instead of amplifying noise.
pub struct LevelControl {
    envelope: f32,
    gain: f32,
}

const TARGET_RMS: f32 = 0.08; // about -22 dBFS
const MAX_GAIN: f32 = 24.0; // +28 dB
const MIN_GAIN: f32 = 0.1; // -20 dB
const GATE_RMS: f32 = 0.0006; // about -64 dBFS
/// Loudest sample after the limiter.
const CEILING: f32 = 0.97;

impl Default for LevelControl {
    fn default() -> Self {
        Self { envelope: TARGET_RMS, gain: 1.0 }
    }
}

impl LevelControl {
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// Processes one frame of about 32 ms in place.
    pub fn process(&mut self, frame: &mut [f32]) {
        let level = rms(frame);
        if level > GATE_RMS {
            let speed = if level > self.envelope { 0.35 } else { 0.03 };
            self.envelope += (level - self.envelope) * speed;
        }
        let mut target = (TARGET_RMS / self.envelope).clamp(MIN_GAIN, MAX_GAIN);
        let loudest = peak(frame);
        if loudest * target > CEILING {
            target = CEILING / loudest;
        }
        // Glide inside the frame, so a gain change does not click.
        let step = (target - self.gain) / frame.len().max(1) as f32;
        for s in frame.iter_mut() {
            self.gain += step;
            *s = (*s * self.gain).clamp(-CEILING, CEILING);
        }
        self.gain = target;
    }
}

/// Collects meter data between two updates of the interface.
pub struct Meter {
    slice: usize,
    current: f32,
    filled: usize,
    bars: Vec<f32>,
    square_sum: f64,
    count: usize,
}

impl Meter {
    /// `slice` is the number of samples behind one bar.
    pub fn new(slice: usize) -> Self {
        Self { slice: slice.max(1), current: 0.0, filled: 0, bars: vec![], square_sum: 0.0, count: 0 }
    }

    pub fn push(&mut self, samples: &[f32]) {
        for s in samples {
            self.current = self.current.max(s.abs());
            self.square_sum += (*s as f64).powi(2);
            self.filled += 1;
            if self.filled == self.slice {
                self.bars.push(self.current);
                (self.current, self.filled) = (0.0, 0);
            }
        }
        self.count += samples.len();
    }

    /// Returns `(peak, rms, bars)` since the last call.
    pub fn take(&mut self) -> (f32, f32, Vec<f32>) {
        let bars = std::mem::take(&mut self.bars);
        let peak = bars.iter().copied().fold(self.current, f32::max);
        let rms = if self.count == 0 { 0.0 } else { (self.square_sum / self.count as f64).sqrt() as f32 };
        (self.square_sum, self.count) = (0.0, 0);
        (peak, rms, bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::testing::sine;
    use crate::dsp::{FRAME_LEN, SPEECH_RATE};

    fn run(level: &mut LevelControl, mut signal: Vec<f32>) -> Vec<f32> {
        signal.chunks_mut(FRAME_LEN).for_each(|f| level.process(f));
        signal
    }

    #[test]
    fn quiet_and_loud_dialogue_end_up_similar() {
        let quiet = run(&mut LevelControl::default(), sine(300.0, 0.01, SPEECH_RATE, 6.0));
        let loud = run(&mut LevelControl::default(), sine(300.0, 0.9, SPEECH_RATE, 6.0));
        let tail = |v: &[f32]| rms(&v[v.len() - 16_000..]);
        assert!((tail(&quiet) / TARGET_RMS - 1.0).abs() < 0.15, "quiet ends at {}", tail(&quiet));
        assert!((tail(&loud) / TARGET_RMS - 1.0).abs() < 0.15, "loud ends at {}", tail(&loud));
    }

    #[test]
    fn silence_and_faint_noise_are_not_amplified_further() {
        let mut level = LevelControl::default();
        run(&mut level, sine(300.0, 0.2, SPEECH_RATE, 2.0));
        let before = level.gain();
        let out = run(&mut level, sine(300.0, 0.0002, SPEECH_RATE, 5.0));
        assert!((level.gain() - before).abs() < 0.05);
        assert!(peak(&out) < 0.001);
        assert_eq!(peak(&run(&mut level, vec![0.0; 16_000])), 0.0);
    }

    #[test]
    fn never_clips_on_a_sudden_shout() {
        let mut level = LevelControl::default();
        run(&mut level, sine(300.0, 0.005, SPEECH_RATE, 6.0));
        assert!(peak(&run(&mut level, sine(300.0, 1.0, SPEECH_RATE, 0.5))) <= CEILING);
    }

    #[test]
    fn meter_reports_bars_once() {
        let mut m = Meter::new(100);
        m.push(&vec![0.5; 250]);
        let (peak, rms, bars) = m.take();
        assert_eq!((peak, bars.len()), (0.5, 2));
        assert!((rms - 0.5).abs() < 1e-6);
        m.push(&[0.1; 50]);
        assert_eq!(m.take().2.len(), 1);
        assert_eq!(m.take(), (0.0, 0.0, vec![]));
    }
}
