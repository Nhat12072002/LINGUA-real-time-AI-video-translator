use super::SPEECH_RATE;
use lingua_types::Gender;

const FRAME: usize = 640; // 40 ms
const HOP: usize = 480;
const LOWEST_HZ: f32 = 65.0;
const HIGHEST_HZ: f32 = 400.0;
/// Similarity between one period and the next that counts as a voiced sound.
const VOICED: f32 = 0.72;

/// Median pitch of the voiced parts of a line, or `None` when there are too few.
///
/// Expects 16 kHz audio. Music under the dialogue makes the result less certain,
/// which is why only clearly periodic frames are used.
pub fn median_pitch(samples: &[f32]) -> Option<f32> {
    let min_lag = (SPEECH_RATE as f32 / HIGHEST_HZ) as usize;
    let max_lag = (SPEECH_RATE as f32 / LOWEST_HZ) as usize;
    let mut found: Vec<f32> = samples
        .windows(FRAME + max_lag)
        .step_by(HOP)
        .filter_map(|w| frame_pitch(w, min_lag, max_lag))
        .collect();
    if found.len() < 5 {
        return None;
    }
    found.sort_unstable_by(f32::total_cmp);
    Some(found[found.len() / 2])
}

fn frame_pitch(w: &[f32], min_lag: usize, max_lag: usize) -> Option<f32> {
    let head = &w[..FRAME];
    let energy: f32 = head.iter().map(|s| s * s).sum();
    if energy / (FRAME as f32) < 1e-6 {
        return None;
    }
    let score = |lag: usize| {
        let shifted = &w[lag..lag + FRAME];
        let cross: f32 = head.iter().zip(shifted).map(|(a, b)| a * b).sum();
        let other: f32 = shifted.iter().map(|s| s * s).sum();
        cross / (energy * other).sqrt().max(1e-9)
    };
    let scores: Vec<f32> = (min_lag..=max_lag).map(score).collect();
    let best = scores.iter().copied().fold(0.0, f32::max);
    if best < VOICED {
        return None;
    }
    // Every multiple of the period matches as well. The first strong peak is the real one.
    let at = (1..scores.len() - 1)
        .find(|&i| scores[i] > 0.9 * best && scores[i] >= scores[i - 1] && scores[i] >= scores[i + 1])?;
    Some(SPEECH_RATE as f32 / (min_lag + at) as f32)
}

/// Rough voice type for automatic voice assignment. Overlapping ranges stay unknown.
pub fn voice_type(pitch_hz: f32) -> Gender {
    match pitch_hz {
        p if p < 155.0 => Gender::Male,
        p if p > 175.0 => Gender::Female,
        _ => Gender::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// A buzz with falling harmonics, close to a sung vowel.
    fn vowel(f0: f32, seconds: f32) -> Vec<f32> {
        (0..(SPEECH_RATE as f32 * seconds) as usize)
            .map(|i| {
                let t = i as f32 / SPEECH_RATE as f32;
                (1..=8).map(|h| (TAU * f0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 0.1
            })
            .collect()
    }

    #[test]
    fn finds_the_fundamental_not_a_multiple() {
        for f0 in [90.0, 120.0, 210.0, 280.0] {
            let p = median_pitch(&vowel(f0, 0.6)).unwrap();
            assert!((p / f0 - 1.0).abs() < 0.03, "{f0} Hz was read as {p} Hz");
        }
        assert_eq!(voice_type(110.0), Gender::Male);
        assert_eq!(voice_type(220.0), Gender::Female);
        assert_eq!(voice_type(165.0), Gender::Unknown);
    }

    #[test]
    fn silence_and_noise_have_no_pitch() {
        assert_eq!(median_pitch(&vec![0.0; 16_000]), None);
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..16_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 16) as f32 / 65_536.0 - 0.5
            })
            .collect();
        assert_eq!(median_pitch(&noise), None);
        assert_eq!(median_pitch(&[0.1; 100]), None);
    }
}
