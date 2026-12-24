//! Changes the decoder in memory, before ONNX Runtime reads it. The file on the disk stays as it was
//! downloaded.
//!
//! A shorter cache: the decoder copies its whole cache in every run. The file declares 1024 places for
//! it, but a line of dialogue needs about a tenth of them. The calculation itself takes the length
//! from the cache it gets, so only the declarations are in the way.
//!
//! Independent tokens: the decoder is quantised, and it takes one scale for all tokens that it reads in
//! a run. So the scores of a token depended on the others that were read with it, and 22 of 224 texts
//! changed when a draft was checked. Here each token gets the scale that it would have alone.
//!
//! An ONNX file is a protobuf message: a row of fields that can contain other messages.

use std::ops::Range;

/// "1024 long" and "of any length", as an ONNX file says it. Both have the same number of bytes, so
/// everything behind them stays where it is.
const FIXED: [u8; 5] = [0x0a, 3, 0x08, 0x80, 0x08];
const FREE: [u8; 5] = [0x0a, 3, 0x12, 1, b'c'];

/// The tag of a field that contains bytes: a text, a message or a tensor.
const fn tag(number: u8) -> u8 {
    number << 3 | 2
}

// The numbers come from `onnx.proto`.
const GRAPH: u8 = tag(7);
const NODE: u8 = tag(1);
const TENSOR: u8 = tag(5);
const INPUT: u8 = tag(11);
const OUTPUT: u8 = tag(12);
const INNER_SHAPE: u8 = tag(13);
/// A graph has no field with the number 3, so ONNX Runtime skips it.
const SKIPPED: u8 = tag(3);

const NODE_INPUT: u8 = tag(1);
const NODE_OUTPUT: u8 = tag(2);
const NODE_KIND: u8 = tag(4);
const NODE_ATTRIBUTE: u8 = tag(5);
const TENSOR_NUMBERS: u8 = tag(5);
const TENSOR_NAME: u8 = tag(8);
const TENSOR_BYTES: u8 = tag(9);

/// Most bytes that [`adapt`] puts behind a file.
pub const EXTRA: usize = 100_000;

/// Allows a cache of any length and makes the scores of a token independent of the others in the same
/// run. Returns `false` and changes nothing when the file is not the one that LINGUA knows.
pub fn adapt(file: &mut Vec<u8>) -> bool {
    let Some(Changes { lengths, skipped, added }) = changes(file) else { return false };
    for length in lengths {
        file[length].copy_from_slice(&FREE);
    }
    for tag in skipped {
        file[tag] = SKIPPED;
    }
    // A message that occurs twice counts as one with the fields of both.
    file.extend(field(GRAPH, &added));
    true
}

struct Changes {
    /// Where the file declares the length of the cache.
    lengths: Vec<Range<usize>>,
    /// Tags of the fields that ONNX Runtime must not see any more.
    skipped: Vec<usize>,
    /// Fields that the graph gets in addition.
    added: Vec<u8>,
}

fn changes(file: &[u8]) -> Option<Changes> {
    let graph = fields(file, 0..file.len())?.into_iter().find(|f| f.tag == u64::from(GRAPH))?;
    let graph = fields(file, graph.content)?;
    let mut changes = Changes { lengths: vec![], skipped: vec![], added: constants() };
    let mut zeros = vec![];
    for found in &graph {
        let content = &file[found.content.clone()];
        match u8::try_from(found.tag) {
            Ok(INPUT | OUTPUT) if find(content, b"_layer_self_").is_some() => {
                let start = found.content.start + find(content, &FIXED)?;
                changes.lengths.push(start..start + FIXED.len());
            }
            // The shapes of inner results were noted for 1024 places. ONNX Runtime would write a
            // warning in every run, because the real ones are different.
            Ok(INNER_SHAPE) => changes.skipped.push(found.start),
            Ok(NODE) => {
                let node = Node::read(content)?;
                match (node.kind, &node.inputs[..], &node.outputs[..]) {
                    ("DynamicQuantizeLinear", [values], [bytes, scale, zero]) => {
                        changes.added.extend(quantize_each(values, bytes, scale, zero));
                    }
                    ("MatMulInteger", [bytes, weights, zero, weights_zero], [product]) => {
                        zeros.push(*weights_zero);
                        changes.added.extend(multiply(bytes, weights, zero, product));
                    }
                    ("DynamicQuantizeLinear" | "MatMulInteger", ..) => return None,
                    _ => continue,
                }
                changes.skipped.push(found.start);
            }
            _ => {}
        }
    }
    // `multiply` works only for weights whose own zero point is 0.
    let is_zero = |name: &str| {
        let tensor = |f: &&Field| f.tag == u64::from(TENSOR) && content(file, f, TENSOR_NAME) == Some(name.as_bytes());
        let numbers = graph.iter().find(tensor).and_then(|f| content(file, f, TENSOR_NUMBERS));
        numbers.is_some_and(|numbers| numbers.iter().all(|byte| *byte == 0))
    };
    // The cache has keys and values, on the way in and on the way out.
    let is_known = changes.lengths.len() == 4 && !zeros.is_empty() && zeros.into_iter().all(is_zero);
    is_known.then_some(changes)
}

