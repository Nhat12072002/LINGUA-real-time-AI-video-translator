use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DeviceKind {
    /// Speakers, headphones and every other output.
    Playback,
    /// Microphones and line inputs.
    Recording,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FormFactor {
    Speakers,
    Headphones,
    Headset,
    Display,
    Digital,
    LineOut,
    Microphone,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub form_factor: FormFactor,
    pub is_default: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

/// A running application that owns at least one Windows audio session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioApp {
    /// Root of the process tree. Capturing it covers all helper processes, which
    /// matters for browsers because their sound comes from a child process.
    pub process_id: u32,
    pub name: String,
    /// File name such as `chrome.exe`. Used to find the application again after a restart.
    pub executable: String,
    /// PNG data URL.
    pub icon: Option<String>,
    pub device_name: Option<String>,
    /// True while the application has an open, running stream.
    pub is_active: bool,
    /// Current peak level, 0 to 1.
    pub peak: f32,
    pub volume: f32,
    pub muted: bool,
}

/// What LINGUA listens to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum CaptureSource {
    /// Everything the computer plays, except LINGUA's own voice.
    #[default]
    System,
    /// One playback device.
    Device { device_id: String },
    /// One application, wherever it plays.
    Application { process_id: u32, executable: String, name: String },
    /// Opt-in. LINGUA never opens a microphone unless this is selected.
    Microphone { device_id: Option<String> },
}

/// What happens to the original sound while LINGUA speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OriginalAudio {
    Keep,
    /// Lower it only while a translated line is spoken.
    #[default]
    Duck,
    /// Silence it for the whole session.
    Mute,
}

/// Live meter data, sent about 20 times per second while a session runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioLevels {
    pub peak: f32,
    pub rms: f32,
    /// True while the voice detector hears speech.
    pub speech: bool,
    /// Peak of consecutive short slices since the previous message, oldest first.
    pub bars: Vec<f32>,
}
