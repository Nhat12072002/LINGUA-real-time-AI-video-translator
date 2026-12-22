//! Capture of what the computer plays.
//!
//! One engine serves every source. It never looks at which website or player the
//! sound comes from.

mod stream;
mod wasapi_capture;

pub use stream::{CaptureControl, CaptureEvent, CaptureOutput, CaptureStream, Ready};
pub use wasapi_capture::WasapiCapture;

use lingua_types::{AppResult, AudioDevice, CaptureSource};

/// Source of 16 kHz mono audio.
pub trait AudioCapture: Send + Sync {
    /// Playback and recording devices that can be used right now.
    fn list_devices(&self) -> AppResult<Vec<AudioDevice>>;

    /// Starts capturing. Dropping the returned stream stops it and releases the device.
    fn start(&self, source: &CaptureSource) -> AppResult<CaptureStream>;
}
