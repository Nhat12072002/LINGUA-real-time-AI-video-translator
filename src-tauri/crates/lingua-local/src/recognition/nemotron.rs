//! Nemotron 3.5 ASR Streaming by NVIDIA: writes along while somebody speaks.
//!
//! The model takes 320 ms of sound at a time and remembers what came before. A word is known about
//! a third of a second after it was said, and it never changes afterwards. The models that hear a
//! whole line make fewer mistakes, so this text is only for the time until a line ends.
//!
//! The encoder turns the features of one step into four vectors. For each of them the decoder and
//! the joiner write tokens until they have nothing more to say.

use crate::mel::{HOP, LogMel, WINDOW};
use crate::onnx::{Graph, Result, failed, largest};
use lingua_audio::dsp::SPEECH_RATE;
use lingua_types::normalize_language;
use ort::session::Session;
use ort::value::{DynValue, Tensor, TensorRef};
use std::path::Path;

/// Languages of the model, as LINGUA codes, with their numbers in the model. It writes more of
/// them, but not well enough. For Chinese it knows only the simplified signs.
pub const LANGUAGES: &[(&str, i64)] = &[
    ("en", 0),
    ("es", 3),
    ("zh-Hans", 4),
    ("hi", 6),
    ("ar", 7),
    ("fr", 8),
    ("de", 9),
    ("ja", 10),
    ("ru", 11),
    ("pt", 12),
    ("ko", 14),
    ("it", 15),
    ("nl", 16),
    ("pl", 17),
    ("tr", 18),
    ("uk", 19),
    ("ro", 20),
    ("cs", 22),
    ("hu", 23),
    ("sv", 24),
    ("da", 25),
    ("fi", 26),
    ("sk", 28),
    ("hr", 29),
    ("bg", 30),
    ("vi", 33),
    ("et", 60),
    ("no", 103),
];
/// Lets the model find out the language, which it then writes behind each sentence.
const ANY_LANGUAGE: i64 = 101;

/// Files of the download.
const DECODER: &str = "decoder.int8.onnx";
const JOINER: &str = "joiner.int8.onnx";
const TOKENS: &str = "tokens.txt";
/// A faster way to compute the same as `encoder.int8.onnx`. It reads the weights out of that file.
static ENCODER: &[u8] = include_bytes!("../../assets/nemotron-encoder.onnx");

const BANDS: usize = 128;
/// Frames that the encoder takes, and how many of them are new.
const FRAMES: usize = 41;
const NEW_FRAMES: usize = 32;
/// Sound in front of the first frame, which its window needs.
const MARGIN: usize = 2 * HOP;
/// Sound for one step, and how much of it is new.
const NEEDED: usize = MARGIN + (FRAMES - 1) * HOP + WINDOW / 2;
const STEP: usize = NEW_FRAMES * HOP;
/// The model does not listen to the first 160 ms, so it gets silence there.
const LEAD: usize = 16 * HOP;
/// Sound behind one vector of the encoder.
const VECTOR: usize = 8 * HOP;
/// A word is written so long after it was said. Median of 24 measurements.
const DELAY_MS: i64 = 100;
/// More tokens than this for 80 ms are nonsense.
const MAX_TOKENS: usize = 10;

pub struct Nemotron {
    encoder: Session,
    decoder: Session,
    joiner: Session,
    mel: LogMel,
    pieces: Vec<Piece>,
}