/// The first field with this tag in the message that `message` contains.
fn content<'a>(file: &'a [u8], message: &Field, tag: u8) -> Option<&'a [u8]> {
    let field = fields(file, message.content.clone())?.into_iter().find(|f| f.tag == u64::from(tag))?;
    Some(&file[field.content])
}

/// One step of the calculation: what it does, and the names of what goes in and comes out.
struct Node<'a> {
    kind: &'a str,
    inputs: Vec<&'a str>,
    outputs: Vec<&'a str>,
}

impl<'a> Node<'a> {
    fn read(message: &'a [u8]) -> Option<Self> {
        let mut node = Self { kind: "", inputs: vec![], outputs: vec![] };
        for field in fields(message, 0..message.len())? {
            let text = || std::str::from_utf8(&message[field.content.clone()]).ok();
            match u8::try_from(field.tag) {
                Ok(NODE_INPUT) => node.inputs.push(text()?),
                Ok(NODE_OUTPUT) => node.outputs.push(text()?),
                Ok(NODE_KIND) => node.kind = text()?,
                _ => {}
            }
        }
        Some(node)
    }
}

/// `DynamicQuantizeLinear` for each token alone. `values` has the shape `[1, tokens, size]`.
fn quantize_each(values: &str, bytes: &str, scale: &str, zero: &str) -> Vec<u8> {
    let own = |name: &str| format!("{values}/lingua/{name}");
    let node = |kind: &str, inputs: &[&str], output: &str| node(kind, inputs, output, &[]);
    [
        self::node("ReduceMax", &[values], &own("largest"), &list_of("axes", 2)),
        self::node("ReduceMin", &[values], &own("smallest"), &list_of("axes", 2)),
        // Zero is always in the range, and the range is never empty.
        node("Max", &[&own("largest"), "lingua/tiny"], &own("max")),
        node("Min", &[&own("smallest"), "lingua/0"], &own("min")),
        node("Sub", &[&own("max"), &own("min")], &own("range")),
        node("Div", &[&own("range"), "lingua/255"], scale),
        node("Div", &[&own("min"), scale], &own("below_zero")),
        node("Neg", &[&own("below_zero")], &own("exact_zero")),
        node("Round", &[&own("exact_zero")], &own("zero")),
        self::node("Cast", &[&own("zero")], zero, &number_of("to", INT32)),
        self::node("Cast", &[&own("zero")], &own("zero_byte"), &number_of("to", UINT8)),
        // The scales and zeros have to be a plain list, one for each token.
        node("Reshape", &[scale, "lingua/flat"], &own("scales")),
        node("Reshape", &[&own("zero_byte"), "lingua/flat"], &own("zeros")),
        node("QuantizeLinear", &[values, &own("scales"), &own("zeros")], bytes),
    ]
    .concat()
}

/// `MatMulInteger` with a zero point for each token. ONNX Runtime allows only one for all, so it
/// multiplies without, and the part that is too much gets subtracted: the zero point times the sum of
/// the weights. These sums are calculated once, while the model is loaded.
fn multiply(bytes: &str, weights: &str, zero: &str, product: &str) -> Vec<u8> {
    let own = |name: &str| format!("{product}/lingua/{name}");
    [
        node("MatMulInteger", &[bytes, weights], &own("product"), &[]),
        node("Cast", &[weights], &own("weights"), &number_of("to", INT32)),
        node("ReduceSum", &[&own("weights"), "lingua/first"], &own("sums"), &[]),
        node("Mul", &[zero, &own("sums")], &own("too_much"), &[]),
        node("Sub", &[&own("product"), &own("too_much")], product, &[]),
    ]
    .concat()
}

