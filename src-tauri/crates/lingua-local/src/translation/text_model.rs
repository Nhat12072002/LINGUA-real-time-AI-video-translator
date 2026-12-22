//! Text generation with a language model that was exported for ONNX Runtime.
//!
//! The model remembers what it has read in a cache. Reading costs time for every
//! token, so the cache is kept between calls and only edited where needed.

use crate::onnx::{Failure, Graph, Result, failed, largest};
use ort::session::Session;
use ort::value::{DynValue, Tensor};
use std::ops::Range;
use std::path::Path;

/// Shape of the model, as fixed by its export.
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    pub layers: usize,
    pub heads: usize,
    pub head_size: usize,
}

pub struct TextModel {
    session: Session,
    shape: Shape,
    /// Keys and values of every layer, each `[1, heads, length, head_size]`.
    cache: Vec<DynValue>,
    length: usize,
    /// Position of the next token. It is ahead of `length` once something was
    /// forgotten: the model looks at distances, so a gap is just a longer pause.
    position: usize,
}

impl TextModel {
    pub fn load(file: &Path, graph: &Graph, shape: Shape) -> Result<Self> {
        let mut model = Self { session: graph.open(file)?, shape, cache: vec![], length: 0, position: 0 };
        model.clear()?;
        Ok(model)
    }

    /// Forgets everything.
    pub fn clear(&mut self) -> Result<()> {
        let empty = [1, self.shape.heads, 0, self.shape.head_size];
        self.cache = (0..self.shape.layers * 2)
            .map(|_| Ok(Tensor::<f32>::new(self.session.allocator(), empty)?.into_dyn()))
            .collect::<Result<_>>()?;
        (self.length, self.position) = (0, 0);
        Ok(())
    }

    /// Number of tokens in the cache.
    pub fn length(&self) -> usize {
        self.length
    }

    pub fn position(&self) -> usize {
        self.position
    }

    /// Reads tokens and returns the most likely next one. After an error the cache is empty.
    pub fn read(&mut self, tokens: &[i64]) -> Result<i64> {
        let outcome = self.run(tokens);
        if outcome.is_err() {
            // The old cache was moved into the failed run.
            self.clear()?;
        }
        outcome
    }

    fn run(&mut self, tokens: &[i64]) -> Result<i64> {
        let (new, total) = (tokens.len(), self.length + tokens.len());
        let positions: Vec<i64> = (self.position..self.position + new).map(|p| p as i64).collect();
        let mut inputs: Vec<(String, DynValue)> = vec![
            ("input_ids".into(), Tensor::from_array(([1, new], tokens.to_vec()))?.into_dyn()),
            ("attention_mask".into(), Tensor::from_array(([1, total], vec![1i64; total]))?.into_dyn()),
            ("position_ids".into(), Tensor::from_array(([1, new], positions))?.into_dyn()),
        ];
        let part = |i: usize| if i.is_multiple_of(2) { "key" } else { "value" };
        let count = self.cache.len();
        inputs.extend(
            self.cache.drain(..).enumerate().map(|(i, v)| (format!("past_key_values.{}.{}", i / 2, part(i)), v)),
        );
        let mut outputs = self.session.run(inputs)?;
        let next = {
            let (shape, logits) = outputs["logits"].try_extract_tensor::<f32>()?;
            let vocabulary = shape.last().map_or(0, |v| *v as usize);
            largest(&logits[logits.len() - vocabulary..]) as i64
        };
        self.cache = (0..count)
            .map(|i| outputs.remove(format!("present.{}.{}", i / 2, part(i))))
            .collect::<Option<_>>()
            .ok_or_else(|| failed("the model did not return its cache"))?;
        self.length = total;
        self.position += new;
        Ok(next)
    }

    /// Removes tokens from the cache. The tokens after them keep their positions.
    pub fn forget(&mut self, range: Range<usize>) -> Result<()> {
        let range = range.start.min(self.length)..range.end.min(self.length);
        if range.is_empty() {
            return Ok(());
        }
        let (length, size) = (self.length, self.shape.head_size);
        let kept = length - range.len();
        for value in &mut self.cache {
            let (_, old) = value.try_extract_tensor::<f32>()?;
            let new = without(old, length * size, range.start * size..range.end * size);
            *value = Tensor::from_array(([1, self.shape.heads, kept, size], new))?.into_dyn();
        }
        if range.end == length {
            self.position -= range.len();
        }
        self.length = kept;
        Ok(())
    }
}

/// Cuts the same range out of every row.
fn without(values: &[f32], row: usize, cut: Range<usize>) -> Vec<f32> {
    let mut kept = Vec::with_capacity(values.len() / row.max(1) * (row - cut.len()));
    for row in values.chunks_exact(row) {
        kept.extend_from_slice(&row[..cut.start]);
        kept.extend_from_slice(&row[cut.end..]);
    }
    kept
}

impl From<tokenizers::Error> for Failure {
    fn from(error: tokenizers::Error) -> Self {
        failed(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_cut_out_of_every_row() {
        let values = [0.0, 1.0, 2.0, 3.0, 10.0, 11.0, 12.0, 13.0];
        assert_eq!(without(&values, 4, 1..3), [0.0, 3.0, 10.0, 13.0]);
        assert_eq!(without(&values, 4, 0..4), [0.0f32; 0]);
        assert_eq!(without(&values, 4, 2..2), values);
    }
}
