//! The network of the small Firefox models: a transformer reads the sentence, and a decoder that
//! remembers its own words with a simple recurrent unit writes the translation.
//!
//! Every layer adds its result to its input and normalises the sum. All matrices are bytes.

use super::file::{File, Table};
use super::product::{INPUTS, Matrix, OUTPUTS, multiply};

/// Ends every sentence.
pub const END: u32 = 0;
const UNKNOWN: u32 = 1;

struct Weights {
    table: Table,
    /// Steps of the bytes that an input of 1.0 becomes. The makers have measured it.
    input_scale: f32,
    bias: Option<Vec<f32>>,
}

struct Norm {
    scale: Vec<f32>,
    bias: Vec<f32>,
}

struct Attention {
    query: Weights,
    key: Weights,
    value: Weights,
    output: Weights,
    norm: Norm,
}

struct FeedForward {
    wide: Weights,
    narrow: Weights,
    norm: Norm,
}

/// The memory of the decoder: keeps a part of what it knows and adds a part of what is new.
struct Unit {
    input: Weights,
    forget: Weights,
    norm: Norm,
}

struct Reader {
    attention: Attention,
    feed: FeedForward,
}

struct Writer {
    unit: Unit,
    context: Attention,
    feed: FeedForward,
}

pub struct Network {
    file: File,
    /// Numbers for one token.
    size: usize,
    heads: usize,
    /// Speed of the waves that tell the position of a token.
    waves: Vec<f64>,
    source: Table,
    /// Words of the translation, for the input of the decoder and for the choice of the next one.
    target: Weights,
    encoder: Vec<Reader>,
    decoder: Vec<Writer>,
}

/// Memory that is used again for every sentence.
#[derive(Default)]
pub struct Work {
    bytes: Vec<i8>,
    query: Vec<f32>,
    mixed: Vec<f32>,
    share: Vec<f32>,
    a: Vec<f32>,
    b: Vec<f32>,
}

/// The sentence as one layer of the decoder sees it.
struct Heard {
    key: Vec<f32>,
    value: Vec<f32>,
}

/// The rows of the output layer that may be chosen, one after another.
struct Choice<'a> {
    ids: &'a [u32],
    bytes: Vec<i8>,
    bias: Vec<f32>,
}

impl File {
    fn weights(&self, name: &str, bias: Option<&str>) -> Option<Weights> {
        let mut table = self.table(name)?;
        // The rows belong to the outputs, but the file names the shape the other way round.
        table.shape.reverse();
        let input_scale = *self.floats(&format!("{name}_QuantMultA"))?.first()?;
        Weights::new(table, input_scale, bias.map(|b| self.floats(b)))
    }

    /// `_W{part}` and `_b{part}` of a layer.
    fn part(&self, layer: &str, part: &str) -> Option<Weights> {
        self.weights(&format!("{layer}_W{part}"), Some(&format!("{layer}_b{part}")))
    }

    fn norm(&self, name: &str) -> Option<Norm> {
        Some(Norm { scale: self.floats(&format!("{name}_ln_scale"))?, bias: self.floats(&format!("{name}_ln_bias"))? })
    }

    fn attention(&self, layer: &str) -> Option<Attention> {
        Some(Attention {
            query: self.part(layer, "q")?,
            key: self.part(layer, "k")?,
            value: self.part(layer, "v")?,
            output: self.part(layer, "o")?,
            norm: self.norm(&format!("{layer}_Wo"))?,
        })
    }

    fn feed_forward(&self, layer: &str) -> Option<FeedForward> {
        Some(FeedForward {
            wide: self.part(layer, "1")?,
            narrow: self.part(layer, "2")?,
            norm: self.norm(&format!("{layer}_ffn"))?,
        })
    }

    fn unit(&self, layer: &str) -> Option<Unit> {
        Some(Unit {
            input: self.weights(&format!("{layer}_W"), None)?,
            forget: self.part(layer, "f")?,
            norm: self.norm(&format!("{layer}_ffn"))?,
        })
    }
}

impl Weights {
    /// `bias` is `Some(None)` when it should be there and is not.
    fn new(table: Table, input_scale: f32, bias: Option<Option<Vec<f32>>>) -> Option<Self> {
        let bias = match bias {
            Some(bias) => Some(bias.filter(|b| b.len() == table.shape[0])?),
            None => None,
        };
        let [outputs, inputs] = table.shape;
        let fits = outputs.is_multiple_of(OUTPUTS) && inputs.is_multiple_of(INPUTS) && input_scale > 0.0;
        fits.then_some(Self { table, input_scale, bias })
    }
}

