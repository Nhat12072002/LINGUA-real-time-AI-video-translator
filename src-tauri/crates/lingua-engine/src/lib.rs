//! The live translation pipeline.
//!
//! [`Engine`] is the entrance. It knows its surroundings only through [`ports`],
//! so everything in here is tested without a sound card, a network or a model.

mod board;
mod clock;
pub mod context;
mod detect;
mod engine;
pub mod language;
pub mod metrics;
mod network;
pub mod ports;
mod priority;
pub mod queue;
mod recordings;
mod session;
pub mod speakers;
#[cfg(test)]
mod testing;
pub mod text;

pub use engine::Engine;
pub use recordings::{Recording, Recordings};
pub use session::Renewal;
