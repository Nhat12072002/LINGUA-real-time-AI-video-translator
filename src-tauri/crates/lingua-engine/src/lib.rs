//! The live translation pipeline.

mod board;
mod clock;
pub mod context;
pub mod language;
pub mod metrics;
mod network;
pub mod ports;
pub mod queue;
mod recordings;
pub mod speakers;
#[cfg(test)]
mod testing;
pub mod text;

pub use recordings::{Recording, Recordings};