impl Network {
    /// `None` when the file holds a model of another kind.
    pub fn read(file: File) -> Option<Self> {
        let description = file.description()?;
        let has = |line: &str| description.lines().any(|l| l == line);
        // Everything that is computed below in one fixed way.
        let is_known = has("type: transformer")
            && has("dec-cell: ssru")
            && has("transformer-decoder-autoreg: rnn")
            && has("transformer-postprocess: dan")
            && has("transformer-preprocess: \"\"")
            && has("transformer-ffn-activation: relu")
            && has("transformer-ffn-depth: 2");
        let number = |name: &str| -> Option<usize> {
            description.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(": ")?.trim().parse().ok())
        };
        let (size, heads) = (number("dim-emb")?, number("transformer-heads")?);
        if !is_known || heads == 0 || !size.is_multiple_of(heads) || !size.is_multiple_of(INPUTS) {
            return None;
        }

        let layer = |l: usize| {
            Some(Reader {
                attention: file.attention(&format!("encoder_l{l}_self"))?,
                feed: file.feed_forward(&format!("encoder_l{l}_ffn"))?,
            })
        };
        let encoder = (1..=number("enc-depth")?).map(layer).collect::<Option<_>>()?;
        let layer = |l: usize| {
            Some(Writer {
                unit: file.unit(&format!("decoder_l{l}_rnn"))?,
                context: file.attention(&format!("decoder_l{l}_context"))?,
                feed: file.feed_forward(&format!("decoder_l{l}_ffn"))?,
            })
        };
        let decoder = (1..=number("dec-depth")?).map(layer).collect::<Option<_>>()?;

