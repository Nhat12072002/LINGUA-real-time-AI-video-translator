//! What shortcuts and the menu in the notification area do.

use crate::overlay::{self, Overlay};
use crate::shortcuts;
use lingua_app::App;
use lingua_types::{AppResult, EngineState, OperatingMode, OutputFeatures, Settings, ShortcutAction};
use tauri::{AppHandle, Manager};

pub fn on_shortcut(handle: &AppHandle, action: ShortcutAction) {
    let app = handle.state::<App>();
    if action == ShortcutAction::ToggleOverlay && is_hidden_anyway(app.status().state, &app.settings()) {
        // The window comes for a while, so that the user sees what the shortcut is for.
        handle.state::<Overlay>().toggle();
    } else {
        run(handle, action);
    }
}

/// The subtitle window is switched on, but there is nothing to show. Nobody would notice that the shortcut
/// switches it off, and the next session would have no subtitles.
fn is_hidden_anyway(state: EngineState, settings: &Settings) -> bool {
    let features = settings.features;
    let has_subtitles = features.original_subtitles || features.translated_subtitles;
    settings.overlay.visible && !(overlay::is_session(state) && has_subtitles)
}

pub fn run(handle: &AppHandle, action: ShortcutAction) {
    let handle = handle.clone();
    let app = handle.state::<App>().inner().clone();
    tauri::async_runtime::spawn(async move {
        let done: AppResult<()> = match action {
            ShortcutAction::ToggleListening => app.toggle_session().await.map(drop),
            action => app.change_settings(|settings| switch(settings, action)).await.map(drop),
        };
        if let Err(error) = done {
            shortcuts::report(&handle, "That did not work", &error);
        }
    });
}

fn switch(settings: &mut Settings, action: ShortcutAction) {
    let (features, overlay) = (&mut settings.features, &mut settings.overlay);
    match action {
        ShortcutAction::ToggleListening => {}
        ShortcutAction::ToggleDualSubtitles => {
            let is_dual = features.original_subtitles && features.translated_subtitles;
            (features.original_subtitles, features.translated_subtitles) = (!is_dual, true);
        }
        ShortcutAction::ToggleOverlay => overlay.visible = !overlay.visible,
        ShortcutAction::CycleMode => *features = next_mode(*features),
        ShortcutAction::ToggleOverlayLock => overlay.locked = !overlay.locked,
    }
}

/// A user who reads only the translation keeps it that way.
fn next_mode(features: OutputFeatures) -> OutputFeatures {
    let next = match features.mode() {
        OperatingMode::LiveSubtitles => OperatingMode::VoiceDubbing,
        OperatingMode::VoiceDubbing => OperatingMode::SubtitlesAndVoice,
        OperatingMode::SubtitlesAndVoice => OperatingMode::LiveSubtitles,
    };
    let had_subtitles = features.original_subtitles || features.translated_subtitles;
    let wants_subtitles = next != OperatingMode::VoiceDubbing;
    if had_subtitles && wants_subtitles {
        return OutputFeatures { voice: next == OperatingMode::SubtitlesAndVoice, ..features };
    }
    OutputFeatures::preset(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(actions: &[ShortcutAction]) -> Settings {
        let mut settings = Settings::default();
        actions.iter().for_each(|action| switch(&mut settings, *action));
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
        let both = after(&[CycleMode, CycleMode, ToggleDualSubtitles, CycleMode]);
        assert_eq!(
            both.features,
            OutputFeatures { original_subtitles: false, translated_subtitles: true, voice: false }
        );
    }
}
