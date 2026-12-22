//! Audio engine: capture, analysis, playback and per-application volume.

pub mod app_identity;
pub mod capture;
mod com;
pub mod devices;
pub mod dsp;
pub mod playback;
pub mod process;
pub mod sessions;
pub mod volume;
