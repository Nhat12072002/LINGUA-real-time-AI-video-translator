//! The file format of Marian: named blocks of numbers and a description of the model.

use std::collections::HashMap;
use std::ops::Range;

const VERSION: usize = 1;

/// Kinds of blocks.
const FLOATS: usize = 0x0404;
/// Behind the bytes stands one more number: how many steps of the bytes make 1.0.
const BYTES: usize = 0x4101;

struct Block {
    kind: usize,
    shape: Vec<usize>,
    place: Range<usize>,
}

pub struct File {
    data: Vec<u8>,
    blocks: HashMap<String, Block>,
}

/// A table of bytes inside the file. The bytes stay where they are.
pub struct Table {
    place: Range<usize>,
    pub shape: [usize; 2],
    /// The value of one step of the bytes.
    pub step: f32,
}

/// Reads the file from its start.
struct Rest<'a>(&'a [u8]);

impl<'a> Rest<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn number(&mut self) -> Option<usize> {
        let bytes = self.take(8)?.try_into().ok()?;
        usize::try_from(u64::from_le_bytes(bytes)).ok()
    }
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|&bytes| f32::from_le_bytes(bytes)).collect()
}

impl File {
    /// `None` when this is something else.
    pub fn read(data: Vec<u8>) -> Option<Self> {
        let mut rest = Rest(&data);
        if rest.number()? != VERSION {
            return None;
        }
        let mut headers = vec![];
        for _ in 0..rest.number()? {
            // Length of the name, kind, number of dimensions and length of the data.
            headers.push([rest.number()?, rest.number()?, rest.number()?, rest.number()?]);
        }
        let mut names = vec![];
        for [length, ..] in &headers {
            names.push(std::str::from_utf8(rest.take(*length)?).ok()?.trim_end_matches('\0').to_owned());
        }
        let mut shapes = vec![];
        for [_, _, dimensions, _] in &headers {
            let shape = rest.take(dimensions.checked_mul(4)?)?;
            shapes.push(shape.as_chunks::<4>().0.iter().map(|&bytes| u32::from_le_bytes(bytes) as usize).collect());
        }
        let padding = rest.number()?;
        rest.take(padding)?;
        let mut blocks = HashMap::new();
        for ((name, shape), [_, kind, _, length]) in names.into_iter().zip(shapes).zip(headers) {
            let start = data.len() - rest.0.len();
            rest.take(length)?;
            blocks.insert(name, Block { kind, shape, place: start..start + length });
        }
        Some(Self { blocks, data })
    }

    pub fn has(&self, name: &str) -> bool {
        self.blocks.contains_key(name)
    }

    /// What the makers have written about the model, line by line.
    pub fn description(&self) -> Option<&str> {
        let block = self.blocks.get("special:model.yml")?;
        std::str::from_utf8(&self.data[block.place.clone()]).ok()
    }

    pub fn floats(&self, name: &str) -> Option<Vec<f32>> {
        let block = self.blocks.get(name).filter(|b| b.kind == FLOATS)?;
        let count: usize = block.shape.iter().product();
        self.data[block.place.clone()].get(..4 * count).map(floats)
    }

    pub fn table(&self, name: &str) -> Option<Table> {
        let block = self.blocks.get(name).filter(|b| b.kind == BYTES)?;
        let shape: [usize; 2] = block.shape.as_slice().try_into().ok()?;
        let end = block.place.start + shape[0] * shape[1];
        let steps_of_one = *floats(self.data.get(end..end + 4)?).first()?;
        Some(Table { place: block.place.start..end, shape, step: 1.0 / steps_of_one })
    }

    pub fn bytes(&self, table: &Table) -> &[i8] {
        let bytes = &self.data[table.place.clone()];
        // SAFETY: both types are one byte, and every value of a byte is valid for them.
        unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast(), bytes.len()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with one table, one list of numbers and a description.
    fn file() -> Vec<u8> {
        let table: Vec<u8> = [1u8, 2, 3, 255].into_iter().chain(4.0f32.to_le_bytes()).collect();
        let numbers: Vec<u8> = [0.5f32, -1.0].iter().flat_map(|n| n.to_le_bytes()).chain([0; 8]).collect();
        let blocks: [(&str, usize, &[u32], &[u8]); 3] = [
            ("table", BYTES, &[2, 2], &table),
            ("numbers", FLOATS, &[1, 2], &numbers),
            ("special:model.yml", 0x0101, &[8], b"size: 2\n"),
        ];
        let mut file = vec![];
        let mut number = |n: usize| file.extend((n as u64).to_le_bytes());
        number(VERSION);
        number(blocks.len());
        for (name, kind, shape, data) in &blocks {
            [name.len() + 1, *kind, shape.len(), data.len()].into_iter().for_each(&mut number);
        }
        blocks.iter().for_each(|(name, ..)| file.extend(name.bytes().chain([0])));
        blocks.iter().for_each(|(_, _, shape, _)| file.extend(shape.iter().flat_map(|n| n.to_le_bytes())));
        file.extend(3u64.to_le_bytes().into_iter().chain([0; 3]));
        blocks.iter().for_each(|(.., data)| file.extend(*data));
        file
    }

    #[test]
    fn blocks_are_found_by_their_names() {
        let file = File::read(file()).unwrap();
        let table = file.table("table").unwrap();
        assert_eq!((table.shape, table.step), ([2, 2], 0.25));
        assert_eq!(file.bytes(&table), [1, 2, 3, -1]);
        assert_eq!(file.floats("numbers"), Some(vec![0.5, -1.0]));
        assert_eq!(file.description(), Some("size: 2\n"));
        assert!(file.has("table") && !file.has("tables"));
        assert!(file.table("numbers").is_none() && file.floats("table").is_none());
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let whole = file();
        assert!((0..whole.len()).all(|length| File::read(whole[..length].to_vec()).is_none()));
        assert!(File::read(vec![255; 100]).is_none());
    }
}
