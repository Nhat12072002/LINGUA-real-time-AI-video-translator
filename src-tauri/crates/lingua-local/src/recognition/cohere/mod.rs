//! Cohere Transcribe 2 Nano: a fast recogniser for 14 languages.
//!
//! The model consists of two graphs. The encoder turns features into keys and
//! values for the decoder, which then writes the text token by token.

mod graph;

use crate::mel::LogMel;
use crate::onnx::{Graph, Result, failed};
use ort::session::Session;
use ort::value::Tensor;
use std::collections::HashMap;
use std::path::Path;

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
    /// Whether the decoder takes a cache that is only as long as the line needs it.
    short_cache: bool,
    mel: LogMel,
    tokens: Vec<String>,
    ids: HashMap<String, i64>,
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
        let (decoder, short_cache) = open_decoder(&dir.join("cohere-decoder.int8.onnx"), graph)?;
        let encoder = graph.open(&dir.join("cohere-encoder.int8.onnx"))?;
        Ok(Self { encoder, decoder, short_cache, mel: LogMel::new(BANDS), tokens, ids })
    }

    fn id(&self, token: &str) -> Result<i64> {
        self.ids.get(token).copied().ok_or_else(|| failed(format!("the token {token} is missing")))
    }

    /// Transcribes 16 kHz audio of up to 35 seconds. `language` is the name the model uses,
    /// `None` lets it decide. `stop` is asked before every token.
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

        let places = if self.short_cache { prompt.len() + budget } else { MAX_TOKENS };
        let shape = [LAYERS, 1, HEADS, places, HEAD_SIZE];
        let empty = || Tensor::from_array((shape, vec![0f32; shape.iter().product()]));
        let (mut keys, mut values) = (empty()?.into_dyn(), empty()?.into_dyn());
        let (mut input, mut offset, mut written) = (prompt, 0usize, vec![]);
        while written.len() < budget && !stop() {
            let length = input.len();
            let mut out = self.decoder.run(ort::inputs![
                "tokens" => Tensor::from_array(([1, length], input))?,
                "in_n_layer_self_k_cache" => keys,
                "in_n_layer_self_v_cache" => values,
                "n_layer_cross_k" => cross_k.view(),
                "n_layer_cross_v" => cross_v.view(),
                "offset" => Tensor::from_array(((), vec![offset as i64]))?,
            ])?;
            offset += length;
            let next = {
                let (_, logits) = out["logits"].try_extract_tensor::<f32>()?;
                crate::onnx::largest(&logits[logits.len() - self.tokens.len()..]) as i64
            };
            if next == end {
                break;
            }
            let lost = || failed("the decoder lost its cache");
            keys = out.remove("out_n_layer_self_k_cache").ok_or_else(lost)?;
            values = out.remove("out_n_layer_self_v_cache").ok_or_else(lost)?;
            written.push(next as usize);
            input = vec![next];
        }
        Ok(to_text(written.iter().filter_map(|id| self.tokens.get(*id)).map(String::as_str)))
    }
}

/// Opens the decoder and tells whether its cache may have any length.
fn open_decoder(file: &Path, graph: &Graph) -> Result<(Session, bool)> {
    let mut bytes = std::fs::read(file).map_err(failed)?;
    let short_cache = graph::free_cache_length(&mut bytes);
    if !short_cache {
        tracing::warn!("the decoder of Cohere is not the known one, so it keeps its long cache and is slower");
    }
    Ok((graph.open_bytes(&bytes)?, short_cache))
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
