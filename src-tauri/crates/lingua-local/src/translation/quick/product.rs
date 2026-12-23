//! Products with matrices of bytes, the only expensive step of the models.
//!
//! The weights stay as they are in the file: one row of bytes for every output. For a pair of
//! bytes the sign moves from the left factor to the right one. Two such products then always fit
//! into the 16 bits of `vpmaddubsw` (2 * 127 * 127 < 32768), so the result is exact on every processor.

/// The size of every input is a multiple of this ...
pub const INPUTS: usize = 32;
/// ... and the number of outputs of this.
pub const OUTPUTS: usize = 8;

/// Weights of one layer.
pub struct Matrix<'a> {
    /// One row of `inputs` bytes for every output.
    pub bytes: &'a [i8],
    pub inputs: usize,
    /// The value of one step of the bytes.
    pub step: f32,
    /// Steps of the bytes that the input becomes, for 1.0.
    pub input_scale: f32,
    pub bias: Option<&'a [f32]>,
}

/// `result[row][output] = input[row] * weights[output] + bias[output]`. `bytes` is only memory
/// that can be used again.
pub fn multiply(input: &[f32], weights: &Matrix, result: &mut Vec<f32>, bytes: &mut Vec<i8>) {
    let outputs = weights.bytes.len() / weights.inputs;
    let rows = input.len() / weights.inputs;
    assert!(weights.inputs.is_multiple_of(INPUTS) && outputs.is_multiple_of(OUTPUTS));
    assert!(weights.bias.is_none_or(|b| b.len() == outputs));
    result.clear();
    result.resize(rows * outputs, 0.0);
    bytes.clear();
    bytes.resize(rows * weights.inputs, 0);
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has the instructions.
        unsafe {
            fast::to_bytes(input, weights.input_scale, bytes);
            fast::multiply(bytes, weights, result);
        }
        return;
    }
    to_bytes(input, weights.input_scale, bytes);
    multiply_anywhere(bytes, weights, result);
}

/// Rounds the way the training did: to the nearest step, and halves to an even one.
fn to_bytes(values: &[f32], scale: f32, bytes: &mut [i8]) {
    for (value, byte) in values.iter().zip(bytes) {
        *byte = (value * scale).round_ties_even().clamp(-127.0, 127.0) as i8;
    }
}

