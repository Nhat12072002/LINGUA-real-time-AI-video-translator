//! Recognition, translation and speech providers.

mod accents;
pub mod azure;
mod cloud_voice;
pub mod contract;
pub mod deepl;
pub mod elevenlabs;
pub mod google;
pub mod http;
pub mod network;
pub mod openai;
pub mod prompt;
pub mod registry;
pub mod terms;
pub mod windows_voices;

pub use contract::*;
