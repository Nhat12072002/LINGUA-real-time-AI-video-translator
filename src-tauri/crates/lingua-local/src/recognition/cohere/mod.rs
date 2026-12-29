//! Cohere Transcribe 2 Nano: a fast recogniser for 14 languages.
//!
//! The model consists of two graphs. The encoder turns features into keys and
//! values for the decoder, which then writes the text token by token.

mod graph;
mod writer;

use crate::mel::LogMel;
use crate::onnx::{Graph, Result, failed};
use lingua_audio::dsp::SPEECH_RATE;
use lingua_providers::{Recognition, Said};
use lingua_types::LanguageGuess;
use ort::session::{NoSelectedOutputs, RunOptions, Session};
use ort::value::Tensor;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use tokio_util::sync::{CancellationToken, DropGuard};
use writer::{Writer, join};

/// Languages of the model, as LINGUA codes and as the model names them.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("ar", "ar"),
    ("de", "de"),
    ("el", "el"),
    ("en", "en"),
    ("es", "es"),
    ("fr", "fr"),
    ("it", "it"),
    ("ja", "ja"),
    ("ko", "ko"),
    ("nl", "nl"),
    ("pl", "pl"),
    ("pt", "pt"),
    ("vi", "vi"),
    ("zh-Hans", "zh"),
    ("zh-Hant", "zh"),
];

const BANDS: usize = 128;
const LAYERS: usize = 4;
const HEADS: usize = 4;
const HEAD_SIZE: usize = 128;
/// Places in the cache of the decoder, as the file declares them. The prompt and the text go into it.
const MAX_TOKENS: usize = 1024;
/// In Russian and its relatives the model hears Polish and is almost sure of it. Of real Polish it is surer.
const POLISH: &str = "pl";
const SURE_OF_POLISH: f32 = 0.9995;
/// What such a guess is worth. Nobody relies on so little.
const DOUBTFUL: f32 = 0.5;
/// No token has more characters, except for the marks that never stand in a text.
const LONGEST_TOKEN: usize = 16;

pub struct Cohere {
    encoder: Session,
    decoder: Session,
    /// Whether the decoder is the one that LINGUA knows, see `graph.rs`. Then it takes a cache that is
    /// only as long as the line needs it, and it can check a draft without changing its mind.
    is_adapted: bool,
    mel: LogMel,
    tokens: Vec<String>,
    ids: HashMap<String, i64>,
    last: Last,
}

/// What was written last.
#[derive(Default)]
struct Last {
    /// The first second of the sound.
    beginning: Vec<f32>,
    tokens: Vec<i64>,
}

impl Last {
    /// The last text, if `samples` are the same line. A line that is still being spoken comes again
    /// and again, each time a little longer, and most of its text stays the same.
    fn draft(&self, samples: &[f32]) -> Vec<i64> {
        let is_same_line = !self.beginning.is_empty() && samples.starts_with(&self.beginning);
        if is_same_line { self.tokens.clone() } else { vec![] }
    }
}

impl Cohere {
    pub fn load(dir: &Path, graph: &Graph) -> Result<Self> {
        let list = std::fs::read_to_string(dir.join("tokens.txt")).map_err(failed)?;
        let mut tokens = vec![];
        let mut ids = HashMap::new();
        for line in list.lines() {
            let Some((token, id)) = line.rsplit_once(' ') else { continue };
            let id: usize = id.parse().map_err(failed)?;
            if tokens.len() <= id {
                tokens.resize(id + 1, String::new());
            }
            tokens[id] = token.to_owned();
            ids.insert(token.to_owned(), id as i64);
        }
        // The decoder comes first, because the bytes of its file are only needed until it is open.
        let (decoder, is_adapted) = open_decoder(&dir.join("cohere-decoder.int8.onnx"), graph)?;
        let encoder = graph.open(&dir.join("cohere-encoder.int8.onnx"))?;
        Ok(Self { encoder, decoder, is_adapted, mel: LogMel::new(BANDS), tokens, ids, last: Last::default() })
    }

    fn id(&self, token: &str) -> Result<i64> {
        self.ids.get(token).copied().ok_or_else(|| failed(format!("the token {token} is missing")))
    }

