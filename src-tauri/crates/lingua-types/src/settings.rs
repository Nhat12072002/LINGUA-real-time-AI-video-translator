use crate::{CaptureSource, OriginalAudio, VoiceRef, VoiceTuning};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct GeneralSettings {
    pub theme: Theme,
    /// Code of the language in which LINGUA itself is shown. `None` is the language of Windows.
    pub interface_language: Option<String>,
    /// Set once the first-run setup is finished or skipped.
    pub setup_done: bool,
    pub close_to_tray: bool,
    /// Most recent first.
    pub recent_languages: Vec<String>,
    pub favorite_languages: Vec<String>,
}

/// The three results a session can produce. Each one can be switched on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct OutputFeatures {
    pub original_subtitles: bool,
    pub translated_subtitles: bool,
    pub voice: bool,
}

impl Default for OutputFeatures {
    fn default() -> Self {
        Self { original_subtitles: true, translated_subtitles: true, voice: false }
    }
}

/// The preset that a combination of [`OutputFeatures`] stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OperatingMode {
    LiveSubtitles,
    VoiceDubbing,
    SubtitlesAndVoice,
}

impl OutputFeatures {
    pub fn mode(&self) -> OperatingMode {
        match (self.voice, self.original_subtitles || self.translated_subtitles) {
            (true, true) => OperatingMode::SubtitlesAndVoice,
            (true, false) => OperatingMode::VoiceDubbing,
            (false, _) => OperatingMode::LiveSubtitles,
        }
    }