const FLOAT: u8 = 1;
const UINT8: u8 = 2;
const INT32: u8 = 6;
const INT64: u8 = 7;

fn constants() -> Vec<u8> {
    let tensor = |name: &str, length: &[u8], kind: u8, bytes: &[u8]| {
        let content = [length, &[2 << 3, kind], &field(TENSOR_NAME, name.as_bytes()), &field(TENSOR_BYTES, bytes)];
        field(TENSOR, &content.concat())
    };
    let number = |name: &str, value: f32| tensor(name, &[], FLOAT, &value.to_le_bytes());
    let list = |name: &str, value: i64| tensor(name, &[1 << 3, 1], INT64, &value.to_le_bytes());
    [
        number("lingua/0", 0.0),
        number("lingua/tiny", 1e-30),
        number("lingua/255", 255.0),
        list("lingua/first", 0),
        list("lingua/flat", -1),
    ]
    .concat()
}

fn node(kind: &str, inputs: &[&str], output: &str, attribute: &[u8]) -> Vec<u8> {
    let inputs = inputs.iter().flat_map(|name| field(NODE_INPUT, name.as_bytes()));
    let mut content: Vec<u8> = inputs.collect();
    content.extend(field(NODE_OUTPUT, output.as_bytes()));
    content.extend(field(NODE_KIND, kind.as_bytes()));
    content.extend(attribute);
    field(NODE, &content)
}

/// An attribute with one number.
fn number_of(name: &str, value: u8) -> Vec<u8> {
    field(NODE_ATTRIBUTE, &[&field(tag(1), name.as_bytes())[..], &[3 << 3, value, 0xa0, 1, 2]].concat())
}

/// An attribute with a list of numbers that contains only `value`.
fn list_of(name: &str, value: u8) -> Vec<u8> {
    field(NODE_ATTRIBUTE, &[&field(tag(1), name.as_bytes())[..], &[8 << 3, value, 0xa0, 1, 7]].concat())
}

fn field(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut field = vec![tag];
    let mut length = content.len();
    while length > 0x7f {
        field.push(length as u8 | 0x80);
        length >>= 7;
    }
    field.push(length as u8);
    field.extend(content);
    field
}

fn find(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes.windows(wanted.len()).position(|w| w == wanted)
}

struct Field {
    start: usize,
    tag: u64,
    content: Range<usize>,
}

/// The fields of the message in `range`. `None` when there is something else.
fn fields(file: &[u8], range: Range<usize>) -> Option<Vec<Field>> {
    let mut fields = vec![];
    let mut at = range.start;
    while at < range.end {
        let start = at;
        let tag = number(file, &mut at)?;
        let length = match tag & 7 {
            0 => number(file, &mut at).map(|_| 0)?,
            1 => 8,
            2 => number(file, &mut at)?,
            5 => 4,
            _ => return None,
        };
        let end = at.checked_add(usize::try_from(length).ok()?).filter(|end| *end <= range.end)?;
        fields.push(Field { start, tag, content: at..end });
        at = end;
    }
    Some(fields)
}

