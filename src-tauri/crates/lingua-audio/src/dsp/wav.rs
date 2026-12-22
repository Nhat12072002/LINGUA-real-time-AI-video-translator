//! Minimal WAV support: uploads to recognition services, and speech that arrives as WAV.

use lingua_types::{AppError, AppResult, ErrorCode};

/// Mono 16-bit WAV file in memory.
pub fn encode(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()));
    out
}

/// Little-endian 16-bit PCM, the raw format most speech services stream.
pub fn pcm16_to_f32(bytes: &[u8], out: &mut Vec<f32>) {
    out.extend(bytes.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32_768.0));
}

/// Reads a PCM or float WAV and returns mono samples with their rate.
pub fn decode(bytes: &[u8]) -> AppResult<(Vec<f32>, u32)> {
    let bad = |what: &str| {
        AppError::new(ErrorCode::InvalidResponse, format!("The audio data is not a usable WAV file ({what})."))
    };
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad("no RIFF header"));
    }
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut format = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32_at(bytes, at + 4) as usize;
        // Streamed files carry a wrong or maximal size, so take what is there.
        let body = &bytes[at + 8..(at + 8).saturating_add(size).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            let mut tag = u16_at(body, 0);
            if tag == 0xFFFE && body.len() >= 26 {
                tag = u16_at(body, 24);
            }
            format = Some((tag, u16_at(body, 2) as usize, u32_at(body, 4), u16_at(body, 14)));
        } else if id == b"data" {
            let (tag, channels, rate, bits) = format.ok_or_else(|| bad("no format"))?;
            if channels == 0 || rate == 0 {
                return Err(bad("empty format"));
            }
            let samples: Vec<f32> = match (tag, bits) {
                (1, 16) => body.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32_768.0).collect(),
                (1, 24) => body
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0)
                    .collect(),
                (1, 32) => body.as_chunks().0.iter().map(|b| i32::from_le_bytes(*b) as f32 / 2_147_483_648.0).collect(),
                (3, 32) => body.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)).collect(),
                _ => return Err(bad("unsupported sample format")),
            };
            let mut mono = Vec::with_capacity(samples.len() / channels);
            super::downmix(&samples, channels, &mut mono);
            return Ok((mono, rate));
        }
        at = (at + 8).saturating_add(size + (size & 1));
    }
    Err(bad("no audio"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::testing::sine;

    #[test]
    fn round_trip() {
        let input = sine(440.0, 0.7, 16_000, 0.1);
        let (out, rate) = decode(&encode(&input, 16_000)).unwrap();
        assert_eq!((rate, out.len()), (16_000, input.len()));
        assert!(input.iter().zip(&out).all(|(a, b)| (a - b).abs() < 1e-3));
    }

    #[test]
    fn accepts_streamed_files_and_extra_chunks() {
        let mut wav = encode(&[0.5, -0.5], 8_000);
        wav[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode(&wav).unwrap().0.len(), 2);

        let mut with_list = wav[..36].to_vec();
        with_list.extend_from_slice(b"LIST\x03\0\0\0abc\0");
        with_list.extend_from_slice(&wav[36..]);
        assert_eq!(decode(&with_list).unwrap().0.len(), 2);
    }

    #[test]
    fn rejects_garbage_without_panicking() {
        for bytes in [&b""[..], b"RIFF", b"not a wav file at all", &encode(&[0.1], 8_000)[..30]] {
            assert!(decode(bytes).is_err());
        }
    }
}
