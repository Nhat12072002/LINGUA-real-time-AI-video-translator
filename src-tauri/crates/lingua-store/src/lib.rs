//! Local database, credential storage and transcript export.
//!
//! All functions block. Async code calls them through `spawn_blocking`.

mod connections;
mod db;
mod glossary;
mod schema;
mod settings;
#[cfg(test)]
mod testing;
mod text;

pub use db::{Opened, Store};
