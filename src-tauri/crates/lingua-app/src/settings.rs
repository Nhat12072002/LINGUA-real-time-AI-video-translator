//! Settings: checked, stored and carried into everything that depends on them.

use crate::App;
use lingua_engine::ports::{Events, Journal as _};
use lingua_types::{
    AppError, AppEvent, AppResult, EngineState, ErrorCode, LOCAL_CONNECTION_ID, OutputFeatures, ServiceKind, Settings,
    SettingsPatch, Shortcut, SubtitleSettings, default_shortcuts, find_language,
};
use std::collections::HashSet;

const MOST_RECENT_LANGUAGES: usize = 12;
const LONGEST_FONT_NAME: usize = 100;

impl App {
    pub fn settings(&self) -> Settings {
        self.0.settings.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub async fn update_settings(&self, patch: SettingsPatch) -> AppResult<Settings> {
        self.change_settings(|settings| patch.apply(settings)).await
    }

    /// Changes the latest settings, so that two changes at the same time do not undo each other.
    pub async fn change_settings(&self, edit: impl FnOnce(&mut Settings)) -> AppResult<Settings> {
        let _change = self.0.changes.lock().await;
        let mut settings = self.settings();
        edit(&mut settings);
        self.adopt(settings).await
    }

    /// The settings after a change, or why it is not possible. Nothing is stored.
    pub fn check_settings(&self, edit: impl FnOnce(&mut Settings)) -> AppResult<Settings> {
        let mut settings = self.settings();
        edit(&mut settings);
        self.tidy(&mut settings)?;
        Ok(settings)
    }

    fn tidy(&self, settings: &mut Settings) -> AppResult<()> {
        tidy(settings, &self.0.desk.connections().into_iter().map(|c| c.id).collect())
    }

    /// Back to the beginning, but the user does not have to go through the setup again.
    pub async fn reset_settings(&self) -> AppResult<Settings> {
        self.change_settings(|settings| {
            let setup_done = settings.general.setup_done;
            *settings = Settings::default();
            settings.general.setup_done = setup_done;
        })
        .await
    }

    /// Checks, stores and applies new settings. The caller holds `changes`.
    pub(crate) async fn adopt(&self, mut settings: Settings) -> AppResult<Settings> {
        self.tidy(&mut settings)?;
        let old = self.settings();
        if settings == old {
            return Ok(settings);
        }
        let stored = settings.clone();
        self.with_store(move |store| store.save_settings(&stored)).await?;
        *self.0.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings.clone();

        self.configure_models(&settings);
        self.0.engine.apply(&settings);
        if settings.privacy != old.privacy {
            self.0.journal.set_privacy(settings.privacy.clone());
            if settings.privacy.save_history && !old.privacy.save_history {
                self.store_running_session();
            }
        }
        self.0.outbox.event(AppEvent::Settings { settings: settings.clone() });
        Ok(settings)
    }

    /// Lets go of models that no job needs any more.
    pub(crate) fn configure_models(&self, settings: &Settings) {
        let runtime = &self.0.desk.runtime;
        runtime.set_threads(settings.performance.threads);
        let voice = settings.dubbing.voices.get(&settings.translation.target_language);
        let speaker = voice.map_or(&settings.dubbing.service.connection_id, |v| &v.connection_id);
        let jobs: Vec<ServiceKind> = [
            (ServiceKind::Recognition, &settings.recognition.service.connection_id),
            (ServiceKind::Translation, &settings.translation.service.connection_id),
            (ServiceKind::Speech, speaker),
        ]
        .into_iter()
        .filter(|(_, connection)| *connection == LOCAL_CONNECTION_ID)
        .map(|(job, _)| job)
        .collect();
        runtime.keep_only(&jobs);
    }

    /// The history was switched on in the middle of a session, so its first lines are added now.
    fn store_running_session(&self) {
        if !matches!(self.0.engine.status().state, EngineState::Listening | EngineState::Stopping) {
            return;
        }
        self.0.engine.speakers().iter().for_each(|speaker| self.0.journal.speaker(speaker));
        self.0.engine.segments().iter().for_each(|line| self.0.journal.segment(line));
    }
}

/// Brings every value into its range. Refuses what cannot be repaired without guessing.
pub(crate) fn tidy(settings: &mut Settings, connections: &HashSet<String>) -> AppResult<()> {
    let invalid = |message: String| AppError::new(ErrorCode::InvalidInput, message);

    let target = &mut settings.translation.target_language;
    *target = find_language(target)
        .ok_or_else(|| invalid(format!("LINGUA does not know the language \"{target}\".")))?
        .code
        .into();
    if let Some(source) = &mut settings.recognition.source_language {
        *source = find_language(source)
            .ok_or_else(|| invalid(format!("LINGUA does not know the language \"{source}\".")))?
            .code
            .into();
    }
    let voices = settings.dubbing.voices.values().map(|v| &v.connection_id);
    let services = [&settings.recognition.service, &settings.translation.service, &settings.dubbing.service];
    if services.into_iter().map(|s| &s.connection_id).chain(voices).any(|id| !connections.contains(id)) {
        return Err(AppError::new(ErrorCode::NotFound, "The selected provider no longer exists."));
    }
    if settings.features == (OutputFeatures { original_subtitles: false, translated_subtitles: false, voice: false }) {
        return Err(invalid("At least subtitles or the voice must stay switched on.".into()));
    }

    let general = &mut settings.general;
    for (list, limit) in
        [(&mut general.recent_languages, MOST_RECENT_LANGUAGES), (&mut general.favorite_languages, usize::MAX)]
    {
        let mut seen = HashSet::new();
        list.retain(|code| find_language(code).is_some() && seen.insert(code.clone()));
        list.truncate(limit);
    }

    settings.audio.duck_level = settings.audio.duck_level.clamp(0.0, 1.0);
    settings.recognition.voice_threshold = settings.recognition.voice_threshold.clamp(0.1, 0.9);
    settings.translation.context_lines = settings.translation.context_lines.min(20);

    let dubbing = &mut settings.dubbing;
    dubbing.voices.retain(|language, _| find_language(language).is_some());
    dubbing.tuning.speed = dubbing.tuning.speed.clamp(0.5, 2.0);
    dubbing.tuning.pitch = dubbing.tuning.pitch.clamp(-6.0, 6.0);
    dubbing.tuning.volume = dubbing.tuning.volume.clamp(0.0, 1.5);
    dubbing.tuning.stability = dubbing.tuning.stability.clamp(0.0, 1.0);
    dubbing.tuning.similarity = dubbing.tuning.similarity.clamp(0.0, 1.0);
    dubbing.pause_ms = dubbing.pause_ms.min(3_000);
    dubbing.delay_ms = dubbing.delay_ms.min(10_000);
    dubbing.max_lag_ms = dubbing.max_lag_ms.clamp(2_000, 60_000);

    tidy_subtitles(&mut settings.subtitles);
    if let Some(threads) = &mut settings.performance.threads {
        let most = std::thread::available_parallelism().map_or(8, |n| n.get()).min(64) as u8;
        *threads = (*threads).clamp(1, most);
    }
    settings.privacy.history_days = settings.privacy.history_days.filter(|days| *days > 0);
    settings.shortcuts = complete(std::mem::take(&mut settings.shortcuts))?;
    Ok(())
}

fn tidy_subtitles(subtitles: &mut SubtitleSettings) {
    let default = SubtitleSettings::default();
    let is_color = |c: &str| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|c| c.is_ascii_hexdigit());
    for (color, fallback) in [
        (&mut subtitles.text_color, default.text_color),
        (&mut subtitles.original_color, default.original_color),
        (&mut subtitles.outline_color, default.outline_color),
        (&mut subtitles.background_color, default.background_color),
    ] {
        if !is_color(color) {
            *color = fallback;
        }
    }
    let font: String = subtitles.font_family.chars().filter(|c| !c.is_control()).take(LONGEST_FONT_NAME).collect();
    subtitles.font_family = if font.trim().is_empty() { default.font_family } else { font.trim().to_owned() };
    subtitles.font_size = subtitles.font_size.clamp(12, 120);
    subtitles.font_weight = subtitles.font_weight.clamp(300, 900);
    subtitles.outline_width = subtitles.outline_width.clamp(0.0, 10.0);
    subtitles.background_opacity = subtitles.background_opacity.clamp(0.0, 1.0);
    subtitles.max_width = subtitles.max_width.clamp(30, 100);
    subtitles.max_lines = subtitles.max_lines.clamp(1, 4);
    subtitles.delay_ms = subtitles.delay_ms.min(10_000);
    subtitles.hold_ms = subtitles.hold_ms.clamp(500, 60_000);
}

