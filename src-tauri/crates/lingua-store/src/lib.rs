//! Local database, credential storage and transcript export.
//!
//! All functions block. Async code calls them through `spawn_blocking`.

mod connections;
pub mod credentials;
mod db;
pub mod export;
mod glossary;
mod schema;
mod segments;
mod sessions;
mod settings;
mod statistics;
#[cfg(test)]
mod testing;
mod text;

pub use credentials::{KeyStore, MemoryKeyStore, WindowsKeyStore};
pub use db::{Opened, Store};
