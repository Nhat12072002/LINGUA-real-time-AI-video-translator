//! Cuts long recordings into pieces a model can handle, and joins their texts.

use lingua_audio::dsp::SPEECH_RATE;
use std::ops::Range;

/// Longest piece for a model. Whisper drops sentences and Parakeet loses accuracy
/// above it, and Qwen3-ASR has room left for the longest text.
pub const MAX_PIECE: usize = 20 * SPEECH_RATE as usize;

const STEP: usize = SPEECH_RATE as usize / 50; // 20 ms
/// Steps that are averaged, so that the cut lands in a pause and not inside a consonant.
const PAUSE: usize = 10;

/// Cuts at the quietest moment in the second half of every piece. No piece is
/// longer than `max`, and none is a tiny rest.
pub fn pieces(samples: &[f32], max: usize) -> Vec<Range<usize>> {
    let mut pieces = vec![];
    let mut start = 0;
    while samples.len() - start > max {
        let rest = samples.len() - start;
        let latest = max.min(rest - max / 4);
        let cut = start + max / 2 + quietest(&samples[start + max / 2..start + latest]);
        pieces.push(start..cut);
        start = cut;
    }
    pieces.push(start..samples.len());
    pieces
}

/// Centre of the quietest stretch. The latest one wins, because long pieces are better understood.
fn quietest(samples: &[f32]) -> usize {
    let energy: Vec<f32> = samples.chunks(STEP).map(|c| c.iter().map(|s| s * s).sum()).collect();
    let mut best = (samples.len(), f32::INFINITY);
    for (i, stretch) in energy.windows(PAUSE).enumerate() {
        let sum = stretch.iter().sum::<f32>();
        if sum <= best.1 {
            best = ((i + PAUSE / 2) * STEP, sum);
        }
    }
    best.0
}

/// Appends the text of the next piece. Chinese and Japanese get no space in between.
pub fn append(text: &mut String, next: &str) {
    let next = next.trim();
    if let (Some(before), Some(after)) = (text.chars().last(), next.chars().next())
        && !is_unspaced(before)
        && !is_unspaced(after)
    {
        text.push(' ');
    }
    text.push_str(next);
}

/// Characters of Chinese and Japanese, with their punctuation.
fn is_unspaced(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = SPEECH_RATE as usize;

    #[test]
    fn a_short_recording_stays_whole() {
        for length in [0, 1, MAX_PIECE] {
            let pieces = pieces(&vec![0.1; length], MAX_PIECE);
            assert_eq!((pieces.len(), pieces[0].len()), (1, length));
        }
    }

    #[test]
    fn a_long_recording_is_cut_in_the_pause() {
        let mut samples = vec![0.3; 30 * SECOND];
        samples[14 * SECOND..14 * SECOND + 4800].fill(0.001);
        // A single quiet moment inside a word is not a pause.
        samples[17 * SECOND..17 * SECOND + 320].fill(0.0);
        let pieces = pieces(&samples, MAX_PIECE);
        assert_eq!(pieces.len(), 2);
        assert!((14 * SECOND..14 * SECOND + 4800).contains(&pieces[0].end), "{pieces:?}");
        assert_eq!(pieces[1], pieces[0].end..samples.len());
    }

    #[test]
    fn pieces_cover_everything_and_none_is_tiny() {
        for extra in [1, 100, SECOND, 9 * SECOND, 25 * SECOND, 71 * SECOND] {
            for level in [0.0, 0.2] {
                let samples = vec![level; MAX_PIECE + extra];
                let pieces = pieces(&samples, MAX_PIECE);
                assert_eq!(pieces[0].start, 0);
                assert_eq!(pieces[pieces.len() - 1].end, samples.len());
                assert!(pieces.windows(2).all(|p| p[0].end == p[1].start));
                assert!(pieces.iter().all(|p| p.len() >= MAX_PIECE / 4 && p.len() <= MAX_PIECE), "{pieces:?}");
            }
        }
    }

    #[test]
    fn texts_are_joined_like_their_language_is_written() {
        let join = |parts: &[&str]| {
            let mut text = String::new();
            parts.iter().for_each(|p| append(&mut text, p));
            text
        };
        assert_eq!(join(&["Xin chào.", " Tôi là", "", "Nam."]), "Xin chào. Tôi là Nam.");
        assert_eq!(join(&["", "안녕하세요", "여러분"]), "안녕하세요 여러분");
        assert_eq!(join(&["很多人认为", "他们"]), "很多人认为他们");
        assert_eq!(join(&["そうです。", "OK"]), "そうです。OK");
    }
}
