//! What the engine needs from the outside. The application provides the real
//! parts, the tests provide fakes.

use async_trait::async_trait;
use lingua_audio::capture::{AudioCapture, CaptureControl, CaptureStream, WasapiCapture};
use lingua_audio::devices;
use lingua_audio::playback::{Player, PlayerEvent, VoiceLine};
use lingua_audio::volume::{OriginalVolume, VolumeTarget, Volumes};
use lingua_providers::{SoundJudge, SpeakerIdentifier, SpeechRecognizer, SpeechSynthesizer, Translator, VoiceDetector};
use lingua_types::{
    ActiveService, AppEvent, AppResult, AudioLevels, CaptureSource, Session, Settings, SpeakerProfile,
    TranscriptSegment,
};
use std::path::PathBuf;
use std::sync::Arc;

/// A provider that does one job, with its name for the user.
pub struct Service<T: ?Sized> {
    pub worker: Arc<T>,
    pub info: ActiveService,
}

impl<T: ?Sized> Clone for Service<T> {
    fn clone(&self) -> Self {
        Self { worker: self.worker.clone(), info: self.info.clone() }
    }
}

/// Creates the services that the settings ask for. No call may block or use the
/// network. Loading happens later in `prepare`.
#[async_trait]
pub trait Services: Send + Sync {
    fn recognizer(&self, settings: &Settings) -> AppResult<Service<dyn SpeechRecognizer>>;
    fn translator(&self, settings: &Settings) -> AppResult<Service<dyn Translator>>;
    /// A translator that is quick enough to translate a line again with every word. `None` when
    /// there is none for the languages of the settings.
    fn quick_translator(&self, settings: &Settings) -> Option<Service<dyn Translator>>;
    /// The voices for the target language of the settings.
    fn synthesizer(&self, settings: &Settings) -> AppResult<Service<dyn SpeechSynthesizer>>;
    fn voice_detector(&self, settings: &Settings) -> AppResult<Box<dyn VoiceDetector>>;
    /// Says whether somebody speaks in a line at all.
    fn sound_judge(&self) -> Arc<dyn SoundJudge>;
    /// `None` when speakers cannot be told apart, because the model is not there.
    fn speaker_identifier(&self, settings: &Settings) -> Option<Arc<dyn SpeakerIdentifier>>;
    /// Frees the memory of all models that were loaded. A service loads its model again when it is used.
    async fn release(&self);
}

/// Receives everything the windows should know.
///
/// Calls arrive in the order of the changes, from many threads. An implementation
/// hands the event over and returns. It must not call back into the engine.
pub trait Events: Send + Sync {
    fn event(&self, event: AppEvent);
    fn levels(&self, levels: AudioLevels);
}

/// Stores a session while it runs. The same rules as for [`Events`] apply.
pub trait Journal: Send + Sync {
    fn started(&self, session: &Session);
    /// Insert or update.
    fn segment(&self, segment: &TranscriptSegment);
    /// Insert or update.
    fn speaker(&self, speaker: &SpeakerProfile);
    fn speaker_removed(&self, id: &str);
    fn finished(&self, session: &Session);
}

/// The sound system of the computer.
pub trait Sound: Send + Sync {
    /// Blocks for a moment while the device opens.
    fn capture(&self, source: &CaptureSource) -> AppResult<CaptureStream>;
    /// The playback device Windows uses by default.
    fn default_playback(&self) -> Option<String>;
    /// Whether this playback device can be used right now.
    fn is_connected(&self, device_id: &str) -> bool;
    /// Blocks for a moment while the device opens.
    fn open_voice(
        &self,
        device_id: Option<String>,
        on_event: Box<dyn FnMut(PlayerEvent) + Send>,
    ) -> AppResult<Box<dyn VoiceOutput>>;
    fn original(&self, target: VolumeTarget, capture: Arc<CaptureControl>) -> Box<dyn OriginalSound>;
}

/// Plays translated lines.
pub trait VoiceOutput: Send + Sync {
    fn play(&self, line: VoiceLine);
    /// The current line goes on at this speed.
    fn set_speed(&self, speed: f32);
    /// Ends the current line and forgets the waiting ones.
    fn stop(&self);
    fn set_device(&self, device_id: Option<String>);
}

/// Volume of the applications LINGUA listens to. Dropping it restores the volume.
pub trait OriginalSound: Send + Sync {
    /// 1.0 is the volume the user had set.
    fn set_level(&self, level: f32);
}

/// Everything together.
#[derive(Clone)]
pub struct Ports {
    pub services: Arc<dyn Services>,
    pub events: Arc<dyn Events>,
    pub journal: Arc<dyn Journal>,
    pub sound: Arc<dyn Sound>,
}

/// The real sound system.
pub struct WindowsSound {
    volumes: Volumes,
}

impl WindowsSound {
    /// The journal is a file that remembers changed volumes, see [`lingua_audio::volume`].
    pub fn new(volume_journal: PathBuf) -> Self {
        Self { volumes: Volumes::new(volume_journal) }
    }
}

impl Sound for WindowsSound {
    fn capture(&self, source: &CaptureSource) -> AppResult<CaptureStream> {
        WasapiCapture.start(source)
    }

    fn default_playback(&self) -> Option<String> {
        devices::default_playback_id()
    }

    fn is_connected(&self, device_id: &str) -> bool {
        devices::is_connected(device_id)
    }

    fn open_voice(
        &self,
        device_id: Option<String>,
        on_event: Box<dyn FnMut(PlayerEvent) + Send>,
    ) -> AppResult<Box<dyn VoiceOutput>> {
        Ok(Box::new(Player::open(device_id, on_event)?))
    }

    fn original(&self, target: VolumeTarget, capture: Arc<CaptureControl>) -> Box<dyn OriginalSound> {
        Box::new(self.volumes.control(target, capture))
    }
}

impl VoiceOutput for Player {
    fn play(&self, line: VoiceLine) {
        self.play(line);
    }
    fn set_speed(&self, speed: f32) {
        self.set_speed(speed);
    }
    fn stop(&self) {
        self.stop();
    }
    fn set_device(&self, device_id: Option<String>) {
        self.set_device(device_id);
    }
}

impl OriginalSound for OriginalVolume {
    fn set_level(&self, level: f32) {
        self.set_level(level);
    }
}
