//! Guesses how an unknown English word is spoken: a small recurrent network from the
//! project g2p_en, <https://github.com/Kyubyong/g2p>, trained on the CMU dictionary.

use crate::onnx::{self, Failure, failed};
use std::collections::HashMap;
use std::path::Path;

/// Size of the state and of every letter and sound inside of the network.
const SIZE: usize = 256;
/// The numbers of the first letter, of the end of a word, and of the two signs around its sounds.
const FIRST_LETTER: usize = 3;
const END_OF_WORD: usize = 2;
const START: usize = 2;
const END: usize = 3;
/// The network learned from words, and it loses its way in longer ones.
const LONGEST_WORD: usize = 16;
const MOST_SOUNDS: usize = 20;

/// The sounds after `START` and `END`, in the letters of the Paradee voices.
const SOUNDS: [&str; 70] = [
    "ɑ", "ˈɑ", "ˌɑ", "æ", "ˈæ", "ˌæ", "ə", "ˈʌ", "ˌʌ", "ɔ", "ˈɔ", "ˌɔ", "W", "ˈW", "ˌW", "I", "ˈI", "ˌI", "b", "ʧ",
    "d", "ð", "ɛ", "ˈɛ", "ˌɛ", "əɹ", "ˈɜɹ", "ˌɜɹ", "A", "ˈA", "ˌA", "f", "ɡ", "h", "ɪ", "ˈɪ", "ˌɪ", "i", "ˈi", "ˌi",
    "ʤ", "k", "l", "m", "n", "ŋ", "O", "ˈO", "ˌO", "Y", "ˈY", "ˌY", "p", "ɹ", "s", "ʃ", "t", "θ", "ʊ", "ˈʊ", "ˌʊ", "u",
    "u", "ˈu", "ˌu", "v", "w", "j", "z", "ʒ",
];

pub struct Guesser {
    letters: Vec<f32>,
    reader: Cell,
    sounds: Vec<f32>,
    writer: Cell,
    /// Turns a state into a score for every sound.
    scores: Layer,
}

/// Weights with one row for every output.
struct Layer {
    weights: Vec<f32>,
    bias: Vec<f32>,
}

/// A gated recurrent unit.
struct Cell {
    input: Layer,
    state: Layer,
}

impl Guesser {
    pub fn read(file: &Path) -> onnx::Result<Self> {
        Self::parse(&std::fs::read(file).map_err(failed)?)
    }

    fn parse(file: &[u8]) -> onnx::Result<Self> {
        let mut arrays = arrays(file).ok_or_else(damaged)?;
        let mut take = |name: &str, length: usize| {
            arrays.remove(&format!("{name}.npy")).filter(|values| values.len() == length).ok_or_else(damaged)
        };
        let mut layer = |weights: &str, bias: &str, rows: usize| {
            Ok::<_, Failure>(Layer { weights: take(weights, rows * SIZE)?, bias: take(bias, rows)? })
        };
        let reader =
            Cell { input: layer("enc_w_ih", "enc_b_ih", 3 * SIZE)?, state: layer("enc_w_hh", "enc_b_hh", 3 * SIZE)? };
        let writer =
            Cell { input: layer("dec_w_ih", "dec_b_ih", 3 * SIZE)?, state: layer("dec_w_hh", "dec_b_hh", 3 * SIZE)? };
        let known = END + 1 + SOUNDS.len();
        let scores = layer("fc_w", "fc_b", known)?;
        let letters = take("enc_emb", (FIRST_LETTER + 26) * SIZE)?;
        let sounds = take("dec_emb", known * SIZE)?;
        Ok(Self { letters, reader, sounds, writer, scores })
    }

    /// The American sounds of a word of small letters from a to z.
    pub fn sounds(&self, word: &str) -> String {
        let letters: Vec<usize> =
            word.bytes().filter(u8::is_ascii_lowercase).map(|b| FIRST_LETTER + usize::from(b - b'a')).collect();
        letters.chunks(LONGEST_WORD).map(|part| self.part(part)).collect()
    }

