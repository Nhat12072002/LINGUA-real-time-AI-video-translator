//! Text to token ids and back, with the unigram models of SentencePiece.
//!
//! Gives the same ids as SentencePiece itself, see its `normalizer.cc` and `unigram_model.cc`.

use std::collections::HashMap;

/// Stands for a space inside of the pieces.
const SPACE: &str = "\u{2581}";
/// A character that no piece covers is this much worse than the worst piece.
const UNKNOWN_PENALTY: f32 = 10.0;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Unknown,
    /// Start and end of a text.
    Control,
    UserDefined,
    Unused,
    /// One of the 256 bytes, for characters without a piece.
    Byte,
}

struct Piece {
    text: String,
    score: f32,
    kind: Kind,
}

pub struct Tokens {
    pieces: Vec<Piece>,
    ids: HashMap<Box<[u8]>, u32>,
    /// Bytes of the longest piece.
    longest: usize,
    unknown: u32,
    /// Ids of the 256 bytes. Empty when the model writes all unknown characters as one token.
    bytes: Vec<u32>,
    lowest: f32,
    highest: f32,
    normalizer: Normalizer,
}

/// Brings a text into the form of the training: full-width letters become normal ones, for example.
struct Normalizer {
    /// A double-array trie with the texts to replace. It points into `replacements`.
    trie: Vec<u32>,
    replacements: Vec<u8>,
    starts_with_space: bool,
    removes_extra_spaces: bool,
}

/// The value of a field in a protobuf message.
enum Value<'a> {
    Number(u64),
    Float(f32),
    Bytes(&'a [u8]),
}

fn variable_number(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (first, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(first & 127) << shift;
        if first & 128 == 0 {
            return Some(value);
        }
    }
    None
}

/// All fields of a protobuf message with their numbers.
fn fields(mut data: &[u8]) -> Option<Vec<(u64, Value<'_>)>> {
    let mut all = vec![];
    while !data.is_empty() {
        let key = variable_number(&mut data)?;
        let mut take = |count: usize| -> Option<&[u8]> {
            let (taken, rest) = data.split_at_checked(count)?;
            data = rest;
            Some(taken)
        };
        let value = match key & 7 {
            0 => Value::Number(variable_number(&mut data)?),
            1 => {
                take(8)?;
                continue;
            }
            2 => {
                let length = variable_number(&mut data)?;
                let (bytes, rest) = data.split_at_checked(usize::try_from(length).ok()?)?;
                data = rest;
                Value::Bytes(bytes)
            }
            5 => Value::Float(f32::from_le_bytes(take(4)?.try_into().ok()?)),
            _ => return None,
        };
        all.push((key >> 3, value));
    }
    Some(all)
}

/// Bytes of the UTF-8 character that starts with this byte.
fn character(first: u8) -> usize {
    match first {
        0..0xC0 => 1,
        0xC0..0xE0 => 2,
        0xE0..0xF0 => 3,
        0xF0.. => 4,
    }
}

impl Piece {
    fn read(data: &[u8]) -> Option<Self> {
        let mut piece = Self { text: String::new(), score: 0.0, kind: Kind::Normal };
        for field in fields(data)? {
            match field {
                (1, Value::Bytes(text)) => piece.text = std::str::from_utf8(text).ok()?.to_owned(),
                (2, Value::Float(score)) => piece.score = score,
                (3, Value::Number(kind)) => {
                    piece.kind = match kind {
                        1 => Kind::Normal,
                        2 => Kind::Unknown,
                        3 => Kind::Control,
                        4 => Kind::UserDefined,
                        5 => Kind::Unused,
                        6 => Kind::Byte,
                        _ => return None,
                    };
                }
                _ => {}
            }
        }
        Some(piece)
    }
}

impl Normalizer {
    fn read(data: &[u8]) -> Option<Self> {
        let mut normalizer =
            Self { trie: vec![], replacements: vec![], starts_with_space: true, removes_extra_spaces: true };
        for field in fields(data)? {
            match field {
                (2, Value::Bytes(map)) if !map.is_empty() => {
                    let (size, rest) = map.split_first_chunk::<4>()?;
                    let (trie, replacements) = rest.split_at_checked(u32::from_le_bytes(*size) as usize)?;
                    normalizer.trie = trie.as_chunks::<4>().0.iter().map(|&bytes| u32::from_le_bytes(bytes)).collect();
                    normalizer.replacements = replacements.to_vec();
                }
                (3, Value::Number(on)) => normalizer.starts_with_space = on != 0,
                (4, Value::Number(on)) => normalizer.removes_extra_spaces = on != 0,
                // Spaces that stay spaces.
                (5, Value::Number(0)) => return None,
                _ => {}
            }
        }
        Some(normalizer)
    }