    /// Transcribes 16 kHz audio of up to 35 seconds, `before` included. `language` is the name the model
    /// uses, `None` lets it decide and report what it hears. `draft` are words that somebody else has written
    /// for this sound. `stop` ends the work, and the result is worthless then.
    ///
    /// The model listens to the line `before` as well, whose words it knows, and writes on behind them.
    /// With nonstop speech, cut into lines of about four seconds, it then heard 6.1 % of the words wrong in
    /// Vietnamese instead of 8.1 %, and 6.1 % in English instead of 6.9 %. Only the text of the line before,
    /// without its sound, changed nothing.
    pub fn transcribe(
        &mut self,
        samples: &[f32],
        language: Option<&str>,
        draft: Option<&str>,
        before: Option<&Said>,
        stop: &CancellationToken,
    ) -> Result<Recognition> {
        // Without words the line before was only noise.
        let before = before.map(|said| (&said.samples, without_end(&said.text))).filter(|(_, text)| !text.is_empty());
        let both = before.map(|(sound, _)| [&sound[..], samples].concat());
        let Some(features) = self.mel.compute(both.as_deref().unwrap_or(samples)) else {
            return Ok(Recognition::default());
        };
        let mut heard = None;
        let is_known = language.is_some();
        // "clean" leaves out filler words and false starts, which suits subtitles.
        let language = format!("<|{}|>", language.unwrap_or("unklang"));
        let mut prompt = ["▁", "<|startofcontext|>", "<|startoftranscript|>", "<|pnc|>", "<|clean|>", &language]
            .iter()
            .map(|t| self.id(t))
            .collect::<Result<Vec<_>>>()?;
        let end = self.id("<|endoftext|>")?;
        // The name of the language is the last token of the prompt.
        let before_language = prompt.len() - 2;
        if let Some((_, text)) = before {
            prompt.extend(to_tokens(&self.ids, text, MAX_TOKENS / 2));
        }
        // Nobody says more than 12 tokens per second.
        let budget = (samples.len() * 12 / SPEECH_RATE as usize).max(32).min(MAX_TOKENS - prompt.len());

        let mel = Tensor::from_array(([1, features.bands, features.frames], features.values))?;
        let (options, _watch) = stoppable(stop)?;
        let encoded = self.encoder.run_with_options(ort::inputs!["mel" => mel], &*options);
        if stop.is_cancelled() {
            return Ok(Recognition::default());
        }
        let mut encoded = encoded?;
        let missing = || failed("the encoder returned nothing");
        let cross_k = encoded.remove("n_layer_cross_k").ok_or_else(missing)?;
        let cross_v = encoded.remove("n_layer_cross_v").ok_or_else(missing)?;
        drop(encoded);

        // The model's own words about the same line are the better draft, but others may have more of them.
        let (places, draft) = if self.is_adapted {
            let other = draft.map_or(vec![], |text| to_tokens(&self.ids, text, budget));
            (prompt.len() + budget, join(self.last.draft(samples), &other))
        } else {
            (MAX_TOKENS, vec![])
        };
        let shape = [LAYERS, 1, HEADS, places, HEAD_SIZE];
        let empty = || Tensor::from_array((shape, vec![0f32; shape.iter().product()]));
        let (mut keys, mut values) = (empty()?.into_dyn(), empty()?.into_dyn());
        let mut writer = Writer::new(prompt, end, budget, draft);
        while let Some((mut tokens, known)) = writer.to_read()
            && !stop.is_cancelled()
        {
            // ONNX Runtime multiplies in another order when there is only one token, and then the last
            // digits of the scores are other ones. With two or more they are always the same.
            if self.is_adapted && tokens.len() == 1 {
                tokens.push(end);
            }
            let read = tokens.len();
            let inputs = ort::inputs![
                "tokens" => Tensor::from_array(([1, read], tokens))?,
                "in_n_layer_self_k_cache" => keys,
                "in_n_layer_self_v_cache" => values,
                "n_layer_cross_k" => cross_k.view(),
                "n_layer_cross_v" => cross_v.view(),
                "offset" => Tensor::from_array(((), vec![known as i64]))?,
            ];
            let mut out = match self.decoder.run_with_options(inputs, &*options) {
                // What is written so far is still a good draft for the next time.
                Err(_) if stop.is_cancelled() => break,
                out => out?,
            };
            {
                let (_, scores) = out["logits"].try_extract_tensor::<f32>()?;
                if scores.len() != read * self.tokens.len() {
                    return Err(failed("the decoder and the list of tokens do not belong together"));
                }
                let mut scores = scores.chunks_exact(self.tokens.len());
                if known == 0 && !is_known {
                    heard = scores.clone().nth(before_language).and_then(|scores| heard_language(scores, &self.ids));
                }
                writer.take(&mut scores);
            }
            // Behind a wrong guess the cache holds entries that do not belong to the text. The next
            // run writes over them.
            let lost = || failed("the decoder lost its cache");
            keys = out.remove("out_n_layer_self_k_cache").ok_or_else(lost)?;
            values = out.remove("out_n_layer_self_v_cache").ok_or_else(lost)?;
        }
        let mut text = to_text(writer.text().iter().filter_map(|id| self.tokens.get(*id as usize)).map(String::as_str));
        if before.is_some() {
            // The sign that ends the line before belongs to that line.
            text = text.trim_start_matches(|c: char| MARKS.contains(&c) || c.is_whitespace()).to_owned();
        }
        let beginning = samples[..samples.len().min(SPEECH_RATE as usize)].to_vec();
        self.last = Last { beginning, tokens: writer.into_draft() };
        Ok(Recognition { language: heard.filter(|_| !text.is_empty()), text, ..Default::default() })
    }
}