    fn part(&self, letters: &[usize]) -> String {
        let row = |table: &[f32], number: usize| table[number * SIZE..][..SIZE].to_vec();
        let mut state = vec![0.0; SIZE];
        for letter in letters.iter().chain([&END_OF_WORD]) {
            self.reader.step(&row(&self.letters, *letter), &mut state);
        }
        let mut out = String::new();
        let mut last = START;
        for _ in 0..MOST_SOUNDS {
            self.writer.step(&row(&self.sounds, last), &mut state);
            let scores = self.scores.apply(&state);
            last = (0..scores.len()).max_by(|a, b| scores[*a].total_cmp(&scores[*b])).unwrap_or(END);
            let Some(sound) = last.checked_sub(END + 1).and_then(|at| SOUNDS.get(at)) else { break };
            out.push_str(sound);
        }
        out
    }
}

impl Layer {
    fn apply(&self, input: &[f32]) -> Vec<f32> {
        let row = |weights: &[f32]| weights.iter().zip(input).map(|(w, x)| w * x).sum::<f32>();
        self.weights.chunks(SIZE).zip(&self.bias).map(|(weights, bias)| row(weights) + bias).collect()
    }
}

impl Cell {
    fn step(&self, input: &[f32], state: &mut [f32]) {
        let (from_input, from_state) = (self.input.apply(input), self.state.apply(state));
        let gate = |at: usize| 1.0 / (1.0 + (-from_input[at] - from_state[at]).exp());
        for (i, value) in state.iter_mut().enumerate() {
            let (reset, keep) = (gate(i), gate(SIZE + i));
            let new = (from_input[2 * SIZE + i] + reset * from_state[2 * SIZE + i]).tanh();
            *value = (1.0 - keep) * new + keep * *value;
        }
    }
}

fn damaged() -> Failure {
    Failure("the network for unknown words is damaged".into())
}

/// The arrays in a file of NumPy: a ZIP archive without compression.
fn arrays(file: &[u8]) -> Option<HashMap<String, Vec<f32>>> {
    let short = |at: usize| Some(usize::from(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?)));
    let long = |at: usize| usize::try_from(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?)).ok();
    let mut found = HashMap::new();
    let mut at = 0;
    while file.get(at..at + 4)? == b"PK\x03\x04" {
        let (size, name, extra) = (long(at + 18)?, short(at + 26)?, short(at + 28)?);
        let start = at + 30 + name + extra;
        let name = std::str::from_utf8(file.get(at + 30..at + 30 + name)?).ok()?;
        // A text with the type and the shape stands before the numbers.
        let numbers = file.get(start + 10 + short(start + 8)?..start.checked_add(size)?)?;
        let numbers = numbers.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b));
        found.insert(name.to_owned(), numbers.collect());
        at = start + size;
    }
    Some(found)
}

#[cfg(test)]
impl Guesser {
    /// Has no sound for any word.
    pub fn silent() -> Self {
        let layer = |rows: usize| Layer { weights: vec![0.0; rows * SIZE], bias: vec![0.0; rows] };
        let cell = || Cell { input: layer(3 * SIZE), state: layer(3 * SIZE) };
        let known = END + 1 + SOUNDS.len();
        let mut scores = layer(known);
        scores.bias[END] = 1.0;
        let table = |rows: usize| vec![0.0; rows * SIZE];
        Self { letters: table(FIRST_LETTER + 26), reader: cell(), sounds: table(known), writer: cell(), scores }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_files_are_errors() {
        for file in [&b""[..], b"PK", b"PK\x03\x04", &[b"PK\x03\x04".as_slice(), &[255; 60]].concat(), &[0; 100]] {
            assert!(Guesser::parse(file).is_err());
        }
    }

    #[test]
    fn names_are_guessed() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let guesser = Guesser::read(&Path::new(&models).join("paradee-en/checkpoint20.npz")).unwrap();
        assert_eq!(guesser.sounds("hermione"), "hˈɜɹmiˌOn");
        assert_eq!(guesser.sounds(""), "");
        assert!(guesser.sounds(&"abcdefghij".repeat(10)).chars().count() > 50, "nothing of a long word is lost");
    }
}