/// Reads a number and moves `at` behind it. The highest bit of a byte says that another one follows.
fn number(file: &[u8], at: &mut usize) -> Option<u64> {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let byte = *file.get(*at)?;
        *at += 1;
        number |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(number);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const CACHES: [(u8, &str); 4] = [
        (INPUT, "in_n_layer_self_k_cache"),
        (INPUT, "in_n_layer_self_v_cache"),
        (OUTPUT, "out_n_layer_self_k_cache"),
        (OUTPUT, "out_n_layer_self_v_cache"),
    ];

    /// The declaration of a tensor with the shape `[4, length, 128]`.
    fn tensor(kind: u8, name: &str, length: [u8; 5]) -> Vec<u8> {
        let shape = [&[0x0a, 2, 0x08, 4][..], &length, &[0x0a, 3, 0x08, 0x80, 1]].concat();
        field(kind, &[field(tag(1), name.as_bytes()), shape].concat())
    }

    /// Quantises the values `x` and multiplies them with the weights `w`.
    fn quantised(kind: u8, zero_of_weights: u8) -> Vec<u8> {
        let old = |name: &str, inputs: &[&str], outputs: &[&str]| {
            let names = |tag: u8, names: &[&str]| names.iter().flat_map(|n| field(tag, n.as_bytes())).collect();
            let parts: [Vec<u8>; 3] =
                [names(NODE_INPUT, inputs), names(NODE_OUTPUT, outputs), field(NODE_KIND, name.as_bytes())];
            field(kind, &parts.concat())
        };
        let zero = [field(TENSOR_NAME, b"w_zero"), field(TENSOR_NUMBERS, &[zero_of_weights; 8])].concat();
        [
            old("DynamicQuantizeLinear", &["x"], &["x_bytes", "x_scale", "x_zero"]),
            old("MatMulInteger", &["x_bytes", "w", "x_zero", "w_zero"], &["product"]),
            field(TENSOR, &zero),
        ]
        .concat()
    }

    fn file(caches: &[(u8, &str)], length: [u8; 5], inner_shape: u8, quantised: &[u8]) -> Vec<u8> {
        let mut graph = field(NODE, &field(NODE_ATTRIBUTE, &[b"an attribute that contains ", &FIXED[..]].concat()));
        graph.extend(quantised);
        graph.extend(caches.iter().flat_map(|(kind, name)| tensor(*kind, name, length)));
        graph.extend(tensor(INPUT, "n_layer_cross_k", FIXED));
        graph.extend(tensor(inner_shape, "/Concat_output_0", FIXED));
        // The version of the format and the name of the program come before the graph.
        [vec![1 << 3, 8], field(tag(2), b"exporter"), field(GRAPH, &graph)].concat()
    }

    #[test]
    fn only_what_is_in_the_way_changes() {
        let known = file(&CACHES, FIXED, INNER_SHAPE, &quantised(NODE, 0));
        let mut changed = known.clone();
        assert!(adapt(&mut changed));
        let (old, new) = changed.split_at(known.len());
        assert_eq!(old, file(&CACHES, FREE, SKIPPED, &quantised(SKIPPED, 0)));
        assert!(new.len() < EXTRA);
        assert!(!adapt(&mut changed), "nothing is left to change");
    }

    #[test]
    fn the_new_steps_take_the_place_of_the_old_ones() {
        let mut changed = file(&CACHES, FIXED, INNER_SHAPE, &quantised(NODE, 0));
        let length = changed.len();
        assert!(adapt(&mut changed));
        let added = fields(&changed, length..changed.len()).unwrap().remove(0);
        let nodes: Vec<_> = fields(&changed, added.content)
            .unwrap()
            .into_iter()
            .filter(|f| f.tag == u64::from(NODE))
            .map(|f| Node::read(&changed[f.content]).unwrap())
            .collect();
        // Everything that goes in was there before or came out of a step before.
        let mut known = vec!["x", "w", "lingua/0", "lingua/tiny", "lingua/255", "lingua/first", "lingua/flat"];
        for node in &nodes {
            assert!(node.inputs.iter().all(|i| known.contains(i)), "{} {:?}", node.kind, node.inputs);
            known.extend(&node.outputs);
        }
        assert!(["x_bytes", "x_scale", "x_zero", "product"].iter().all(|name| known.contains(name)));
    }

    /// Only with the real model, see `real_models.rs`.
    #[test]
    fn the_downloaded_decoder_is_the_known_one() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let decoder = std::path::PathBuf::from(models).join("cohere-transcribe-2-nano/cohere-decoder.int8.onnx");
        let mut file = std::fs::read(decoder).unwrap();
        let length = file.len();
        assert!(adapt(&mut file));
        assert!(file.len() - length < EXTRA, "{} bytes more", file.len() - length);
    }

    #[test]
    fn an_unknown_file_is_left_alone() {
        let known = file(&CACHES, FIXED, INNER_SHAPE, &quantised(NODE, 0));
        let cut_off = (0..known.len()).map(|length| known[..length].to_vec());
        let others = [
            file(&CACHES[..3], FIXED, INNER_SHAPE, &quantised(NODE, 0)),
            file(&CACHES, FIXED, INNER_SHAPE, &[]),
            file(&CACHES, FIXED, INNER_SHAPE, &quantised(NODE, 1)),
            b"<html>Not found</html>".to_vec(),
            vec![0xff; 100],
            vec![0; 100],
        ];
        for original in cut_off.chain(others) {
            let mut same = original.clone();
            assert!(!adapt(&mut same), "{} bytes", original.len());
            assert_eq!(same, original);
        }
    }
}
