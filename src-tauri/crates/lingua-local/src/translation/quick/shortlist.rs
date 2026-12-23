//! Which tokens can appear in the translation of a token. The model only has to choose between
//! these, a few hundred instead of all.

use super::product::OUTPUTS;

const MAGIC: u64 = 0xF11A_48D5_0134_17F5;

pub struct Shortlist {
    /// The first tokens of the target language are the most frequent ones. They are always possible.
    frequent: usize,
    /// Where the list of a source token starts and the one before it ends.
    starts: Vec<usize>,
    lists: Vec<u32>,
}

impl Shortlist {
    /// `source` and `target` are the numbers of tokens of the languages.
    pub fn read(data: &[u8], source: usize, target: usize) -> Option<Self> {
        let (head, rest) = data.split_at_checked(6 * 8)?;
        let numbers = |bytes: &[u8]| -> Vec<u64> {
            bytes.as_chunks::<8>().0.iter().map(|&bytes| u64::from_le_bytes(bytes)).collect()
        };
        let [magic, _checksum, frequent, _best, starts, entries] = numbers(head)[..] else { return None };
        if magic != MAGIC {
            return None;
        }
        let (starts, lists) = rest.split_at_checked(usize::try_from(starts).ok()?.checked_mul(8)?)?;
        let starts: Vec<usize> = numbers(starts).into_iter().map(|s| s as usize).collect();
        let lists = lists.get(..usize::try_from(entries).ok()?.checked_mul(4)?)?;
        let lists: Vec<u32> = lists.as_chunks::<4>().0.iter().map(|&bytes| u32::from_le_bytes(bytes)).collect();
        let is_valid = starts.len() > source
            && starts.is_sorted()
            && starts.last().is_some_and(|end| *end <= lists.len())
            && lists.iter().all(|id| (*id as usize) < target);
        is_valid.then_some(Self { frequent: (frequent as usize).min(target), starts, lists })
    }

    /// Makes at least the first `frequent` tokens of the target language always possible.
    pub fn allowing(self, frequent: usize) -> Self {
        Self { frequent: self.frequent.max(frequent), ..self }
    }

    /// The possible tokens for a sentence in ascending order. With `one_vocabulary` for both
    /// languages, the words of the sentence can also stay as they are, for example names.
    pub fn choose(&self, sentence: &[u32], one_vocabulary: bool, target: usize) -> Vec<u32> {
        let mut possible = vec![false; target];
        possible[..self.frequent].fill(true);
        for id in sentence.iter().map(|id| *id as usize) {
            if one_vocabulary {
                possible[id] = true;
            }
            self.lists[self.starts[id]..self.starts[id + 1]].iter().for_each(|id| possible[*id as usize] = true);
        }
        // The products need full groups.
        let mut missing = possible.iter().filter(|p| **p).count().wrapping_neg() % OUTPUTS;
        for other in possible.iter_mut().filter(|p| !**p) {
            if missing == 0 {
                break;
            }
            (*other, missing) = (true, missing - 1);
        }
        (0..target as u32).filter(|id| possible[*id as usize]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(starts: &[u64], lists: &[u32]) -> Vec<u8> {
        let head = [MAGIC, 0, 2, 2, starts.len() as u64, lists.len() as u64];
        let numbers = head.iter().chain(starts).flat_map(|n| n.to_le_bytes());
        numbers.chain(lists.iter().flat_map(|n| n.to_le_bytes())).collect()
    }

    #[test]
    fn a_sentence_brings_the_translations_of_its_tokens() {
        let shortlist = Shortlist::read(&file(&[0, 0, 2, 3, 3], &[9, 20, 15]), 4, 40).unwrap();
        // Two frequent ones, the lists of 1 and 2, and three to fill the group.
        assert_eq!(shortlist.choose(&[1, 2], false, 40), [0, 1, 2, 3, 4, 9, 15, 20]);
        assert_eq!(shortlist.choose(&[1, 3], true, 40), [0, 1, 2, 3, 4, 5, 9, 20]);
        assert_eq!(shortlist.choose(&[], false, 40).len(), 8);
        // Seven frequent ones, the list of 1, and seven to fill the group.
        let with_more = shortlist.allowing(7).choose(&[1], false, 40);
        assert_eq!(with_more, (0..15).chain([20]).collect::<Vec<_>>());
    }

    #[test]
    fn lists_that_do_not_fit_the_languages_are_refused() {
        let starts = [0, 1, 2];
        assert!(Shortlist::read(&file(&starts, &[5, 6]), 2, 8).is_some());
        assert!(Shortlist::read(&file(&starts, &[5, 6]), 3, 8).is_none(), "a token without a list");
        assert!(Shortlist::read(&file(&starts, &[5, 8]), 2, 8).is_none(), "a translation that does not exist");
        assert!(Shortlist::read(&file(&[0, 3, 2], &[5, 6]), 2, 8).is_none());
        assert!(Shortlist::read(&file(&starts, &[5, 6])[..70], 2, 8).is_none());
        assert!(Shortlist::read(b"something else", 2, 8).is_none());
    }
}
