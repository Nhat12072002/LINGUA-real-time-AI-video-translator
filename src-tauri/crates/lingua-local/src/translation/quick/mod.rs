//! Quick translation with the small models that Firefox uses for web pages.
//!
//! A model knows one direction between English and another language. It needs one core and a few
//! milliseconds for a sentence, so that a line can be translated again with every word that is said.

mod file;
mod network;
mod phrases;
mod product;
mod shortlist;
mod student;
mod tokens;
mod translator;

pub use translator::{ENGLISH, QuickTranslator, Students, connects};
