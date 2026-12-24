//! One small model with its dictionaries: text in, text out.
//!
//! The models are called students because they have learned from the translations of larger ones.

use super::file::File;
use super::network::{END, Network, Work};
use super::phrases::{self, Phrases};
use super::shortlist::Shortlist;
use super::tokens::Tokens;
use crate::sentences;
use flate2::bufread::GzDecoder;
use std::io::{Error, ErrorKind, Read as _, Result};
use std::path::Path;

/// The models know at most a few hundred tokens. Nobody says that much in one sentence.
const LONGEST: usize = 200;
/// So many frequent tokens are possible in every translation. The files say 50. That breaks lines
/// of one to four words, because their translations are not in the lists: "Im đi!" became "Shu in!".
const FREQUENT: usize = 4000;

pub struct Student {
    /// The language it reads.
    from: String,
    network: Network,
    source: Tokens,
    /// `None` when both languages share one vocabulary.
    target: Option<Tokens>,
    shortlist: Shortlist,
    phrases: Phrases,
    work: Work,
}

impl Student {
    /// Reads the packed files of one direction, for example `vien`, from the folder of a model.
    pub fn open(folder: &Path, direction: &str) -> Result<Self> {
        let read = |start: &str, end: &str| unpacked(&folder.join(format!("{start}.{direction}.{end}.gz")));
        let vocabularies = match read("vocab", "spm") {
            Err(error) if error.kind() == ErrorKind::NotFound => {
                (read("srcvocab", "spm")?, Some(read("trgvocab", "spm")?))
            }
            shared => (shared?, None),
        };
        let (model, shortlist) = (read("model", "intgemm.alphas.bin")?, read("lex.50.50", "s2t.bin")?);
        let student = Self::new(model, &shortlist, &vocabularies.0, vocabularies.1.as_deref())
            .ok_or_else(|| Error::new(ErrorKind::InvalidData, "not a model that LINGUA can use"))?;
        let from = direction.get(..2).unwrap_or_default().to_owned();
        Ok(Self { from, phrases: phrases::of(direction), ..student })
    }

    fn new(model: Vec<u8>, shortlist: &[u8], source: &[u8], target: Option<&[u8]>) -> Option<Self> {
        let network = Network::read(File::read(model)?)?;
        let source = Tokens::read(source)?;
        let target = match target {
            Some(target) => Some(Tokens::read(target)?),
            None => None,
        };
        let (from, to) = network.vocabularies();
        let shortlist = Shortlist::read(shortlist, from, to)?.allowing(FREQUENT.min(to));
        let fits = source.count() <= from && target.as_ref().unwrap_or(&source).count() <= to;
        let (from, work) = (String::new(), Work::default());
        fits.then_some(Self { from, network, source, target, shortlist, phrases: &[], work })
    }

    /// Translates sentence by sentence, because the models have never seen two at once and often
    /// forget one of them.
    pub fn translate(&mut self, text: &str) -> String {
        let mut result = String::new();
        for sentence in sentences::split(text, &self.from) {
            let translation = phrases::translate(self.phrases, sentence).unwrap_or_else(|| self.sentence(sentence));
            let translation = tidy(sentence, &translation);
            // Chinese and Japanese have no space between sentences.
            if !translation.is_empty() && !result.is_empty() && !result.ends_with(['。', '！', '？']) {
                result.push(' ');
            }
            result.push_str(translation);
        }
        result
    }

    fn sentence(&mut self, text: &str) -> String {
        let mut written = vec![];
        for part in self.source.encode(text).chunks(LONGEST) {
            written.extend(self.ids(&[part, &[END]].concat()));
        }
        self.target.as_ref().unwrap_or(&self.source).decode(&written)
    }

    fn ids(&mut self, sentence: &[u32]) -> Vec<u32> {
        let (_, target) = self.network.vocabularies();
        let possible = self.shortlist.choose(sentence, self.target.is_none(), target);
        self.network.translate(sentence, &possible, &mut self.work)
    }
}

/// The models have learned from subtitles as well, so some translations start with the dash of a
/// second speaker.
fn tidy<'a>(sentence: &str, translation: &'a str) -> &'a str {
    let translation = translation.trim();
    let is_dash = sentence.trim_start().starts_with(['-', '–', '—']);
    translation.strip_prefix("- ").filter(|_| !is_dash).unwrap_or(translation)
}

fn unpacked(file: &Path) -> Result<Vec<u8>> {
    let packed = std::fs::read(file)?;
    let mut content = Vec::with_capacity(2 * packed.len());
    GzDecoder::new(packed.as_slice()).read_to_end(&mut content)?;
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn a_dash_that_nobody_has_written_is_removed() {
        assert_eq!(tidy("Tôi biết.", "- I know."), "I know.");
        assert_eq!(tidy("- Tôi biết.", "- I know."), "- I know.");
        assert_eq!(tidy("Năm mươi.", "-50."), "-50.");
        assert_eq!(tidy("Ừ", "   "), "");
    }

    /// Another implementation has written these lines: SentencePiece the ids of the text, and a
    /// program in Python, which computes in the same way, the ids of the translation.
    /// Runs only when `LINGUA_TEST_MODELS` names a folder with one sub-folder for each model id.
    #[test]
    fn the_real_models_write_what_the_reference_writes() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let mut students = HashMap::new();
        for line in include_str!("reference.tsv").lines() {
            let [pack, direction, text, input, output, translation] = line.split('\t').collect::<Vec<_>>()[..] else {
                panic!("{line}")
            };
            let folder = Path::new(&models).join(pack);
            if !folder.exists() {
                continue;
            }
            let student: &mut Student =
                students.entry(direction).or_insert_with(|| Student::open(&folder, direction).unwrap());
            let ids = |text: &str| text.split(' ').map(|n| n.parse().unwrap()).collect::<Vec<u32>>();
            let sentence = [student.source.encode(text), vec![END]].concat();
            assert_eq!(sentence, ids(input), "{text}");
            assert_eq!(student.ids(&sentence), ids(output), "{text}");
            assert_eq!(student.sentence(text), translation);
        }
        println!("{} models were compared", students.len());
    }
}