/// Meaning of a token.
enum Piece {
    /// With the space before it.
    Text(String),
    /// LINGUA code of the language of the last words.
    Language(&'static str),
    Nothing,
}

/// What the model remembers of the sound so far.
pub struct Memory {
    language: i64,
    /// Sound for the next steps.
    sound: Vec<f32>,
    /// Samples that were heard so far.
    heard: usize,
    /// Vectors of the encoder so far.
    vectors: usize,
    /// Inner values of all layers for the last 56 vectors, and of their convolutions.
    layers: DynValue,
    convolutions: DynValue,
    length: DynValue,
    /// State of the decoder after the last token, and what it tells the joiner.
    states: [DynValue; 2],
    word: DynValue,
}

impl Memory {
    /// Length of everything that was heard.
    pub fn now_ms(&self) -> i64 {
        (self.heard * 1_000 / SPEECH_RATE as usize) as i64
    }
}

/// Something new in the text.
#[derive(Debug, Clone, PartialEq)]
pub enum Written {
    /// `at_ms` is on the clock of [`Memory::now_ms`].
    Text {
        text: String,
        at_ms: i64,
    },
    Language(&'static str),
}

pub fn supports(language: &str) -> bool {
    LANGUAGES.iter().any(|(code, _)| *code == language)
}

fn zeros(shape: &[usize]) -> Result<DynValue> {
    Ok(Tensor::from_array((shape.to_vec(), vec![0f32; shape.iter().product()]))?.into_dyn())
}

impl Nemotron {
    /// `folder` holds the downloaded files. They must be the right ones to the last byte, because
    /// [`ENCODER`] knows the places of the weights.
    pub fn load(folder: &Path, threads: usize) -> Result<Self> {
        let list = std::fs::read_to_string(folder.join(TOKENS)).map_err(failed)?;
        let pieces = list.lines().filter_map(|line| Some(piece(line.rsplit_once(' ')?.0))).collect();
        let folder_name = folder.to_str().ok_or_else(|| failed("the folder name is not valid Unicode"))?;
        let encoder =
            Graph::new(threads).urgent().with("session.model_external_initializers_file_folder_path", folder_name);
        let small = Graph::new(1);
        Ok(Self {
            encoder: encoder.open_bytes(ENCODER)?,
            decoder: small.open(&folder.join(DECODER))?,
            joiner: small.open(&folder.join(JOINER))?,
            mel: LogMel::new(BANDS),
            pieces,
        })
    }

    /// A memory of nothing. `language` is one of [`LANGUAGES`], `None` lets the model find out.
    pub fn start(&mut self, language: Option<&str>) -> Result<Memory> {
        let number = |code: &str| LANGUAGES.iter().find(|(known, _)| *known == code).map(|(_, number)| *number);
        let blank = self.pieces.len() as i32 - 1;
        let (word, states) = decode(&mut self.decoder, blank, &[zeros(&[2, 1, 640])?, zeros(&[2, 1, 640])?])?;
        Ok(Memory {
            language: language.and_then(number).unwrap_or(ANY_LANGUAGE),
            sound: vec![0.0; MARGIN + LEAD],
            heard: 0,
            vectors: 0,
            layers: zeros(&[1, 24, 56, 2_048])?,
            convolutions: zeros(&[1, 24, 1_024, 8])?,
            length: Tensor::from_array(([1], vec![0i64]))?.into_dyn(),
            states,
            word,
        })
    }

    /// Takes the next sound, and works whenever there is enough for a step.
    pub fn hear(&mut self, memory: &mut Memory, samples: &[f32], written: &mut Vec<Written>) -> Result<()> {
        memory.sound.extend_from_slice(samples);
        memory.heard += samples.len();
        while memory.sound.len() >= NEEDED {
            self.step(memory, written)?;
            memory.sound.drain(..STEP);
        }
        Ok(())
    }

    /// Writes the last words, which the model holds back until it knows what follows them.
    pub fn finish(&mut self, memory: &mut Memory, written: &mut Vec<Written>) -> Result<()> {
        // Silence until the end of the step, and one step more.
        let open = (memory.sound.len() - MARGIN) % STEP;
        self.hear(memory, &vec![0.0; (STEP - open) % STEP + STEP], written)
    }