    /// The longest entry at the start of the text: its length and what replaces it.
    fn replacement(&self, text: &[u8]) -> Option<(usize, &[u8])> {
        let offset = |unit: u32| ((unit >> 10) << ((unit & (1 << 9)) >> 6)) as usize;
        let mut found = None;
        let mut node = offset(*self.trie.first()?);
        for (i, byte) in text.iter().enumerate() {
            node ^= usize::from(*byte);
            let unit = *self.trie.get(node)?;
            if unit & ((1 << 31) | 0xFF) != u32::from(*byte) {
                break;
            }
            node ^= offset(unit);
            if (unit >> 8) & 1 == 1 {
                found = Some((i + 1, (*self.trie.get(node)? & 0x7FFF_FFFF) as usize));
            }
        }
        let (length, start) = found?;
        let rest = self.replacements.get(start..)?;
        Some((length, &rest[..rest.iter().position(|b| *b == 0)?]))
    }

    fn apply(&self, text: &str) -> Vec<u8> {
        let mut rest = text.as_bytes();
        let mut result = Vec::with_capacity(rest.len() * 3 / 2);
        if self.starts_with_space {
            result.extend_from_slice(SPACE.as_bytes());
        }
        let mut after_space = self.removes_extra_spaces;
        while let Some(first) = rest.first() {
            let (length, mut piece) = self.replacement(rest).unwrap_or_else(|| {
                let length = character(*first).min(rest.len());
                (length, &rest[..length])
            });
            rest = &rest[length..];
            while after_space && let Some(without) = piece.strip_prefix(b" ") {
                piece = without;
            }
            for byte in piece {
                match byte {
                    b' ' => result.extend_from_slice(SPACE.as_bytes()),
                    byte => result.push(*byte),
                }
            }
            if let Some(last) = piece.last() {
                after_space = self.removes_extra_spaces && *last == b' ';
            }
        }
        while self.removes_extra_spaces && result.ends_with(SPACE.as_bytes()) {
            result.truncate(result.len() - SPACE.len());
        }
        result
    }
}

impl Tokens {
    /// The content of a `.spm` file. `None` when it is another kind of model.
    pub fn read(model: &[u8]) -> Option<Self> {
        let (mut pieces, mut normalizer) = (vec![], None);
        for field in fields(model)? {
            match field {
                (1, Value::Bytes(piece)) => pieces.push(Piece::read(piece)?),
                (2, Value::Bytes(trainer)) => {
                    let is_other = |field: &(u64, Value)| match field {
                        // The type of the model: 1 is unigram.
                        (3, Value::Number(kind)) => *kind != 1,
                        // The space stands behind the words and not in front of them.
                        (24, Value::Number(suffix)) => *suffix != 0,
                        _ => false,
                    };
                    if fields(trainer)?.iter().any(is_other) {
                        return None;
                    }
                }
                (3, Value::Bytes(rules)) => normalizer = Some(Normalizer::read(rules)?),
                _ => {}
            }
        }
        let ids_of = |kind: Kind| (0u32..).zip(&pieces).filter(move |(_, p)| p.kind == kind).map(|(id, _)| id);
        let bytes: Vec<u32> = ids_of(Kind::Byte).collect();
        let is_word = |piece: &Piece| matches!(piece.kind, Kind::Normal | Kind::UserDefined);
        let words = || pieces.iter().filter(|p| is_word(p));
        let scores = || pieces.iter().filter(|p| p.kind == Kind::Normal).map(|p| p.score);
        if !matches!(bytes.len(), 0 | 256) {
            return None;
        }
        Some(Self {
            ids: (0u32..)
                .zip(&pieces)
                .filter(|(_, p)| is_word(p))
                .map(|(id, p)| (p.text.as_bytes().into(), id))
                .collect(),
            longest: words().map(|p| p.text.len()).max()?,
            unknown: ids_of(Kind::Unknown).next()?,
            lowest: scores().fold(f32::MAX, f32::min),
            highest: scores().fold(f32::MIN, f32::max),
            normalizer: normalizer?,
            bytes,
            pieces,
        })
    }

    pub fn count(&self) -> usize {
        self.pieces.len()
    }