        // The languages share their words in most models.
        let (source, target) = if file.has("Wemb") { ("Wemb", "Wemb") } else { ("encoder_Wemb", "decoder_Wemb") };
        let source = file.table(source)?;
        // Here even the scale of the input is stored as a byte.
        let scale = file.table(&format!("{target}_QuantMultA"))?;
        let input_scale = f32::from(*file.bytes(&scale).first()?) * scale.step;
        let bias = file.floats("decoder_ff_logit_out_b");
        let target = Weights::new(file.table(target)?, input_scale, Some(bias))?;
        if source.shape[1] != size || target.table.shape[1] != size {
            return None;
        }
        let half = size / 2;
        let waves = (0..half).map(|i| 1e-4f64.powf(i as f64 / (half as f64 - 1.0))).collect();
        Some(Self { size, heads, waves, source, target, encoder, decoder, file })
    }

    /// The numbers of tokens that the languages have.
    pub fn vocabularies(&self) -> (usize, usize) {
        (self.source.shape[0], self.target.table.shape[0])
    }

    /// Writes the translation of a sentence that ends with [`END`]. `possible` are the tokens that
    /// may appear in it, in full groups of [`OUTPUTS`].
    pub fn translate(&self, sentence: &[u32], possible: &[u32], work: &mut Work) -> Vec<u32> {
        let choice = self.choice(possible);
        let heard = self.listen(sentence, work);
        let mut memory = vec![vec![0.0; self.size]; self.decoder.len()];
        let mut written = vec![];
        // A translation is rarely more than twice as long.
        while written.len() <= 2 * sentence.len() {
            let next = self.next(&written, &heard, &mut memory, &choice, work);
            if next == END {
                break;
            }
            written.push(next);
        }
        written
    }

    fn choice<'a>(&self, ids: &'a [u32]) -> Choice<'a> {
        let rows = self.file.bytes(&self.target.table);
        let all = self.target.bias.as_deref().unwrap_or_default();
        Choice {
            ids,
            bytes: ids.iter().flat_map(|id| &rows[*id as usize * self.size..][..self.size]).copied().collect(),
            bias: ids.iter().map(|id| if *id == UNKNOWN { f32::NEG_INFINITY } else { all[*id as usize] }).collect(),
        }
    }

    /// Reads the sentence.
    fn listen(&self, sentence: &[u32], work: &mut Work) -> Vec<Heard> {
        let mut x = Vec::with_capacity(sentence.len() * self.size);
        for (position, token) in sentence.iter().enumerate() {
            self.embed(&self.source, Some(*token), position, &mut x);
        }
        for layer in &self.encoder {
            let heard = self.hear(&layer.attention, &x, work);
            self.attend(&layer.attention, &mut x, &heard, work);
            self.feed(&layer.feed, &mut x, work);
        }
        self.decoder.iter().map(|layer| self.hear(&layer.context, &x, work)).collect()
    }

    /// The most likely next token.
    fn next(&self, written: &[u32], heard: &[Heard], memory: &mut [Vec<f32>], choice: &Choice, work: &mut Work) -> u32 {
        let mut x = Vec::with_capacity(self.size);
        self.embed(&self.target.table, written.last().copied(), written.len(), &mut x);
        for ((layer, heard), memory) in self.decoder.iter().zip(heard).zip(memory) {
            self.remember(&layer.unit, &mut x, memory, work);
            self.attend(&layer.context, &mut x, heard, work);
            self.feed(&layer.feed, &mut x, work);
        }
        let output = Matrix {
            bytes: &choice.bytes,
            inputs: self.size,
            step: self.target.table.step,
            input_scale: self.target.input_scale,
            bias: Some(&choice.bias),
        };
        multiply(&x, &output, &mut work.a, &mut work.bytes);
        let best = work.a.iter().enumerate().fold(0, |best, (i, score)| if *score > work.a[best] { i } else { best });
        choice.ids[best]
    }

    /// A token at a position. No token is the start of a translation.
    fn embed(&self, table: &Table, token: Option<u32>, position: usize, result: &mut Vec<f32>) {
        let factor = (self.size as f32).sqrt() * table.step;
        let row = token.map(|t| &self.file.bytes(table)[t as usize * self.size..][..self.size]);
        let sines = self.waves.iter().map(|speed| (position as f64 * speed).sin());
        let cosines = self.waves.iter().map(|speed| (position as f64 * speed).cos());
        let waves = sines.chain(cosines).enumerate();
        result.extend(waves.map(|(i, wave)| row.map_or(0.0, |r| f32::from(r[i]) * factor) + wave as f32));
    }

    fn apply(&self, weights: &Weights, input: &[f32], result: &mut Vec<f32>, bytes: &mut Vec<i8>) {
        let matrix = Matrix {
            bytes: self.file.bytes(&weights.table),
            inputs: weights.table.shape[1],
            step: weights.table.step,
            input_scale: weights.input_scale,
            bias: weights.bias.as_deref(),
        };
        multiply(input, &matrix, result, bytes);
    }

    fn hear(&self, layer: &Attention, x: &[f32], work: &mut Work) -> Heard {
        let mut heard = Heard { key: vec![], value: vec![] };
        self.apply(&layer.key, x, &mut heard.key, &mut work.bytes);
        self.apply(&layer.value, x, &mut heard.value, &mut work.bytes);
        heard
    }

    fn attend(&self, layer: &Attention, x: &mut [f32], heard: &Heard, work: &mut Work) {
        self.apply(&layer.query, x, &mut work.query, &mut work.bytes);
        work.mixed.clear();
        work.mixed.resize(work.query.len(), 0.0);
        mix(&work.query, heard, self.size, self.heads, &mut work.share, &mut work.mixed);
        self.apply(&layer.output, &work.mixed, &mut work.a, &mut work.bytes);
        add_and_normalize(x, &work.a, &layer.norm);
    }

    fn feed(&self, layer: &FeedForward, x: &mut [f32], work: &mut Work) {
        self.apply(&layer.wide, x, &mut work.a, &mut work.bytes);
        work.a.iter_mut().for_each(|v| *v = v.max(0.0));
        self.apply(&layer.narrow, &work.a, &mut work.b, &mut work.bytes);
        add_and_normalize(x, &work.b, &layer.norm);
    }

    fn remember(&self, layer: &Unit, x: &mut [f32], memory: &mut [f32], work: &mut Work) {
        self.apply(&layer.input, x, &mut work.a, &mut work.bytes);
        self.apply(&layer.forget, x, &mut work.b, &mut work.bytes);
        for ((known, new), forget) in memory.iter_mut().zip(&mut work.a).zip(&work.b) {
            let keep = 1.0 / (1.0 + (-forget).exp());
            *known = keep * *known + (1.0 - keep) * *new;
            *new = known.max(0.0);
        }
        add_and_normalize(x, &work.a, &layer.norm);
    }
}

/// True when the processor has the instructions of the functions that end with `_fast`. They are
/// the same functions, translated by the compiler for these instructions.
#[cfg(target_arch = "x86_64")]
fn is_fast() -> bool {
    std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")
}