    fn step(&mut self, memory: &mut Memory, written: &mut Vec<Written>) -> Result<()> {
        let features = self.mel.energies(&memory.sound[..NEEDED], MARGIN / HOP, FRAMES);
        let mut encoded = self.encoder.run(ort::inputs![
            "audio_signal" => Tensor::from_array(([1, BANDS, FRAMES], features))?,
            "length" => Tensor::from_array(([1], vec![FRAMES as i64]))?,
            "cache_last_channel" => memory.layers.view(),
            "cache_last_time" => memory.convolutions.view(),
            "cache_last_channel_len" => memory.length.view(),
            "prompt_index" => Tensor::from_array(([1], vec![memory.language]))?,
        ])?;
        let mut take = |name| encoded.remove(name).ok_or_else(|| failed("the encoder returned too little"));
        let vectors = take("outputs")?;
        memory.layers = take("cache_last_channel_next")?;
        memory.convolutions = take("cache_last_time_next")?;
        memory.length = take("cache_last_channel_next_len")?;

        let (shape, vectors) = vectors.try_extract_tensor::<f32>()?;
        let (size, count) = (shape[1] as usize, shape[2] as usize);
        for at in 0..count {
            let vector: Vec<f32> = vectors.iter().skip(at).step_by(count).copied().collect();
            let vector = Tensor::from_array(([1, size, 1], vector))?;
            for _ in 0..MAX_TOKENS {
                let joined = self.joiner.run(ort::inputs![vector.view(), memory.word.view()])?;
                let token = largest(joined[0].try_extract_tensor::<f32>()?.1);
                // The last token is the blank.
                let Some(piece) = self.pieces.get(token).filter(|_| token + 1 < self.pieces.len()) else { break };
                match piece {
                    Piece::Text(text) => {
                        written.push(Written::Text { text: text.clone(), at_ms: moment(memory.vectors) })
                    }
                    Piece::Language(code) => written.push(Written::Language(code)),
                    Piece::Nothing => {}
                }
                (memory.word, memory.states) = decode(&mut self.decoder, token as i32, &memory.states)?;
            }
            memory.vectors += 1;
        }
        Ok(())
    }
}

/// What the decoder tells the joiner after this token, and its new state.
fn decode(decoder: &mut Session, token: i32, states: &[DynValue; 2]) -> Result<(DynValue, [DynValue; 2])> {
    let token = [token];
    let mut out = decoder.run(ort::inputs![
        "targets" => TensorRef::from_array_view(([1, 1], &token[..]))?,
        "target_length" => TensorRef::from_array_view(([1], &[1i32][..]))?,
        "states.1" => states[0].view(),
        "onnx::Slice_3" => states[1].view(),
    ])?;
    let mut take = |name| out.remove(name).ok_or_else(|| failed("the decoder returned too little"));
    Ok((take("outputs")?, [take("states")?, take("162")?]))
}

/// When the words behind a vector were said, on the clock of [`Memory::now_ms`].
fn moment(vector: usize) -> i64 {
    let sample = (vector * VECTOR) as i64 - LEAD as i64;
    sample * 1_000 / i64::from(SPEECH_RATE) - DELAY_MS
}

/// `▁` stands for a space, `<vi-VN>` for a language.
fn piece(token: &str) -> Piece {
    let Some(mark) = token.strip_prefix('<').and_then(|t| t.strip_suffix('>')).filter(|t| !t.is_empty()) else {
        return Piece::Text(token.replace('▁', " "));
    };
    match mark.split_once('-').and_then(|(code, _)| normalize_language(code)) {
        Some(language) => Piece::Language(language),
        None => Piece::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::find_language;

    #[test]
    fn tokens_are_words_or_marks() {
        let text = |token: &str| match piece(token) {
            Piece::Text(text) => text,
            Piece::Language(code) => format!("language {code}"),
            Piece::Nothing => "nothing".into(),
        };
        assert_eq!(["▁xin", "ch", "<", "3"].map(text), [" xin", "ch", "<", "3"]);
        assert_eq!(["<vi-VN>", "<zh-CN>", "<nb-NO>"].map(text), ["language vi", "language zh-Hans", "language no"]);
        assert_eq!(["<unk>", "<blk>", "<>"].map(text), ["nothing", "nothing", "<>"]);
    }

    #[test]
    fn languages_are_known_and_unique() {
        assert!(LANGUAGES.iter().all(|(code, _)| find_language(code).is_some_and(|l| l.code == *code)));
        let promised = crate::catalog::find(super::super::LiveModel::ID).unwrap().languages;
        assert!(LANGUAGES.iter().map(|(code, _)| code).eq(promised), "the user is promised something else");
        for names in [|l: &(&str, i64)| l.0.to_owned(), |l: &(&str, i64)| l.1.to_string()] {
            let all: std::collections::HashSet<_> = LANGUAGES.iter().map(names).collect();
            assert_eq!(all.len(), LANGUAGES.len());
        }
    }

    #[test]
    fn a_word_belongs_to_the_moment_before_its_vector() {
        // The first two vectors stand for the silence in front of everything.
        assert_eq!((moment(2), moment(7)), (-100, 300));
    }
}
