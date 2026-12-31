//! Tells speech from music, noise and silence with the Silero model.

use crate::onnx::{Failure, Graph, Result, failed};
use lingua_providers::VoiceDetector;
use lingua_types::{AppError, AppResult, ErrorCode};
use ort::session::Session;
use ort::value::{DynValue, Tensor};

/// Version 4, which needs no samples of the previous frame. See `assets/README.md`.
static MODEL: &[u8] = include_bytes!("../assets/silero_vad.onnx");

/// Shape of the two memories of the model.
const STATE: [usize; 3] = [2, 1, 64];
/// Loudest value of the noise under digital silence, far below what anybody hears.
const HISS: f32 = 2e-4;

/// Where speech ends. This lies below the threshold where it starts, so that a
/// soft syllable does not cut a word. A very low threshold needs an end as well.
fn end_threshold(start: f32) -> f32 {
    (start - 0.15).max(start / 3.0)
}

pub struct SileroDetector {
    session: Session,
    /// `h` and `c` of the last frame. `None` is a fresh start.
    memory: Option<(DynValue, DynValue)>,
    threshold: f32,
    speaking: bool,
    certainty: f32,
    hiss: Hiss,
    /// A failure is logged once and not for every frame.
    failing: bool,
}

impl SileroDetector {
    /// `threshold` is the speech probability, 0 to 1, from which a frame counts as speech.
    pub fn new(threshold: f32) -> AppResult<Self> {
        let session = Graph::new(1).open_bytes(MODEL).map_err(|Failure(reason)| {
            AppError::new(ErrorCode::ModelLoadFailed, format!("The voice detector could not start: {reason}"))
                .with_hint("Install LINGUA again to repair its files.")
        })?;
        Ok(Self { session, memory: None, threshold, speaking: false, certainty: 0.0, hiss: Hiss(1), failing: false })
    }

    /// Probability that `frame` contains speech. Frames must follow each other without gaps.
    pub fn probability(&mut self, frame: &[f32]) -> Result<f32> {
        let empty = || Tensor::from_array((STATE, vec![0f32; STATE.iter().product()])).map(Tensor::into_dyn);
        let (h, c) = match self.memory.take() {
            Some(memory) => memory,
            None => (empty()?, empty()?),
        };
        let mut frame = frame.to_vec();
        // The model knows only recordings, and no room is ever perfectly still. When exact zeros follow
        // speech, as in films and generated voices, it hears speech for up to a second longer.
        if frame.iter().all(|sample| *sample == 0.0) {
            frame.fill_with(|| self.hiss.next());
        }
        let x = Tensor::from_array(([1, frame.len()], frame))?;
        let mut out = self.session.run(ort::inputs!["x" => x, "h" => h, "c" => c])?;
        let lost = || failed("the voice detector lost its memory");
        self.memory = Some((out.remove("new_h").ok_or_else(lost)?, out.remove("new_c").ok_or_else(lost)?));
        let (_, probability) = out["prob"].try_extract_tensor::<f32>()?;
        probability.first().copied().ok_or_else(|| failed("the voice detector returned nothing"))
    }
}

/// Faint noise, the same one in every run of the program.
struct Hiss(u32);

impl Hiss {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.0 >> 16) as f32 / 32_768.0 - 1.0) * HISS
    }
}

impl VoiceDetector for SileroDetector {
    fn is_speech(&mut self, frame: &[f32]) -> bool {
        match self.probability(frame) {
            Ok(p) => {
                (self.failing, self.certainty) = (false, p);
                self.speaking = p >= if self.speaking { end_threshold(self.threshold) } else { self.threshold };
            }
            Err(Failure(reason)) => {
                if !self.failing {
                    tracing::error!(reason, "the voice detector failed, everything counts as speech now");
                }
                // Losing dialogue is worse than recognising noise.
                (self.failing, self.speaking, self.certainty) = (true, true, 1.0);
            }
        }
        self.speaking
    }

