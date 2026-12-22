//! Domain model shared by every LINGUA crate.
//!
//! These types are the contract between the audio engine, the providers, the
//! database, the Tauri shell and the React frontend. `cargo test -p lingua-types`
//! regenerates the TypeScript bindings in `src/types/bindings/`.
//!
//! Conventions
//! - Entity ids are UUID strings.
//! - `*_at` fields are Unix time in milliseconds.
//! - `*_ms` fields are durations or offsets in milliseconds. Transcript offsets
//!   count from the start of the session.
//! - Language codes are the ones listed in [`language::LANGUAGES`].

pub mod audio;
pub mod engine;
pub mod error;
pub mod glossary;
pub mod ipc;
pub mod language;
pub mod model;
pub mod provider;
pub mod secret;
pub mod session;
pub mod settings;
pub mod speaker;
pub mod transcript;
pub mod voice;

pub use audio::*;
pub use engine::*;
pub use error::*;
pub use glossary::*;
pub use ipc::*;
pub use language::*;
pub use model::*;
pub use provider::*;
pub use secret::Secret;
pub use session::*;
pub use settings::*;
pub use speaker::*;
pub use transcript::*;
pub use voice::*;
