//! Cohere Transcribe 2 Nano: a fast recogniser for 14 languages.
//!
//! The model consists of two graphs. The encoder turns features into keys and
//! values for the decoder, which then writes the text token by token.

mod graph;
mod writer;

use crate::mel::LogMel;
use crate::onnx::{Graph, Result, failed};
use lingua_audio::dsp::SPEECH_RATE;
use ort::session::Session;
use ort::value::Tensor;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use writer::Writer;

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

    /// Transcribes 16 kHz audio of up to 35 seconds. `language` is the name the model uses,
    /// `None` lets it decide. `stop` is asked before every run of the decoder.
    pub fn transcribe(&mut self, samples: &[f32], language: Option<&str>, stop: &dyn Fn() -> bool) -> Result<String> {
        let Some(features) = self.mel.compute(samples) else { return Ok(String::new()) };
        // "clean" leaves out filler words and false starts, which suits subtitles.
        let language = format!("<|{}|>", language.unwrap_or("unklang"));
        let prompt = ["▁", "<|startofcontext|>", "<|startoftranscript|>", "<|pnc|>", "<|clean|>", &language]
            .iter()
            .map(|t| self.id(t))
            .collect::<Result<Vec<_>>>()?;
        let end = self.id("<|endoftext|>")?;
        // Nobody says more than 12 tokens per second.
        let budget = (features.frames * 12 / 100).max(32).min(MAX_TOKENS - prompt.len());

        let mel = Tensor::from_array(([1, features.bands, features.frames], features.values))?;
        let mut encoded = self.encoder.run(ort::inputs!["mel" => mel])?;
        let missing = || failed("the encoder returned nothing");
        let cross_k = encoded.remove("n_layer_cross_k").ok_or_else(missing)?;
        let cross_v = encoded.remove("n_layer_cross_v").ok_or_else(missing)?;
        drop(encoded);

        let (places, draft) =
            if self.is_adapted { (prompt.len() + budget, self.last.draft(samples)) } else { (MAX_TOKENS, vec![]) };
        let shape = [LAYERS, 1, HEADS, places, HEAD_SIZE];
        let empty = || Tensor::from_array((shape, vec![0f32; shape.iter().product()]));
        let (mut keys, mut values) = (empty()?.into_dyn(), empty()?.into_dyn());
        let mut writer = Writer::new(prompt, end, budget, draft);
        while let Some((tokens, known)) = writer.to_read()
            && !stop()
        {
            let read = tokens.len();
            let mut out = self.decoder.run(ort::inputs![
                "tokens" => Tensor::from_array(([1, read], tokens))?,
                "in_n_layer_self_k_cache" => keys,
                "in_n_layer_self_v_cache" => values,
                "n_layer_cross_k" => cross_k.view(),
                "n_layer_cross_v" => cross_v.view(),
                "offset" => Tensor::from_array(((), vec![known as i64]))?,
            ])?;
            {
                let (_, scores) = out["logits"].try_extract_tensor::<f32>()?;
                if scores.len() != read * self.tokens.len() {
                    return Err(failed("the decoder and the list of tokens do not belong together"));
                }
                writer.take(scores.chunks_exact(self.tokens.len()));
            }
            // Behind a wrong guess the cache holds entries that do not belong to the text. The next
            // run writes over them.
            let lost = || failed("the decoder lost its cache");
            keys = out.remove("out_n_layer_self_k_cache").ok_or_else(lost)?;
            values = out.remove("out_n_layer_self_v_cache").ok_or_else(lost)?;
        }
        let text = to_text(writer.text().iter().filter_map(|id| self.tokens.get(*id as usize)).map(String::as_str));
        let beginning = samples[..samples.len().min(SPEECH_RATE as usize)].to_vec();
        self.last = Last { beginning, tokens: writer.into_draft() };
        Ok(text)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_become_text() {
        let text = |t: &[&str]| to_text(t.iter().copied());
        assert_eq!(text(&["▁Xin", "▁ch", "ào", ",", "▁bạn"]), "Xin chào, bạn");
        assert_eq!(text(&["<0xE4>", "<0xBD>", "<0xA0>", "好", "<|endoftext|>"]), "你好");
        assert_eq!(text(&["▁a", "<0xE4>"]), "a\u{fffd}");
        assert_eq!(text(&[]), "");
    }
}
