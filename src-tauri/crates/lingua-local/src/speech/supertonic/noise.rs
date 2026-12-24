//! The noise that the model turns into speech.

use std::f64::consts::TAU;

/// Normal noise. The same seed gives the same numbers.
pub fn noise(seed: u64, count: usize) -> Vec<f32> {
    let mut state = seed;
    // SplitMix64, from 0 to 1.
    let mut uniform = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    };
    // Box and Muller: two normal numbers out of two uniform ones.
    let pairs = std::iter::repeat_with(|| {
        let radius = (-2.0 * (1.0 - uniform()).ln()).sqrt();
        let (sin, cos) = (TAU * uniform()).sin_cos();
        [(radius * cos) as f32, (radius * sin) as f32]
    });
    pairs.flatten().take(count).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_noise_is_normal_and_depends_only_on_the_seed() {
        let numbers = noise(1, 100_001);
        assert_eq!(numbers.len(), 100_001);
        let average = |f: fn(f32) -> f32| numbers.iter().map(|n| f(*n)).sum::<f32>() / numbers.len() as f32;
        assert!(average(|n| n).abs() < 0.01 && (average(|n| n * n) - 1.0).abs() < 0.02);
        // 68.3 % lie within one standard deviation, and 0.3 % outside of three.
        assert!((average(|n| f32::from(n.abs() < 1.0)) - 0.683).abs() < 0.01);
        assert!((average(|n| f32::from(n.abs() > 3.0)) - 0.0027).abs() < 0.001);
        assert_eq!(noise(1, 100), numbers[..100]);
        assert_ne!(noise(2, 100), numbers[..100]);
    }
}