/// Every query takes from the values what its keys say, head by head.
fn mix(query: &[f32], heard: &Heard, size: usize, heads: usize, share: &mut Vec<f32>, result: &mut [f32]) {
    #[cfg(target_arch = "x86_64")]
    if is_fast() {
        // SAFETY: the processor has the instructions.
        return unsafe { mix_fast(query, heard, size, heads, share, result) };
    }
    mix_anywhere(query, heard, size, heads, share, result);
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
fn mix_fast(query: &[f32], heard: &Heard, size: usize, heads: usize, share: &mut Vec<f32>, result: &mut [f32]) {
    mix_anywhere(query, heard, size, heads, share, result);
}

#[inline(always)]
fn mix_anywhere(query: &[f32], heard: &Heard, size: usize, heads: usize, share: &mut Vec<f32>, result: &mut [f32]) {
    let width = size / heads;
    let factor = 1.0 / (width as f32).sqrt();
    for (query, result) in query.chunks_exact(size).zip(result.chunks_exact_mut(size)) {
        for start in (0..size).step_by(width) {
            let query = &query[start..][..width];
            share.clear();
            share.extend(heard.key.chunks_exact(size).map(|key| dot(query, &key[start..][..width]) * factor));
            let highest = share.iter().fold(f32::MIN, |a, b| a.max(*b));
            share.iter_mut().for_each(|s| *s = (*s - highest).exp());
            let total: f32 = share.iter().sum();
            let result = &mut result[start..][..width];
            for (share, value) in share.iter().zip(heard.value.chunks_exact(size)) {
                let share = share / total;
                result.iter_mut().zip(&value[start..][..width]).for_each(|(r, v)| *r += share * v);
            }
        }
    }
}

/// Adds sixteen sums side by side, which the compiler turns into two registers.
#[inline(always)]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0.0f32; 16];
    let ((a, a_rest), (b, b_rest)) = (a.as_chunks::<16>(), b.as_chunks::<16>());
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    for (a, b) in a.iter().zip(b) {
        for i in 0..16 {
            sums[i] += a[i] * b[i];
        }
    }
    rest + sums.iter().sum::<f32>()
}

/// `x = norm(x + y)`, row by row.
fn add_and_normalize(x: &mut [f32], y: &[f32], norm: &Norm) {
    #[cfg(target_arch = "x86_64")]
    if is_fast() {
        // SAFETY: the processor has the instructions.
        return unsafe { add_and_normalize_fast(x, y, norm) };
    }
    add_and_normalize_anywhere(x, y, norm);
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
fn add_and_normalize_fast(x: &mut [f32], y: &[f32], norm: &Norm) {
    add_and_normalize_anywhere(x, y, norm);
}

#[inline(always)]
fn add_and_normalize_anywhere(x: &mut [f32], y: &[f32], norm: &Norm) {
    let size = norm.scale.len();
    for (x, y) in x.chunks_exact_mut(size).zip(y.chunks_exact(size)) {
        x.iter_mut().zip(y).for_each(|(x, y)| *x += y);
        let mean = mean_of(x, |v| v);
        let factor = 1.0 / (mean_of(x, |v| (v - mean) * (v - mean)) + 1e-6).sqrt();
        for ((x, scale), bias) in x.iter_mut().zip(&norm.scale).zip(&norm.bias) {
            *x = (*x - mean) * factor * scale + bias;
        }
    }
}

/// Adds eight sums side by side. The size of a row is a multiple of eight, see [`INPUTS`].
#[inline(always)]
fn mean_of(row: &[f32], value: impl Fn(f32) -> f32) -> f32 {
    let mut sums = [0.0f32; 8];
    for part in row.as_chunks::<8>().0 {
        for i in 0..8 {
            sums[i] += value(part[i]);
        }
    }
    sums.iter().sum::<f32>() / row.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_takes_the_value_of_the_matching_key() {
        // Two heads of 16 numbers. The first head finds the second key, the second one likes both.
        let size = 32;
        let mut query = vec![0.0; size];
        query[..16].fill(9.0);
        let (mut key, mut value) = (vec![0.0; 2 * size], vec![0.0; 2 * size]);
        key[size..][..16].fill(1.0);
        value[..size].fill(1.0);
        value[size..].fill(3.0);
        let mut result = vec![0.0; size];
        mix(&query, &Heard { key, value }, size, 2, &mut vec![], &mut result);
        assert!(result[..16].iter().all(|r| (r - 3.0).abs() < 1e-4), "{result:?}");
        assert!(result[16..].iter().all(|r| (r - 2.0).abs() < 1e-4), "{result:?}");
    }

    #[test]
    fn rows_are_normalised_one_by_one() {
        let norm = Norm { scale: vec![2.0; 8], bias: vec![1.0; 8] };
        let mut x: Vec<f32> = (0..16).map(|i| if i < 8 { i as f32 } else { 100.0 * i as f32 }).collect();
        add_and_normalize(&mut x, &[0.5; 16], &norm);
        for row in x.as_chunks::<8>().0 {
            let mean = row.iter().sum::<f32>() / 8.0;
            let variance = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / 8.0;
            assert!((mean - 1.0).abs() < 1e-3 && (variance - 4.0).abs() < 1e-2, "{mean} {variance}");
        }
    }

    #[test]
    fn a_product_adds_all_parts() {
        let a: Vec<f32> = (0..35).map(|i| i as f32).collect();
        assert_eq!(dot(&a, &[2.0; 35]), 34.0 * 35.0);
    }
}
