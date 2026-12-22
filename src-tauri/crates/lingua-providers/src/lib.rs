//! Recognition, translation and speech providers.

pub mod contract;
pub mod deepl;
pub mod google;
pub mod http;
mod terms;

pub use contract::*;