/// Options for runs of a graph that end at once when `stop` is given, even in the middle of a run. A
/// small task waits for the signal until the guard is dropped.
fn stoppable(stop: &CancellationToken) -> Result<(Arc<RunOptions<NoSelectedOutputs>>, DropGuard)> {
    let options = Arc::new(RunOptions::new()?);
    let over = CancellationToken::new();
    let watch = {
        let (stop, over, options) = (stop.clone(), over.clone(), options.clone());
        async move {
            tokio::select! {
                () = over.cancelled() => {}
                () = stop.cancelled() => {
                    if let Err(error) = options.terminate() {
                        tracing::warn!(%error, "a run of the recogniser could not be stopped");
                    }
                }
            }
        }
    };
    tokio::spawn(watch);
    Ok((options, over.drop_guard()))
}

/// Opens the decoder and tells whether it could be adapted.
fn open_decoder(path: &Path, graph: &Graph) -> Result<(Session, bool)> {
    let mut file = std::fs::File::open(path).map_err(failed)?;
    let length = file.metadata().map_err(failed)?.len() as usize;
    // Room for what is added, so that 200 MB are not copied for it.
    let mut bytes = Vec::with_capacity(length + graph::EXTRA);
    file.read_to_end(&mut bytes).map_err(failed)?;
    let is_adapted = graph::adapt(&mut bytes);
    if !is_adapted {
        tracing::warn!("the decoder of Cohere is not the known one, so it runs unchanged and is slower");
    }
    Ok((graph.open_bytes(&bytes)?, is_adapted))
}

/// Cuts a text into at most `most` tokens, the longest known one again and again. The model itself
/// often cuts in the same way.
fn to_tokens(ids: &HashMap<String, i64>, text: &str, most: usize) -> Vec<i64> {
    let mut tokens = vec![];
    for word in text.split_whitespace() {
        let word = format!("▁{word}");
        let mut rest = &word[..];
        while let Some(first) = rest.chars().next() {
            if tokens.len() >= most {
                return tokens;
            }
            let ends = rest.char_indices().map(|(start, c)| start + c.len_utf8()).take(LONGEST_TOKEN);
            let known = ends.filter_map(|end| Some((*ids.get(&rest[..end])?, end))).last();
            let length = match known {
                Some((id, end)) => {
                    tokens.push(id);
                    end
                }
                // A rare character has a token for each of its bytes.
                None => {
                    let bytes = rest[..first.len_utf8()].bytes();
                    tokens.extend(bytes.filter_map(|byte| ids.get(&format!("<0x{byte:02X}>"))));
                    first.len_utf8()
                }
            };
            rest = &rest[length..];
        }
    }
    tokens
}

/// The signs that the model writes behind words.
const MARKS: [char; 11] = ['.', ',', '?', '!', '…', '。', '、', '，', '？', '！', '؟'];

/// The text without the sign at its end. The model puts one behind nearly every line, also in the middle
/// of a sentence.
fn without_end(text: &str) -> &str {
    text.trim_end_matches(|c: char| MARKS.contains(&c) || c.is_whitespace())
}