    pub fn preset(mode: OperatingMode) -> Self {
        match mode {
            OperatingMode::LiveSubtitles => Self { original_subtitles: true, translated_subtitles: true, voice: false },
            OperatingMode::VoiceDubbing => Self { original_subtitles: false, translated_subtitles: false, voice: true },
            OperatingMode::SubtitlesAndVoice => {
                Self { original_subtitles: true, translated_subtitles: true, voice: true }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AudioSettings {
    pub source: CaptureSource,
    /// Playback device for the translated voice. `None` follows the Windows default.
    pub output_device_id: Option<String>,
    pub original_audio: OriginalAudio,
    /// Volume factor for the original sound while ducked, 0 to 1.
    pub duck_level: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            source: CaptureSource::System,
            output_device_id: None,
            original_audio: OriginalAudio::Duck,
            duck_level: 0.2,
        }
    }
}

/// Which connection does a job, and with which model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ServiceChoice {
    pub connection_id: String,
    /// `None` uses the model configured on the connection, then its default.
    pub model: Option<String>,
}

impl ServiceChoice {
    pub fn local() -> Self {
        Self { connection_id: crate::LOCAL_CONNECTION_ID.into(), model: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LatencyMode {
    /// Short chunks, quick sentence cuts, little context.
    LowLatency,
    #[default]
    Balanced,
    /// Longer chunks, careful sentence cuts, more context.
    Accuracy,
}

impl LatencyMode {
    /// Whether LINGUA takes a voice that speaks nearly at once before one with a richer sound.
    pub fn prefers_fast_voices(self) -> bool {
        self != Self::Accuracy
    }

    /// Number of earlier lines for the translator, when the user wants so many of them in the balanced mode.
    pub fn context_lines(self, balanced: u32) -> usize {
        let count = match self {
            Self::LowLatency => balanced.div_ceil(2),
            Self::Balanced => balanced,
            Self::Accuracy => balanced * 2,
        };
        count as usize
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct RecognitionSettings {
    pub service: ServiceChoice,
    /// `None` detects the language automatically.
    pub source_language: Option<String>,
    pub latency_mode: LatencyMode,
    /// Voice detector threshold, 0.1 to 0.9. Lower hears quieter speech and more noise.
    pub voice_threshold: f32,
    /// Show the original text while a sentence is still being spoken.
    pub live_preview: bool,
    pub identify_speakers: bool,
}

impl Default for RecognitionSettings {
    fn default() -> Self {
        Self {
            service: ServiceChoice::local(),
            source_language: None,
            latency_mode: LatencyMode::Balanced,
            voice_threshold: 0.5,
            live_preview: true,
            identify_speakers: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TranslationStyle {
    #[default]
    Natural,
    Accurate,
    Cinematic,
    Casual,
    Formal,
    Literal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TranslationSettings {
    pub service: ServiceChoice,
    pub target_language: String,
    pub style: TranslationStyle,
    /// Number of previous lines sent along as context in the balanced mode. Low latency sends half as many,
    /// accuracy twice as many.
    pub context_lines: u32,
    pub use_glossary: bool,
}

impl Default for TranslationSettings {
    fn default() -> Self {
        Self {
            service: ServiceChoice::local(),
            target_language: "vi".into(),
            style: TranslationStyle::Natural,
            context_lines: 6,
            use_glossary: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DubbingSettings {
    pub service: ServiceChoice,
    /// Chosen voice per target language. A missing entry means automatic choice.
    pub voices: BTreeMap<String, VoiceRef>,
    /// Give every speaker a voice of their own.
    pub auto_assign: bool,
    pub tuning: VoiceTuning,
    /// Silence between two spoken lines.
    pub pause_ms: u32,
    /// Extra wait before a line is spoken.
    pub delay_ms: u32,
    /// Speak faster when the voice falls behind the video.
    pub catch_up: bool,
    /// A line that would start later than this after its original is dropped.
    pub max_lag_ms: u32,
}

impl Default for DubbingSettings {
    fn default() -> Self {
        Self {
            service: ServiceChoice::local(),
            voices: BTreeMap::new(),
            auto_assign: true,
            tuning: VoiceTuning::default(),
            pause_ms: 120,
            delay_ms: 0,
            catch_up: true,
            max_lag_ms: 12_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SubtitleAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SubtitleSettings {
    pub font_family: String,
    /// Logical pixels.
    pub font_size: u32,
    /// 300 to 900.
    pub font_weight: u16,
    pub text_color: String,
    pub original_color: String,
    pub outline_color: String,
    pub outline_width: f32,
    pub background_color: String,
    /// 0 to 1.
    pub background_opacity: f32,
    pub align: SubtitleAlign,
    /// Percent of the overlay width.
    pub max_width: u8,
    /// Lines of text per language, 1 to 4.
    pub max_lines: u8,
    /// Put the translation above the original.
    pub translation_first: bool,
    pub show_speakers: bool,
    /// Wait before a subtitle appears.
    pub delay_ms: u32,
    /// How long a subtitle stays when nobody speaks.
    pub hold_ms: u32,
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        Self {
            font_family: "Be Vietnam Pro".into(),
            font_size: 30,
            font_weight: 600,
            text_color: "#FFFFFF".into(),
            original_color: "#C9CEDA".into(),
            outline_color: "#000000".into(),
            outline_width: 1.5,
            background_color: "#0B0D12".into(),
            background_opacity: 0.55,
            align: SubtitleAlign::Center,
            max_width: 92,
            max_lines: 2,
            translation_first: true,
            show_speakers: false,
            delay_ms: 0,
            hold_ms: 5000,
        }
    }
}

/// Position and behaviour of the floating window. Physical pixels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct OverlaySettings {
    pub visible: bool,
    /// Fixes position and size.
    pub locked: bool,
    /// Lets the mouse reach the video below. Only active while locked.
    pub click_through: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self { visible: true, locked: false, click_through: false, x: None, y: None, width: None, height: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ShortcutAction {
    ToggleListening,
    ToggleDualSubtitles,
    ToggleOverlay,
    CycleMode,
    /// The way back when the overlay ignores the mouse.
    ToggleOverlayLock,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Shortcut {
    pub action: ShortcutAction,
    /// For example `Ctrl+Shift+S`. Empty switches the shortcut off.
    pub keys: String,
}

pub fn default_shortcuts() -> Vec<Shortcut> {
    [
        (ShortcutAction::ToggleListening, "Ctrl+Shift+S"),
        (ShortcutAction::ToggleDualSubtitles, "Ctrl+Shift+D"),
        (ShortcutAction::ToggleOverlay, "Ctrl+Shift+H"),
        (ShortcutAction::CycleMode, "Ctrl+Shift+M"),
        // Not L, which belongs to the software of AMD on every computer that has it.
        (ShortcutAction::ToggleOverlayLock, "Ctrl+Shift+K"),
    ]
    .into_iter()
    .map(|(action, keys)| Shortcut { action, keys: keys.into() })
    .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PerformanceSettings {
    /// CPU threads for local models. `None` picks a number that leaves room for the video.
    pub threads: Option<u8>,
    /// Keep local models in memory after a session, so that the next start is instant.
    pub keep_models_loaded: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self { threads: None, keep_models_loaded: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PrivacySettings {
    /// Keep transcripts after a session. Audio is never stored.
    pub save_history: bool,
    /// Delete sessions older than this many days. `None` keeps them.
    pub history_days: Option<u32>,
    /// Refuse every connection that would send data to the internet.
    pub local_only: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self { save_history: true, history_days: None, local_only: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Settings {
    pub general: GeneralSettings,
    pub features: OutputFeatures,
    pub audio: AudioSettings,
    pub recognition: RecognitionSettings,
    pub translation: TranslationSettings,
    pub dubbing: DubbingSettings,
    pub subtitles: SubtitleSettings,
    pub overlay: OverlaySettings,
    pub shortcuts: Vec<Shortcut>,
    pub performance: PerformanceSettings,
    pub privacy: PrivacySettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            general: Default::default(),
            features: Default::default(),
            audio: Default::default(),
            recognition: Default::default(),
            translation: Default::default(),
            dubbing: Default::default(),
            subtitles: Default::default(),
            overlay: Default::default(),
            shortcuts: default_shortcuts(),
            performance: Default::default(),
            privacy: Default::default(),
        }
    }
}

/// Replaces whole sections. A section that is `None` stays as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, optional_fields)]
pub struct SettingsPatch {
    pub general: Option<GeneralSettings>,
    pub features: Option<OutputFeatures>,
    pub audio: Option<AudioSettings>,
    pub recognition: Option<RecognitionSettings>,
    pub translation: Option<TranslationSettings>,
    pub dubbing: Option<DubbingSettings>,
    pub subtitles: Option<SubtitleSettings>,
    pub overlay: Option<OverlaySettings>,
    pub shortcuts: Option<Vec<Shortcut>>,
    pub performance: Option<PerformanceSettings>,
    pub privacy: Option<PrivacySettings>,
}

impl SettingsPatch {
    pub fn apply(self, to: &mut Settings) {
        macro_rules! merge {
            ($($field:ident),*) => { $( if let Some(v) = self.$field { to.$field = v; } )* };
        }
        merge!(
            general,
            features,
            audio,
            recognition,
            translation,
            dubbing,
            subtitles,
            overlay,
            shortcuts,
            performance,
            privacy
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_round_trip_through_features() {
        for mode in [OperatingMode::LiveSubtitles, OperatingMode::VoiceDubbing, OperatingMode::SubtitlesAndVoice] {
            assert_eq!(OutputFeatures::preset(mode).mode(), mode);
        }
    }

    #[test]
    fn the_mode_changes_the_context_but_never_adds_one() {
        let count = |balanced| {
            let modes = [LatencyMode::LowLatency, LatencyMode::Balanced, LatencyMode::Accuracy];
            modes.map(|mode| mode.context_lines(balanced))
        };
        assert_eq!([count(0), count(1), count(6)], [[0, 0, 0], [1, 1, 2], [3, 6, 12]]);
    }

    #[test]
    fn old_or_partial_settings_still_load() {
        let s: Settings = serde_json::from_str(r#"{"translation":{"targetLanguage":"ja"},"unknown":1}"#).unwrap();
        assert_eq!(s.translation.target_language, "ja");
        assert_eq!(s.translation.context_lines, 6);
        assert_eq!(s.shortcuts, default_shortcuts());
    }

    #[test]
    fn patch_touches_only_its_sections() {
        let mut s = Settings::default();
        let mut audio = s.audio.clone();
        audio.duck_level = 0.4;
        SettingsPatch { audio: Some(audio), ..Default::default() }.apply(&mut s);
        assert_eq!(s.audio.duck_level, 0.4);
        assert_eq!(s.subtitles, SubtitleSettings::default());
    }
}
