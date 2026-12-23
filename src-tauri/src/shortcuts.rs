//! Keyboard shortcuts that work in every program.

use crate::{actions, main_window};
use lingua_app::App;
use lingua_types::{AppError, AppResult, ErrorCode, Notice, NoticeLevel, Shortcut, ShortcutAction};
use std::sync::{Mutex, PoisonError};
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, Modifiers, Shortcut as Keys, ShortcutState};

/// The keys that Windows reports to LINGUA at the moment.
#[derive(Default)]
pub struct Shortcuts(Mutex<Vec<(ShortcutAction, Keys)>>);

pub fn plugin() -> TauriPlugin<Wry> {
    let builder = Builder::new().with_handler(|handle, pressed, event| {
        if event.state != ShortcutState::Pressed {
            return;
        }
        let state = handle.state::<Shortcuts>();
        let known = state.0.lock().unwrap_or_else(PoisonError::into_inner);
        let action = known.iter().find(|(_, keys)| keys.id() == pressed.id()).map(|(action, _)| *action);
        drop(known);
        if let Some(action) = action {
            actions::run(handle, action);
        }
    });
    builder.build()
}

/// Reports what does not work, but LINGUA starts anyway.
pub fn start(handle: &AppHandle, app: &App) {
    let failed = register(handle, &app.settings().shortcuts);
    if failed.is_empty() {
        return;
    }
    let keys: Vec<&str> = failed.iter().map(|s| s.keys.as_str()).collect();
    let (title, message) = match keys.as_slice() {
        [one] => (format!("{one} does not work"), "Another program uses this shortcut."),
        many => (format!("{} do not work", many.join(", ")), "Other programs use these shortcuts."),
    };
    let message = format!("{message} You can choose another one in Settings, under Keyboard shortcuts.");
    app.tell_later(Notice { message: Some(message), ..Notice::new(NoticeLevel::Warning, title) });
}

/// While the user records new keys. Windows would keep known ones from the page and carry them out.
pub fn pause(handle: &AppHandle, paused: bool) {
    let wanted = if paused { vec![] } else { handle.state::<App>().settings().shortcuts };
    // What is refused now was refused before, and the user knows about it.
    register(handle, &wanted);
}

/// Replaces all shortcuts. When a changed one is not available, everything stays as it was.
/// One that did not work before must not keep the user from changing another.
pub fn replace(handle: &AppHandle, old: &[Shortcut], new: &[Shortcut]) -> AppResult<()> {
    for shortcut in new.iter().filter(|s| !old.contains(s)) {
        parse(&shortcut.keys)?;
    }
    let Some(refused) = register(handle, new).into_iter().find(|s| !old.contains(s)) else { return Ok(()) };
    register(handle, old);
    let message = format!("{} is already used by another program.", refused.keys);
    Err(AppError::new(ErrorCode::ShortcutUnavailable, message).with_hint("Choose other keys, or close that program."))
}

/// Returns those that Windows has refused.
fn register(handle: &AppHandle, wanted: &[Shortcut]) -> Vec<Shortcut> {
    let windows = handle.global_shortcut();
    if let Err(error) = windows.unregister_all() {
        tracing::warn!(%error, "old shortcuts could not be released");
    }
    let (mut known, mut refused) = (vec![], vec![]);
    for shortcut in wanted {
        match parse(&shortcut.keys) {
            Ok(None) => {}
            Ok(Some(keys)) if windows.register(keys).is_ok() => known.push((shortcut.action, keys)),
            _ => refused.push(shortcut.clone()),
        }
    }
    *handle.state::<Shortcuts>().0.lock().unwrap_or_else(PoisonError::into_inner) = known;
    refused
}

/// `None` means that the user has switched the shortcut off.
fn parse(text: &str) -> AppResult<Option<Keys>> {
    if text.is_empty() {
        return Ok(None);
    }
    let invalid = |message: String| AppError::new(ErrorCode::InvalidInput, message);
    let keys: Keys = text.parse().map_err(|_| invalid(format!("{text} cannot be used as a shortcut.")))?;
    // Otherwise the user could no longer type this letter anywhere.
    let types_nothing = keys.mods.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
        || format!("{:?}", keys.key).strip_prefix('F').is_some_and(|number| number.parse::<u8>().is_ok())
        || format!("{:?}", keys.key).starts_with("Media");
    if !types_nothing {
        return Err(invalid(format!("{text} would no longer work in other programs.")).with_hint("Add Ctrl or Alt."));
    }
    Ok(Some(keys))
}

/// Saves settings that contain other shortcuts, if Windows accepts them.
pub async fn save<T>(
    handle: &AppHandle,
    wanted: &[Shortcut],
    save: impl Future<Output = AppResult<T>>,
) -> AppResult<T> {
    let old = handle.state::<App>().settings().shortcuts;
    replace(handle, &old, wanted)?;
    let saved = save.await;
    // Somebody who left the field meanwhile has brought the old ones back.
    register(handle, if saved.is_ok() { wanted } else { &old });
    saved
}

/// Shows why a shortcut has done nothing. The main window may be hidden.
pub fn report(handle: &AppHandle, title: &str, error: &AppError) {
    if error.is_cancelled() {
        return;
    }
    handle.state::<App>().report(title, error);
    main_window::show(handle);
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::default_shortcuts;

    #[test]
    fn the_defaults_are_valid_and_all_different() {
        let keys: Vec<_> = default_shortcuts().iter().map(|s| parse(&s.keys).unwrap().unwrap().id()).collect();
        assert!(keys.iter().enumerate().all(|(i, id)| !keys[..i].contains(id)));
    }

    #[test]
    fn a_shortcut_does_not_take_a_letter_from_the_keyboard() {
        for fine in ["Ctrl+Shift+S", "Alt+1", "Super+Space", "F9", "Shift+F12", "MediaPlayPause", "Ctrl+ArrowUp"] {
            assert!(parse(fine).unwrap().is_some(), "{fine}");
        }
        for wrong in ["S", "Shift+A", "Space", "Ctrl", "Ctrl+Shift", "Ctrl+Nonsense", "Fn"] {
            assert_eq!(parse(wrong).unwrap_err().code, ErrorCode::InvalidInput, "{wrong}");
        }
        assert_eq!(parse("").unwrap(), None);
    }
}
