//! Lets the decoder work with a short cache.
//!
//! The decoder copies its whole cache in every run. The file declares 1024 places for it, but a line
//! of dialogue needs about a tenth of them. The calculation itself takes the length from the cache it
//! gets, so only the declarations are in the way. They are changed in memory, before ONNX Runtime
//! reads them. The file on the disk stays as it was downloaded.
//!
//! An ONNX file is a protobuf message: a row of fields that can contain other messages.

use std::ops::Range;

/// "1024 long" and "of any length", as an ONNX file says it. Both have the same number of bytes, so
/// everything behind them stays where it is.
const FIXED: [u8; 5] = [0x0a, 3, 0x08, 0x80, 0x08];
const FREE: [u8; 5] = [0x0a, 3, 0x12, 1, b'c'];

// Tags of the fields: the number from `onnx.proto`, and 2 for a field with a message inside.
const GRAPH: u64 = 7 << 3 | 2;
const INPUT: u64 = 11 << 3 | 2;
const OUTPUT: u64 = 12 << 3 | 2;
const INNER_SHAPE: u64 = 13 << 3 | 2;
/// A graph has no field with the number 3, so ONNX Runtime skips it.
const SKIPPED: u8 = 3 << 3 | 2;

/// Allows a cache of any length. Returns `false` and changes nothing when the file is not the one
/// that LINGUA knows.
pub fn free_cache_length(file: &mut [u8]) -> bool {
    let Some((lengths, inner_shapes)) = declarations(file) else { return false };
    for length in lengths {
        file[length].copy_from_slice(&FREE);
    }
    // The shapes of inner results were noted for 1024 places. ONNX Runtime would write a warning in
    // every run, because the real ones are different.
    for tag in inner_shapes {
        file[tag] = SKIPPED;
    }
    true
}

/// Where the file declares the length of the cache, and the tags of all notes about inner shapes.
fn declarations(file: &[u8]) -> Option<(Vec<Range<usize>>, Vec<usize>)> {
    let graph = fields(file, 0..file.len())?.into_iter().find(|f| f.tag == GRAPH)?;
    let (mut lengths, mut inner_shapes) = (vec![], vec![]);
    for field in fields(file, graph.content)? {
        let content = &file[field.content.clone()];
        match field.tag {
            INPUT | OUTPUT if find(content, b"_layer_self_").is_some() => {
                let start = field.content.start + find(content, &FIXED)?;
                lengths.push(start..start + FIXED.len());
            }
            INNER_SHAPE => inner_shapes.push(field.start),
            _ => {}
        }
    }
    // Keys and values, on the way in and on the way out.
    (lengths.len() == 4).then_some((lengths, inner_shapes))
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
        (11, "in_n_layer_self_k_cache"),
        (11, "in_n_layer_self_v_cache"),
        (12, "out_n_layer_self_k_cache"),
        (12, "out_n_layer_self_v_cache"),
    ];

    fn field(number: u8, content: &[u8]) -> Vec<u8> {
        let length = [content.len() as u8 | 0x80, (content.len() >> 7) as u8];
        [&[number << 3 | 2][..], &length, content].concat()
    }

    /// The declaration of a tensor with the shape `[4, length, 128]`.
    fn tensor(number: u8, name: &str, length: [u8; 5]) -> Vec<u8> {
        let shape = [&[0x0a, 2, 0x08, 4][..], &length, &[0x0a, 3, 0x08, 0x80, 1]].concat();
        field(number, &[field(1, name.as_bytes()), shape].concat())
    }

    fn file(caches: &[(u8, &str)], length: [u8; 5], inner_shape: u8) -> Vec<u8> {
        let mut graph = field(1, &[b"a node that contains ", &FIXED[..]].concat());
        graph.extend(caches.iter().flat_map(|(number, name)| tensor(*number, name, length)));
        graph.extend(tensor(11, "n_layer_cross_k", FIXED));
        graph.extend(tensor(inner_shape, "/Concat_output_0", FIXED));
        // The version of the format and the name of the program come before the graph.
        [vec![1 << 3, 8], field(2, b"exporter"), field(7, &graph)].concat()
    }

    #[test]
    fn only_the_length_of_the_cache_becomes_free() {
        let mut changed = file(&CACHES, FIXED, 13);
        assert!(free_cache_length(&mut changed));
        assert_eq!(changed, file(&CACHES, FREE, 3));
        assert!(!free_cache_length(&mut changed), "nothing is left to change");
    }

    /// Only with the real model, see `real_models.rs`.
    #[test]
    fn the_downloaded_decoder_is_the_known_one() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let decoder = std::path::PathBuf::from(models).join("cohere-transcribe-2-nano/cohere-decoder.int8.onnx");
        assert!(free_cache_length(&mut std::fs::read(decoder).unwrap()));
    }

    #[test]
    fn an_unknown_file_is_left_alone() {
        let known = file(&CACHES, FIXED, 13);
        let cut_off = (0..known.len()).map(|length| known[..length].to_vec());
        let others = [file(&CACHES[..3], FIXED, 13), b"<html>Not found</html>".to_vec(), vec![0xff; 100], vec![0; 100]];
        for original in cut_off.chain(others) {
            let mut same = original.clone();
            assert!(!free_cache_length(&mut same), "{} bytes", original.len());
            assert_eq!(same, original);
        }
    }
}