fn multiply_anywhere(input: &[i8], weights: &Matrix, result: &mut [f32]) {
    let outputs = weights.bytes.len() / weights.inputs;
    let factor = weights.step / weights.input_scale;
    for (row, result) in input.chunks_exact(weights.inputs).zip(result.chunks_exact_mut(outputs)) {
        for (output, (weights_of_one, value)) in weights.bytes.chunks_exact(weights.inputs).zip(result).enumerate() {
            let sum: i32 = row.iter().zip(weights_of_one).map(|(a, b)| i32::from(*a) * i32::from(*b)).sum();
            *value = sum as f32 * factor + weights.bias.map_or(0.0, |b| b[output]);
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod fast {
    use super::{INPUTS, Matrix, OUTPUTS};
    use std::arch::x86_64::*;

    #[target_feature(enable = "avx2")]
    pub fn to_bytes(values: &[f32], scale: f32, bytes: &mut [i8]) {
        let factor = _mm256_set1_ps(scale);
        // The two packing steps work on halves of a register and leave the parts in this order.
        let order = _mm256_setr_epi32(0, 4, 1, 5, 2, 6, 3, 7);
        let lowest = _mm256_set1_epi8(-127);
        for (values, bytes) in values.as_chunks::<INPUTS>().0.iter().zip(bytes.as_chunks_mut::<INPUTS>().0) {
            let steps = |from: usize| {
                // SAFETY: `from` is at most 24, and there are 32 values.
                let part = unsafe { _mm256_loadu_ps(values.as_ptr().add(from)) };
                _mm256_cvtps_epi32(_mm256_mul_ps(part, factor))
            };
            let (first, second) = (_mm256_packs_epi32(steps(0), steps(8)), _mm256_packs_epi32(steps(16), steps(24)));
            let packed = _mm256_permutevar8x32_epi32(_mm256_packs_epi16(first, second), order);
            // SAFETY: there are 32 bytes.
            unsafe { _mm256_storeu_si256(bytes.as_mut_ptr().cast(), _mm256_max_epi8(packed, lowest)) };
        }
    }

    #[target_feature(enable = "avx2")]
    pub fn multiply(input: &[i8], weights: &Matrix, result: &mut [f32]) {
        let outputs = weights.bytes.len() / weights.inputs;
        let factor = _mm256_set1_ps(weights.step / weights.input_scale);
        for (group, weights_of_group) in weights.bytes.chunks_exact(OUTPUTS * weights.inputs).enumerate() {
            let place = group * OUTPUTS..(group + 1) * OUTPUTS;
            // SAFETY: the slice has eight values.
            let bias = weights.bias.map(|b| unsafe { _mm256_loadu_ps(b[place.clone()].as_ptr()) });
            let bias = bias.unwrap_or(_mm256_setzero_ps());
            for (row, result) in input.chunks_exact(weights.inputs).zip(result.chunks_exact_mut(outputs)) {
                let sums = _mm256_cvtepi32_ps(sums_of_eight(row, weights_of_group));
                let values = _mm256_add_ps(_mm256_mul_ps(sums, factor), bias);
                // SAFETY: the slice has eight values.
                unsafe { _mm256_storeu_ps(result[place.clone()].as_mut_ptr(), values) };
            }
        }
    }

    /// Products of one row with eight rows of weights that lie one after another.
    #[target_feature(enable = "avx2")]
    fn sums_of_eight(row: &[i8], weights: &[i8]) -> __m256i {
        let length = row.len();
        assert!(weights.len() == OUTPUTS * length && length.is_multiple_of(INPUTS));
        let ones = _mm256_set1_epi16(1);
        let mut sums = [_mm256_setzero_si256(); OUTPUTS];
        for at in (0..length).step_by(INPUTS) {
            // SAFETY: `at + 32` is not behind the end of the row, see above.
            let part = unsafe { _mm256_loadu_si256(row.as_ptr().add(at).cast()) };
            let size = _mm256_abs_epi8(part);
            // Written out, so that every sum stays in its register.
            macro_rules! add {
                ($($n:literal)*) => { $({
                    // The next eight rows: the processor does not foresee such short rows itself.
                    let next = weights.as_ptr().wrapping_add((OUTPUTS + $n) * length + at);
                    // SAFETY: `$n * length + at + 32` is not behind the end of the eight rows. The hint
                    // for the memory may point anywhere.
                    let bytes = unsafe {
                        _mm_prefetch::<_MM_HINT_T0>(next.cast());
                        _mm256_loadu_si256(weights.as_ptr().add($n * length + at).cast())
                    };
                    let pairs = _mm256_maddubs_epi16(size, _mm256_sign_epi8(bytes, part));
                    sums[$n] = _mm256_add_epi32(sums[$n], _mm256_madd_epi16(pairs, ones));
                })* };
            }
            add!(0 1 2 3 4 5 6 7);
        }
        // Every register holds eight parts of one sum. Afterwards one register holds the eight sums.
        let pairs = |n: usize| _mm256_hadd_epi32(sums[n], sums[n + 1]);
        let (low, high) = (_mm256_hadd_epi32(pairs(0), pairs(2)), _mm256_hadd_epi32(pairs(4), pairs(6)));
        _mm256_add_epi32(_mm256_permute2x128_si256::<0x20>(low, high), _mm256_permute2x128_si256::<0x31>(low, high))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_processor_gets_the_same_result() {
        let mut seed = 1u32;
        let mut random = |limit: i32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as i32 % (2 * limit + 1) - limit
        };
        for (inputs, outputs, rows) in [(256, 1536, 3), (384, 384, 1), (32, 8, 2)] {
            let bytes: Vec<i8> = (0..inputs * outputs).map(|_| random(127) as i8).collect();
            // Some of the values are too large for a byte.
            let input: Vec<f32> = (0..inputs * rows).map(|_| random(1000) as f32 / 500.0).collect();
            let bias: Vec<f32> = (0..outputs).map(|_| random(100) as f32).collect();
            for bias in [Some(bias.as_slice()), None] {
                let weights = Matrix { bytes: &bytes, inputs, step: 0.013, input_scale: 70.0, bias };
                let (mut result, mut expected) = (vec![], vec![0.0; rows * outputs]);
                let (mut steps, mut expected_steps) = (vec![], vec![0; input.len()]);
                multiply(&input, &weights, &mut result, &mut steps);
                to_bytes(&input, 70.0, &mut expected_steps);
                multiply_anywhere(&expected_steps, &weights, &mut expected);
                assert_eq!(steps, expected_steps);
                assert_eq!(result, expected);
            }
        }
    }
}
