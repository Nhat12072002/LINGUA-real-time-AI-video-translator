//! Text generation with a language model that was exported for ONNX Runtime.
//!
//! The model remembers what it has read in a cache. Reading costs time for every
//! token, so the cache is kept between calls and only edited where needed.

use crate::onnx::{Failure, Graph, Result, failed, largest};
use ort::session::{IoBinding, Session};
use ort::value::Tensor;
use std::ops::Range;
use std::path::Path;

/// Tokens that fit into a new cache. Six lines of dialogue have about 300. The cache reserves 134 MB,
/// but it only occupies memory for the tokens that were read.
const ROOM: usize = 1024;

/// Shape of the model, as fixed by its export.
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    pub layers: usize,
    pub heads: usize,
    pub head_size: usize,
}

pub struct TextModel {
    session: Session,
    binding: IoBinding,
    shape: Shape,
    /// Keys and values of every layer, each `[1, heads, room, head_size]`. Every run gets the same
    /// memory as its old cache and as its new one, and then the model only writes the new rows.
    cache: Vec<Tensor<f32>>,
    room: usize,
    /// Position of every token in the cache. There is a gap where something was forgotten: the model
    /// looks at distances, so that is just a longer pause.
    positions: Vec<i64>,
}

impl TextModel {
    pub fn load(file: &Path, graph: &Graph, shape: Shape) -> Result<Self> {
        let session = graph.open(file)?;
        let binding = session.create_binding()?;
        let mut model = Self { session, binding, shape, cache: vec![], room: 0, positions: vec![] };
        model.resize(ROOM)?;
        Ok(model)
    }

    /// Forgets everything.
    pub fn clear(&mut self) {
        self.positions.clear();
    }

    /// Number of tokens in the cache.
    pub fn length(&self) -> usize {
        self.positions.len()
    }

    /// Position of the next token.
    pub fn position(&self) -> i64 {
        self.positions.last().map_or(0, |last| last + 1)
    }

    /// Reads tokens and returns the most likely next one. After an error the cache is as it was.
    pub fn read(&mut self, tokens: &[i64]) -> Result<i64> {
        let (new, total) = (tokens.len(), self.length() + tokens.len());
        if total > self.room {
            self.resize(total.next_multiple_of(ROOM))?;
        }
        let positions: Vec<i64> = (self.position()..).take(new).collect();
        self.binding.bind_input("input_ids", &Tensor::from_array(([1, new], tokens.to_vec()))?)?;
        self.binding.bind_input("position_ids", &Tensor::from_array(([1, new], positions.clone()))?)?;
        // Its length tells the model how much of the cache is in use.
        self.binding.bind_input("attention_mask", &Tensor::from_array(([1, total], vec![1i64; total]))?)?;
        // The binding still has the output of the last run, and that one had another size.
        self.binding.bind_output_to_device("logits", self.session.allocator().memory_info())?;
        let outputs = self.session.run_binding(&self.binding)?;
        let (shape, logits) = outputs["logits"].try_extract_tensor::<f32>()?;
        let vocabulary = shape.last().map_or(0, |v| *v as usize);
        let next = largest(&logits[logits.len() - vocabulary..]);
        self.positions.extend(positions);
        Ok(next as i64)
    }

    /// Removes tokens from the cache. The tokens after them keep their positions.
    pub fn forget(&mut self, range: Range<usize>) -> Result<()> {
        let (size, end) = (self.shape.head_size, self.length());
        for tensor in &mut self.cache {
            let (_, values) = tensor.try_extract_tensor_mut::<f32>()?;
            close_gap(values, self.room * size, range.start * size..range.end * size, end * size);
        }
        self.positions.drain(range);
        Ok(())
    }

    /// Makes a cache for `room` tokens. The ones that were read move into it.
    fn resize(&mut self, room: usize) -> Result<()> {
        let Shape { layers, heads, head_size } = self.shape;
        let mut cache = vec![];
        for _ in 0..layers * 2 {
            cache.push(Tensor::<f32>::new(self.session.allocator(), [1, heads, room, head_size])?);
        }
        let used = self.length() * head_size;
        for (old, new) in self.cache.iter().zip(&mut cache) {
            let ((_, old), (_, new)) = (old.try_extract_tensor::<f32>()?, new.try_extract_tensor_mut::<f32>()?);
            for (old, new) in old.chunks(self.room * head_size).zip(new.chunks_mut(room * head_size)) {
                new[..used].copy_from_slice(&old[..used]);
            }
        }
        for (i, tensor) in cache.iter_mut().enumerate() {
            let part = if i.is_multiple_of(2) { "key" } else { "value" };
            self.binding.bind_input(format!("past_key_values.{}.{part}", i / 2), tensor)?;
            self.binding.bind_output(format!("present.{}.{part}", i / 2), tensor)?;
        }
        (self.cache, self.room) = (cache, room);
        Ok(())
    }
}

/// In every head, moves the numbers between a gap and `end` to the start of the gap.
fn close_gap(values: &mut [f32], head: usize, gap: Range<usize>, end: usize) {
    for values in values.chunks_mut(head) {
        values.copy_within(gap.end..end, gap.start);
    }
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
    fn a_gap_is_closed_in_every_head() {
        // Two heads with room for five numbers each. Four are in use.
        let before = [0.0, 1.0, 2.0, 3.0, 9.0, 10.0, 11.0, 12.0, 13.0, 9.0];
        let closed = |gap| {
            let mut values = before;
            close_gap(&mut values, 5, gap, 4);
            values
        };
        assert_eq!((&closed(1..3)[..2], &closed(1..3)[5..7]), (&[0.0, 3.0][..], &[10.0, 13.0][..]));
        assert_eq!(closed(0..1)[..3], [1.0, 2.0, 3.0]);
        // Nothing stands behind the last ones, so nothing moves.
        assert_eq!(closed(2..4), before);
    }

    /// Runs only when `LINGUA_TEST_MODELS` names a folder with one sub-folder for each model id.
    #[test]
    fn a_real_model_does_not_notice_changes_of_its_cache() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let file = Path::new(&models).join("hy-mt3-1.8b/model.onnx");
        let shape = Shape { layers: 32, heads: 4, head_size: 128 };
        let mut model = TextModel::load(&file, &Graph::new(4), shape).unwrap();
        let mut next = |change: &dyn Fn(&mut TextModel)| {
            model.clear();
            model.read(&[120_000, 120_006, 26_403, 252, 1_873, 2_602]).unwrap();
            change(&mut model);
            let answer = (0..4).map(|i| model.read(&[1_079 + i, 50_148, 13]).unwrap()).collect::<Vec<_>>();
            (answer, model.length(), model.position())
        };
        let plain = next(&|_| ());
        assert_eq!((plain.1, plain.2), (18, 18));
        // The last run does not fit into a small cache, so it grows on the way.
        assert_eq!(next(&|model| model.resize(16).unwrap()), plain);
        let detour = next(&|model| {
            model.read(&[1_015, 1_029, 1_370]).unwrap();
            model.forget(6..9).unwrap();
        });
        assert_eq!(detour, plain);
    }
}