    fn certainty(&self) -> f32 {
        self.certainty
    }

    fn reset(&mut self) {
        self.memory = None;
        self.speaking = false;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lingua_audio::dsp::{FRAME_LEN, wav};

    /// 1.8 seconds of generated speech, see `assets/README.md`.
    pub(crate) fn spoken_sample() -> Vec<f32> {
        wav::decode(include_bytes!("../assets/test-speech.wav")).unwrap().0
    }

    /// Share of the frames in which the detector hears speech.
    fn share(detector: &mut SileroDetector, samples: &[f32]) -> f32 {
        let frames = samples.as_chunks::<FRAME_LEN>().0;
        frames.iter().filter(|f| detector.is_speech(*f)).count() as f32 / frames.len() as f32
    }

    fn tone(hz: f32) -> Vec<f32> {
        (0..32_000).map(|i| 0.3 * (std::f32::consts::TAU * hz * i as f32 / 16_000.0).sin()).collect()
    }

    fn noise() -> Vec<f32> {
        let mut state = 1u32;
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 16) as f32 / 32_768.0 - 1.0
        };
        (0..32_000).map(|_| 0.2 * next()).collect()
    }

    #[test]
    fn speech_is_heard_and_other_sounds_are_not() {
        let mut detector = SileroDetector::new(0.5).unwrap();
        assert!(share(&mut detector, &spoken_sample()) > 0.8);
        for other in [vec![0.0; 32_000], noise(), tone(220.0), tone(1_000.0)] {
            detector.reset();
            assert_eq!(share(&mut detector, &other), 0.0);
        }
    }

    /// Without the noise the model hears speech in the zeros for up to 4 frames here.
    #[test]
    fn speech_ends_soon_when_digital_silence_follows() {
        let speech = spoken_sample();
        let frames = speech.as_chunks::<FRAME_LEN>().0;
        let mut detector = SileroDetector::new(0.5).unwrap();
        // Cut off at many places, also in the middle of a word.
        let mut late = vec![];
        for length in (10..frames.len()).step_by(3) {
            detector.reset();
            if !frames[..length].iter().map(|f| detector.is_speech(f)).last().unwrap() {
                continue;
            }
            let silence = (0..60).map(|_| detector.is_speech(&[0.0; FRAME_LEN]));
            late.push(silence.filter(|speaking| *speaking).count());
        }
        println!("frames of silence that count as speech: {late:?}");
        assert!(late.len() > 8 && late.iter().all(|frames| *frames <= 2), "{late:?}");
    }

    #[test]
    fn a_reset_forgets_everything() {
        let speech = spoken_sample();
        let frames = speech.as_chunks::<FRAME_LEN>().0;
        let mut detector = SileroDetector::new(0.5).unwrap();
        let run = |d: &mut SileroDetector| frames.iter().map(|f| d.probability(f).unwrap()).collect::<Vec<_>>();
        let first = run(&mut detector);
        assert_ne!(run(&mut detector), first, "the model remembers");
        detector.is_speech(&frames[10]);
        detector.reset();
        assert!(!detector.is_speech(&[0.0; FRAME_LEN]));
        detector.reset();
        assert_eq!(run(&mut detector), first);
    }

    #[test]
    fn speech_ends_later_than_it_starts() {
        assert!((end_threshold(0.5) - 0.35).abs() < 1e-6);
        assert!(end_threshold(0.1) > 0.03, "a sensitive detector must still find an end");
    }

    #[test]
    fn a_broken_frame_does_not_hide_speech() {
        let mut detector = SileroDetector::new(0.5).unwrap();
        assert!(detector.is_speech(&[0.0; 100]));
        assert_eq!(detector.certainty(), 1.0);
        assert!(!detector.is_speech(&[0.0; FRAME_LEN]), "it recovers with the next frame");
        assert!(detector.certainty() < 0.5);
    }
}
