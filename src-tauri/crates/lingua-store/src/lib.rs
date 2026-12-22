//! Local database, credential storage and transcript export.
//!
//! All functions block. Async code calls them through `spawn_blocking`.

mod db;
mod schema;
mod settings;
#[cfg(test)]
mod testing;

pub use db::{Opened, Store};