/// Joins tokens. `▁` stands for a space, `<0xE4>` for one byte of a character
/// that has no token of its own, and `<|…|>` is never part of the text.
fn to_text<'a>(tokens: impl Iterator<Item = &'a str>) -> String {
    let mut bytes = vec![];
    for token in tokens {
        if token.starts_with("<|") && token.ends_with("|>") {
            continue;
        }
        match token.strip_prefix("<0x").and_then(|t| t.strip_suffix('>')).map(|t| u8::from_str_radix(t, 16)) {
            Some(Ok(byte)) => bytes.push(byte),
            _ => bytes.extend_from_slice(token.replace('▁', " ").as_bytes()),
        }
    }
    String::from_utf8_lossy(&bytes).trim().to_owned()
}

/// The language that is spoken. The model has learned to write the whole prompt, so what it expects in
/// the place of the language says which one it hears. This costs nothing. Of 112 recordings in all its
/// languages, one to three seconds long, it was sure of 99, and wrong about 3 of these. Each of the 3
/// lasted one second.
fn heard_language(scores: &[f32], ids: &HashMap<String, i64>) -> Option<LanguageGuess> {
    // Both kinds of Chinese are one language here. The signs of the text tell them apart.
    let names = LANGUAGES.iter().filter(|(code, _)| *code != "zh-Hant");
    let known =
        names.filter_map(|(code, name)| Some((*code, *scores.get(*ids.get(&format!("<|{name}|>"))? as usize)?)));
    let known: Vec<(&str, f32)> = known.collect();
    let (code, best) = known.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let all: f32 = known.iter().map(|(_, score)| (score - best).exp()).sum();
    let share = 1.0 / all;
    let confidence = if code == POLISH && share < SURE_OF_POLISH { share.min(DOUBTFUL) } else { share };
    Some(LanguageGuess { code: code.to_owned(), confidence: Some(confidence) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_becomes_tokens() {
        let known = ["▁", "▁Xin", "▁X", "in", "▁ch", "ào", "ch", ",", "好", "<0xE4>", "<0xBD>", "<0xA0>"];
        let ids: HashMap<_, _> = known.iter().zip(0..).map(|(token, id)| (token.to_string(), id)).collect();
        let cut = |text: &str, most: usize| -> Vec<_> {
            to_tokens(&ids, text, most).iter().map(|id| known[*id as usize]).collect()
        };
        assert_eq!(cut(" Xin  chào,\nXin", 99), ["▁Xin", "▁ch", "ào", ",", "▁Xin"]);
        assert_eq!(cut("你好", 99), ["▁", "<0xE4>", "<0xBD>", "<0xA0>", "好"]);
        assert_eq!(cut("Xin chào", 2), ["▁Xin", "▁ch"]);
        // Nothing is known about "z".
        assert_eq!(cut("Xinzin", 99), ["▁Xin", "in"]);
        assert!(cut(" ", 99).is_empty());
    }

    #[test]
    fn russian_is_not_taken_for_polish() {
        let ids: HashMap<_, _> = LANGUAGES.iter().zip(0..).map(|((_, name), id)| (format!("<|{name}|>"), id)).collect();
        // So far the best language is ahead of all others.
        let guess = |language: &str, lead: f32| {
            let mut scores = vec![0.0; LANGUAGES.len()];
            scores[ids[&format!("<|{language}|>")] as usize] = lead;
            heard_language(&scores, &ids).unwrap()
        };
        let (russian, polish) = (guess("pl", 9.0), guess("pl", 12.0));
        assert_eq!((russian.code.as_str(), polish.code.as_str()), ("pl", "pl"));
        assert!(!russian.is_certain() && polish.is_certain());
        assert!(guess("vi", 9.0).is_certain());
        assert!(guess("pl", 0.1).confidence.unwrap() < 0.1);
    }

    #[test]
    fn a_line_goes_on_without_the_sign_at_the_end_of_the_one_before() {
        assert_eq!(without_end("Và bộ lạc cổ xưa. "), "Và bộ lạc cổ xưa");
        assert_eq!(without_end("What?!"), "What");
        assert_eq!(without_end("3.5"), "3.5");
        assert_eq!(without_end(" ... "), "");
    }

    #[test]
    fn tokens_become_text() {
        let text = |t: &[&str]| to_text(t.iter().copied());
        assert_eq!(text(&["▁Xin", "▁ch", "ào", ",", "▁bạn"]), "Xin chào, bạn");
        assert_eq!(text(&["<0xE4>", "<0xBD>", "<0xA0>", "好", "<|endoftext|>"]), "你好");
        assert_eq!(text(&["▁a", "<0xE4>"]), "a\u{fffd}");
        assert_eq!(text(&[]), "");
    }
}