/// One entry for every action. A shortcut that is new in this version gives way to what the user has chosen.
fn complete(chosen: Vec<Shortcut>) -> AppResult<Vec<Shortcut>> {
    let mut used = HashSet::new();
    let mut find = |default: &Shortcut| -> AppResult<Option<Shortcut>> {
        let Some(shortcut) = chosen.iter().find(|s| s.action == default.action) else { return Ok(None) };
        let keys: String = shortcut.keys.split_whitespace().collect();
        if !keys.is_empty() && !used.insert(keys.to_lowercase()) {
            return Err(AppError::new(ErrorCode::InvalidInput, format!("{keys} is already used for another action.")));
        }
        Ok(Some(Shortcut { action: shortcut.action, keys }))
    };
    let defaults = default_shortcuts();
    let known = defaults.iter().map(&mut find).collect::<AppResult<Vec<_>>>()?;
    let missing = |default: &Shortcut| {
        let keys = if used.contains(&default.keys.to_lowercase()) { String::new() } else { default.keys.clone() };
        Shortcut { action: default.action, keys }
    };
    Ok(known
        .into_iter()
        .zip(&defaults)
        .map(|(shortcut, default)| shortcut.unwrap_or_else(|| missing(default)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::{ServiceChoice, ShortcutAction, VoiceRef};

    fn connections() -> HashSet<String> {
        ["local", "windows"].map(String::from).into()
    }

    fn tidied(edit: impl FnOnce(&mut Settings)) -> AppResult<Settings> {
        let mut settings = Settings::default();
        edit(&mut settings);
        tidy(&mut settings, &connections()).map(|()| settings)
    }

    #[test]
    fn the_defaults_need_no_repair() {
        assert_eq!(tidied(|_| {}).unwrap(), Settings::default());
    }

    #[test]
    fn values_out_of_range_are_brought_back() {
        let tidy = tidied(|s| {
            s.audio.duck_level = 7.0;
            s.recognition.voice_threshold = 0.0;
            s.recognition.source_language = Some("EN".into());
            s.dubbing.tuning.speed = 9.0;
            s.dubbing.tuning.pitch = -40.0;
            s.subtitles.font_size = 4_000;
            s.subtitles.text_color = "red; background: url(x)".into();
            s.subtitles.font_family = "  ".into();
            s.performance.threads = Some(0);
            s.privacy.history_days = Some(0);
            s.general.recent_languages = vec!["vi".into(), "xx".into(), "vi".into(), "ja".into()];
        })
        .unwrap();
        assert_eq!((tidy.audio.duck_level, tidy.recognition.voice_threshold), (1.0, 0.1));
        assert_eq!(tidy.recognition.source_language.as_deref(), Some("en"));
        assert_eq!((tidy.dubbing.tuning.speed, tidy.dubbing.tuning.pitch), (2.0, -6.0));
        assert_eq!((tidy.subtitles.font_size, tidy.subtitles.text_color.as_str()), (120, "#FFFFFF"));
        assert_eq!(tidy.subtitles.font_family, SubtitleSettings::default().font_family);
        assert_eq!((tidy.performance.threads, tidy.privacy.history_days), (Some(1), None));
        assert_eq!(tidy.general.recent_languages, ["vi", "ja"]);
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let code = |edit: fn(&mut Settings)| tidied(edit).unwrap_err().code;
        assert_eq!(code(|s| s.translation.target_language = "klingon".into()), ErrorCode::InvalidInput);
        assert_eq!(code(|s| s.recognition.source_language = Some(String::new())), ErrorCode::InvalidInput);
        assert_eq!(
            code(|s| s.translation.service = ServiceChoice { connection_id: "gone".into(), model: None }),
            ErrorCode::NotFound
        );
        assert_eq!(
            code(|s| {
                let voice = VoiceRef { connection_id: "gone".into(), voice_id: "a".into() };
                s.dubbing.voices.insert("vi".into(), voice);
            }),
            ErrorCode::NotFound
        );
        assert_eq!(
            code(|s| {
                s.features = OutputFeatures { original_subtitles: false, translated_subtitles: false, voice: false };
            }),
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn every_action_has_one_shortcut() {
        let keys = |s: &Settings, action| s.shortcuts.iter().find(|s| s.action == action).unwrap().keys.clone();
        // An older version knew fewer actions, and the user has given one of the new keys to another action.
        let tidy = tidied(|s| {
            s.shortcuts = vec![
                Shortcut { action: ShortcutAction::ToggleListening, keys: "Ctrl + Shift + L".into() },
                Shortcut { action: ShortcutAction::CycleMode, keys: String::new() },
            ];
        })
        .unwrap();
        assert_eq!(tidy.shortcuts.len(), default_shortcuts().len());
        assert_eq!(keys(&tidy, ShortcutAction::ToggleListening), "Ctrl+Shift+L");
        assert_eq!(keys(&tidy, ShortcutAction::ToggleOverlayLock), "");
        assert_eq!(keys(&tidy, ShortcutAction::CycleMode), "");
        assert_eq!(keys(&tidy, ShortcutAction::ToggleOverlay), "Ctrl+Shift+H");

        let twice = tidied(|s| s.shortcuts[1].keys = "ctrl+shift+s".into()).unwrap_err();
        assert_eq!(twice.message, "ctrl+shift+s is already used for another action.");
    }
}
