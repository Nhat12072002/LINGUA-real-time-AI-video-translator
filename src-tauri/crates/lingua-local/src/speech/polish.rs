//! Makes generated audio ready to play: no silence, even loudness, clean edges.

use lingua_audio::dsp::{peak, rms};

/// Quieter than this is not speech.
const SILENCE: f32 = 0.012;
/// Average level of the spoken parts, about -19 dBFS.
const LOUDNESS: f32 = 0.11;
/// Loudest allowed sample.
const CEILING: f32 = 0.95;
/// Kept around the speech, so that soft consonants survive.
const LEAD_MS: usize = 20;
const TAIL_MS: usize = 60;
const FADE_MS: usize = 8;
/// A pause inside a sentence is shortened to this. The model sometimes makes much longer ones.
const LONGEST_PAUSE_MS: usize = 320;
/// Nobody says a letter faster. Of 1654 measured sentences, 59 were shorter than this,
/// and a recogniser understood only one of them.
const SHORTEST_LETTER_MS: usize = 18;

/// Work happens in steps of 10 ms.
fn step(rate: u32) -> usize {
    (rate as usize / 100).max(1)
}

pub fn polish(samples: &[f32], rate: u32) -> Vec<f32> {
    let step = step(rate);
    let loud: Vec<bool> = samples.chunks(step).map(|c| peak(c) > SILENCE).collect();
    let (Some(first), Some(last)) = (loud.iter().position(|l| *l), loud.iter().rposition(|l| *l)) else {
        return vec![];
    };
    let from = first.saturating_sub(LEAD_MS / 10) * step;
    let to = ((last + 1 + TAIL_MS / 10) * step).min(samples.len());
    let mut out = shorten_pauses(&samples[from..to], step);
    level(&mut out, step);
    fade(&mut out, rate as usize * FADE_MS / 1000);
    out
}

/// True when a polished sentence lasts less than its text can take, so words are missing.
pub fn is_too_short(polished: &[f32], rate: u32, effort: usize) -> bool {
    polished.len() * 1000 < (LEAD_MS + TAIL_MS + effort * SHORTEST_LETTER_MS) * rate as usize
}

/// Takes the middle out of long pauses.
fn shorten_pauses(samples: &[f32], step: usize) -> Vec<f32> {
    let half = LONGEST_PAUSE_MS / 20 * step;
    let mut out = Vec::with_capacity(samples.len());
    // Start of the current pause.
    let mut quiet = None;
    for (i, chunk) in samples.chunks(step).enumerate() {
        if peak(chunk) <= SILENCE {
            quiet.get_or_insert(out.len());
        } else if let Some(start) = quiet.take()
            && out.len() > start + 2 * half
        {
            let end = i * step;
            out.truncate(start + half);
            out.extend_from_slice(&samples[end - half..end]);
        }
        out.extend_from_slice(chunk);
    }
    out
}

/// Brings the spoken parts to the same average level for every voice.
fn level(samples: &mut [f32], step: usize) {
    let (mut energy, mut count) = (0.0, 0);
    for chunk in samples.chunks(step).filter(|c| peak(c) > SILENCE) {
        energy += rms(chunk).powi(2) * chunk.len() as f32;
        count += chunk.len();
    }
    if count == 0 {
        return;
    }
    let gain = (LOUDNESS / (energy / count as f32).sqrt()).min(CEILING / peak(samples));
    samples.iter_mut().for_each(|s| *s *= gain);
}

/// Starts and ends at zero, so that nothing clicks.
fn fade(samples: &mut [f32], length: usize) {
    let length = length.min(samples.len() / 2);
    for i in 0..length {
        let gain = i as f32 / length as f32;
        samples[i] *= gain;
        let last = samples.len() - 1 - i;
        samples[last] *= gain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 22_050;

    fn tone(amplitude: f32, ms: usize) -> Vec<f32> {
        (0..RATE as usize * ms / 1000).map(|i| amplitude * (i as f32 * 0.1).sin()).collect()
    }

    fn silence(ms: usize) -> Vec<f32> {
        vec![0.0; RATE as usize * ms / 1000]
    }

    fn ms(samples: &[f32]) -> usize {
        samples.len() * 1000 / RATE as usize
    }

    #[test]
    fn silence_around_the_speech_is_removed() {
        let out = polish(&[silence(700), tone(0.3, 500), silence(900)].concat(), RATE);
        assert!((570..=600).contains(&ms(&out)), "{} ms", ms(&out));
        assert_eq!((out[0], out[out.len() - 1]), (0.0, 0.0));
        assert!(polish(&silence(500), RATE).is_empty());
        assert!(polish(&[], RATE).is_empty());
    }

    #[test]
    fn a_line_without_its_words_is_noticed() {
        let too_short = |ms, effort| is_too_short(&polish(&tone(0.3, ms), RATE), RATE, effort);
        assert!(is_too_short(&[], RATE, 1));
        assert!(too_short(150, 15) && !too_short(400, 15));
        assert!(!too_short(150, 3), "one word");
    }

    #[test]
    fn only_long_pauses_inside_are_shortened() {
        let with_pause = |pause| ms(&polish(&[tone(0.3, 300), silence(pause), tone(0.3, 300)].concat(), RATE)) as i64;
        assert!((with_pause(200) - 800).abs() < 20, "{}", with_pause(200));
        assert!((with_pause(2_000) - 920).abs() < 30, "{}", with_pause(2_000));
        assert!((with_pause(2_000) - with_pause(1_000)).abs() <= 10);
    }

    #[test]
    fn all_voices_get_the_same_loudness() {
        for amplitude in [0.05, 0.3, 1.0] {
            let out = polish(&tone(amplitude, 1_000), RATE);
            assert!((rms(&out[2_000..20_000]) - LOUDNESS).abs() < 0.01);
        }
        // A single loud crack must not be pushed over the limit.
        let mut crack = tone(0.03, 1_000);
        crack[5_000] = 0.9;
        assert!(peak(&polish(&crack, RATE)) <= CEILING + 1e-3);
    }
}