    /// The cut with the best sum of scores.
    pub fn encode(&self, text: &str) -> Vec<u32> {
        #[derive(Clone, Copy)]
        struct Way {
            score: f32,
            /// The last piece on the way and where it starts.
            piece: u32,
            start: usize,
        }
        let text = self.normalizer.apply(text);
        let mut ways: Vec<Option<Way>> = vec![None; text.len() + 1];
        ways[0] = Some(Way { score: 0.0, piece: 0, start: 0 });
        let mut start = 0;
        while start < text.len() {
            // Every character is the end of some way, at least with an unknown one.
            let before = ways[start].map_or(0.0, |way| way.score);
            let mut offer = |end: usize, piece: u32, score: f32| {
                let score = before + score;
                if ways[end].is_none_or(|way| score > way.score) {
                    ways[end] = Some(Way { score, piece, start });
                }
            };
            let one = character(text[start]).min(text.len() - start);
            let mut is_covered = false;
            let mut end = start;
            while end < text.len() {
                end += character(text[end]);
                if end > text.len() || end - start > self.longest {
                    break;
                }
                let Some(id) = self.ids.get(&text[start..end]) else { continue };
                let piece = &self.pieces[*id as usize];
                let is_wanted = piece.kind == Kind::UserDefined;
                offer(end, *id, if is_wanted { (end - start) as f32 * self.highest - 0.1 } else { piece.score });
                is_covered |= end - start == one;
            }
            if !is_covered {
                offer(start + one, self.unknown, self.lowest - UNKNOWN_PENALTY);
            }
            start += one;
        }
        let mut ids = vec![];
        let mut end = text.len();
        while let Some(way) = ways[end].filter(|_| end > 0) {
            if way.piece == self.unknown && !self.bytes.is_empty() {
                ids.extend(text[way.start..end].iter().rev().map(|b| self.bytes[usize::from(*b)]));
            } else if way.piece != self.unknown || ids.last() != Some(&way.piece) {
                // Several unknown characters in a row are one unknown token.
                ids.push(way.piece);
            }
            end = way.start;
        }
        ids.reverse();
        ids
    }

    pub fn decode(&self, ids: &[u32]) -> String {
        let mut text = vec![];
        for piece in ids.iter().filter_map(|id| self.pieces.get(*id as usize).map(|piece| (id, piece))) {
            match piece {
                (_, Piece { kind: Kind::Control, .. }) => {}
                (_, Piece { kind: Kind::Unknown, .. }) => text.extend_from_slice(" \u{2047} ".as_bytes()),
                (id, Piece { kind: Kind::Byte, .. }) => text.push((id - self.bytes[0]) as u8),
                (_, piece) => text.extend_from_slice(piece.text.as_bytes()),
            }
        }
        let text = String::from_utf8_lossy(&text).replace(SPACE, " ");
        text.strip_prefix(' ').unwrap_or(&text).to_owned()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
        assert!(bytes.len() < 128);
        [&[number << 3 | 2, bytes.len() as u8], bytes].concat()
    }

    /// A `.spm` file with these pieces behind the end sign and the unknown token.
    pub fn model(words: &[(&str, f32)], with_bytes: bool) -> Vec<u8> {
        let piece = |text: &str, score: f32, kind: u8| {
            let numbers = [&[2 << 3 | 5][..], &score.to_le_bytes(), &[3 << 3, kind]].concat();
            field(1, &[field(1, text.as_bytes()), numbers].concat())
        };
        let mut model = [piece("</s>", 0.0, 3), piece("<unk>", 0.0, 2)].concat();
        words.iter().for_each(|(text, score)| model.extend(piece(text, *score, 1)));
        if with_bytes {
            (0..=255).for_each(|b| model.extend(piece(&format!("<0x{b:02X}>"), 0.0, 6)));
        }
        model.extend(field(2, &[3 << 3, 1]));
        model.extend(field(3, &[3 << 3, 1]));
        model
    }

    const WORDS: &[(&str, f32)] =
        &[("▁con", -2.0), ("▁c", -3.0), ("on", -3.0), ("▁đi", -2.5), ("▁", -4.0), ("đi", -9.0)];

    #[test]
    fn the_best_cut_wins() {
        let tokens = Tokens::read(&model(WORDS, false)).unwrap();
        assert_eq!(tokens.count(), 8);
        assert_eq!(tokens.encode("con đi"), [2, 5]);
        assert_eq!(tokens.encode("  con   đi "), [2, 5], "extra spaces do not count");
        assert_eq!(tokens.decode(&[2, 5, 0]), "con đi");
        assert_eq!(tokens.encode("con 雪雪 đi"), [2, 6, 1, 5], "unknown characters in a row are one token");
        assert!(tokens.encode("  ").is_empty());
    }

    #[test]
    fn unknown_characters_are_written_as_bytes() {
        let tokens = Tokens::read(&model(WORDS, true)).unwrap();
        let ids = tokens.encode("con雪");
        assert_eq!(ids[0], 2);
        assert_eq!(ids.len(), 1 + "雪".len());
        assert_eq!(tokens.decode(&ids), "con雪");
        // Half a character does not break the text.
        assert_eq!(tokens.decode(&ids[..3]), "con\u{FFFD}");
    }

    #[test]
    fn other_models_are_refused() {
        let whole = model(WORDS, false);
        assert!(Tokens::read(&whole[..whole.len() - 1]).is_none());
        let pairs = [whole.clone(), field(2, &[3 << 3, 2])].concat();
        assert!(Tokens::read(&pairs).is_none(), "a model that joins pairs");
        assert!(Tokens::read(&[]).is_none());
    }
}
