//! What shortcuts and the menu in the notification area do.

use crate::overlay::{self, Overlay};
use crate::shortcuts;
use lingua_app::App;
use lingua_types::{AppEvent, AppResult, EngineState, OperatingMode, OutputFeatures, Settings, ShortcutAction};
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};

/// The subtitles that were on last. Without them, the way back from the voice alone could only guess.
pub struct LastSubtitles(Mutex<OutputFeatures>);

impl LastSubtitles {
    pub fn new(settings: &Settings) -> Self {
        let last = Self(Mutex::new(OutputFeatures::default()));
        last.remember(settings.features);
        last
    }

    pub fn follow(&self, event: &AppEvent) {
        if let AppEvent::Settings { settings } = event {
            self.remember(settings.features);
        }
    }

    fn remember(&self, features: OutputFeatures) {
        if overlay::has_subtitles(features) {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = features;
        }
    }

    fn get(&self) -> OutputFeatures {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn on_shortcut(handle: &AppHandle, action: ShortcutAction) {
    let (app, overlay) = (handle.state::<App>(), handle.state::<Overlay>());
    if action == ShortcutAction::ToggleOverlay && overlay.stay() {
        // The window is still there and says that these keys bring the subtitles back. Switching would hide it.
        return;
    }
    if action == ShortcutAction::ToggleOverlay && is_hidden_anyway(app.status().state, &app.settings()) {
        // The window comes for a while, so that the user sees what the shortcut is for.
        overlay.toggle();
    } else {
        run(handle, action);
    }
}

/// The subtitle window is switched on, but there is nothing to show. Nobody would notice that the shortcut
/// switches it off, and the next session would have no subtitles.
fn is_hidden_anyway(state: EngineState, settings: &Settings) -> bool {
    let is_shown = overlay::is_session(state) && overlay::has_subtitles(settings.features);
    settings.overlay.visible && !is_shown
}

pub fn run(handle: &AppHandle, action: ShortcutAction) {
    let handle = handle.clone();
    let app = handle.state::<App>().inner().clone();
    let last = handle.state::<LastSubtitles>().get();
    tauri::async_runtime::spawn(async move {
        let done: AppResult<()> = match action {
            ShortcutAction::ToggleListening => app.toggle_session().await.map(drop),
            action => app.change_settings(|settings| switch(settings, action, last)).await.map(drop),
        };
        if let Err(error) = done {
            shortcuts::report(&handle, "That did not work", &error);
        }
    });
}

fn switch(settings: &mut Settings, action: ShortcutAction, last: OutputFeatures) {
    let (features, overlay) = (&mut settings.features, &mut settings.overlay);
    match action {
        ShortcutAction::ToggleListening => {}
        ShortcutAction::ToggleDualSubtitles => {
            let is_dual = features.original_subtitles && features.translated_subtitles;
            (features.original_subtitles, features.translated_subtitles) = (!is_dual, true);
        }
        ShortcutAction::ToggleOverlay => overlay.visible = !overlay.visible,
        ShortcutAction::CycleMode => *features = next_mode(*features, last),
        ShortcutAction::ToggleOverlayLock => overlay.locked = !overlay.locked,
    }
}

/// A user who reads only the translation finds it like that in every mode.
fn next_mode(features: OutputFeatures, last: OutputFeatures) -> OutputFeatures {
    match features.mode() {
        OperatingMode::LiveSubtitles => OutputFeatures::preset(OperatingMode::VoiceDubbing),
        OperatingMode::VoiceDubbing => OutputFeatures { voice: true, ..last },
        OperatingMode::SubtitlesAndVoice => OutputFeatures { voice: false, ..features },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(actions: &[ShortcutAction]) -> Settings {
        let mut settings = Settings::default();
        let last = LastSubtitles::new(&settings);
        for action in actions {
            switch(&mut settings, *action, last.get());
            last.follow(&AppEvent::Settings { settings: settings.clone() });
        }
        settings
    }

    #[test]
    fn the_shortcut_does_not_switch_the_next_subtitles_off_unseen() {
        let mut settings = Settings::default();
        assert!(is_hidden_anyway(EngineState::Idle, &settings));
        assert!(is_hidden_anyway(EngineState::Failed, &settings));
        assert!(!is_hidden_anyway(EngineState::Listening, &settings));
        settings.features = OutputFeatures::preset(OperatingMode::VoiceDubbing);
        assert!(is_hidden_anyway(EngineState::Listening, &settings));
        // Whoever has switched the window off gets it back with the same keys.
        settings.overlay.visible = false;
        assert!(!is_hidden_anyway(EngineState::Idle, &settings));
    }

    #[test]
    fn dual_subtitles_become_a_translation_and_come_back() {
        use ShortcutAction::ToggleDualSubtitles as Toggle;
        let shown = |s: &Settings| (s.features.original_subtitles, s.features.translated_subtitles);
        assert_eq!(shown(&after(&[Toggle])), (false, true));
        assert_eq!(shown(&after(&[Toggle, Toggle])), (true, true));
        assert_eq!(shown(&after(&[ShortcutAction::CycleMode, Toggle])), (true, true));
    }

    #[test]
    fn the_mode_goes_round_and_keeps_the_choice_of_subtitles() {
        use ShortcutAction::{CycleMode, ToggleDualSubtitles};
        let modes: Vec<_> = (0..4).map(|n| after(&vec![CycleMode; n]).features.mode()).collect();
        use OperatingMode::{LiveSubtitles, SubtitlesAndVoice, VoiceDubbing};
        assert_eq!(modes, [LiveSubtitles, VoiceDubbing, SubtitlesAndVoice, LiveSubtitles]);
        let translation = OutputFeatures { original_subtitles: false, translated_subtitles: true, voice: false };
        assert_eq!(after(&[CycleMode, CycleMode, ToggleDualSubtitles, CycleMode]).features, translation);
        assert_eq!(after(&[ToggleDualSubtitles, CycleMode, CycleMode, CycleMode]).features, translation);
    }

    #[test]
    fn both_subtitles_come_when_nobody_knows_what_the_user_reads() {
        let voice = OutputFeatures::preset(OperatingMode::VoiceDubbing);
        let last = LastSubtitles::new(&Settings { features: voice, ..Default::default() });
        assert_eq!(next_mode(voice, last.get()), OutputFeatures::preset(OperatingMode::SubtitlesAndVoice));
    }
}
