//! Keyboard shortcuts that work in every program.

use crate::{actions, main_window};
use lingua_app::App;
use lingua_types::{AppError, AppResult, ErrorCode, Notice, NoticeLevel, Shortcut, ShortcutAction, default_shortcuts};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_global_shortcut::{
    Builder, Error, GlobalShortcut, GlobalShortcutExt, Modifiers, Shortcut as Keys, ShortcutState,
};

/// With these keys the first version locked the subtitles. The software of AMD has them as well.
const FIRST_LOCK: &str = "Ctrl+Shift+L";

/// Where keys are registered. That is Windows, except in tests.
trait Keyboard {
    fn release_all(&self);
    /// Returns `false` when another program has the keys.
    fn register(&self, keys: Keys) -> bool;
}

impl Keyboard for AppHandle {
    fn release_all(&self) {
        if let Err(error) = on_main_thread(self, |keyboard| keyboard.unregister_all()) {
            tracing::warn!(%error, "old shortcuts could not be released");
        }
    }

    fn register(&self, keys: Keys) -> bool {
        on_main_thread(self, move |keyboard| keyboard.register(keys)).is_ok()
    }
}

/// The plugin holds a lock while it waits for the main thread, and that thread needs the same lock whenever a shortcut
/// is pressed. So only the main thread may use the plugin. Otherwise LINGUA could stand still for ever.
fn on_main_thread(
    handle: &AppHandle,
    work: impl FnOnce(&GlobalShortcut<Wry>) -> Result<(), Error> + Send + 'static,
) -> Result<(), Error> {
    let (sender, result) = channel();
    let app = handle.clone();
    handle.run_on_main_thread(move || drop(sender.send(work(app.global_shortcut()))))?;
    result.recv()?
}

#[derive(Default)]
pub struct Shortcuts {
    /// The keys that Windows reports to LINGUA at the moment.
    known: Mutex<Vec<(ShortcutAction, Keys)>>,
    /// The user records new keys. Windows would keep known ones from the page and carry them out.
    paused: AtomicBool,
}

impl Shortcuts {
    fn action_of(&self, pressed: &Keys) -> Option<ShortcutAction> {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.iter().find(|(_, keys)| keys.id() == pressed.id()).map(|(action, _)| *action)
    }

    /// Returns those that are refused.
    fn register(&self, keyboard: &impl Keyboard, wanted: &[Shortcut]) -> Vec<Shortcut> {
        keyboard.release_all();
        let (mut known, mut refused) = (vec![], vec![]);
        for shortcut in wanted {
            match parse(&shortcut.keys) {
                Ok(None) => {}
                Ok(Some(keys)) if keyboard.register(keys) => known.push((shortcut.action, keys)),
                _ => refused.push(shortcut.clone()),
            }
        }
        *self.known.lock().unwrap_or_else(PoisonError::into_inner) = known;
        refused
    }

    /// Lets the shortcuts work, as soon as the user has finished recording. Returns those that are refused.
    fn activate(&self, keyboard: &impl Keyboard, wanted: &[Shortcut]) -> Vec<Shortcut> {
        let wanted = if self.paused.load(Ordering::Relaxed) { &[] } else { wanted };
        self.register(keyboard, wanted)
    }

    /// Lets the stored shortcuts work and returns those that are refused. Where another program has the first keys
    /// for the lock, the present default takes their place in `stored`, because the user has not chosen them.
    fn start(&self, keyboard: &impl Keyboard, stored: &mut [Shortcut]) -> Vec<Shortcut> {
        let refused = self.activate(keyboard, stored);
        let is_lock = |s: &Shortcut| s.action == ShortcutAction::ToggleOverlayLock;
        let is_first = |s: &Shortcut| is_lock(s) && s.keys == FIRST_LOCK;
        let is_free = |new: &Shortcut| !stored.iter().any(|s| s.keys == new.keys);
        let new = default_shortcuts().into_iter().find(|new| is_lock(new) && is_free(new));
        match (stored.iter().position(is_first), new) {
            (Some(at), Some(new)) if refused.iter().any(is_first) => {
                stored[at] = new;
                self.activate(keyboard, stored)
            }
            _ => refused,
        }
    }

    /// Finds out whether new shortcuts are available. When a changed one is not, everything stays as it was.
    /// One that did not work before must not keep the user from changing another.
    fn replace(&self, keyboard: &impl Keyboard, old: &[Shortcut], new: &[Shortcut]) -> AppResult<()> {
        for shortcut in new.iter().filter(|s| !old.contains(s)) {
            parse(&shortcut.keys)?;
        }
        let refused = self.register(keyboard, new).into_iter().find(|s| !old.contains(s));
        let Some(refused) = refused else { return Ok(()) };
        self.activate(keyboard, old);
        let message = format!("{} is already used by another program.", refused.keys);
        let error = AppError::new(ErrorCode::ShortcutUnavailable, message);
        Err(error.with_hint("Choose other keys, or close that program."))
    }
}

pub fn plugin() -> TauriPlugin<Wry> {
    let builder = Builder::new().with_handler(|handle, pressed, event| {
        if event.state != ShortcutState::Pressed {
            return;
        }
        if let Some(action) = handle.state::<Shortcuts>().action_of(pressed) {
            actions::on_shortcut(handle, action);
        }
    });
    builder.build()
}

/// Lets the stored shortcuts work. LINGUA is useful without them, so a refused one is only reported.
pub fn start(handle: &AppHandle, app: &App) {
    let stored = app.settings().shortcuts;
    let mut wanted = stored.clone();
    let refused = handle.state::<Shortcuts>().start(handle, &mut wanted);
    if wanted != stored {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = app.change_settings(|settings| settings.shortcuts = wanted).await {
                tracing::warn!(%error, "the new keys for the lock could not be saved");
            }
        });
    }
    if let Some(notice) = warning(&refused) {
        app.tell_later(notice);
    }
}

fn warning(refused: &[Shortcut]) -> Option<Notice> {
    let keys: Vec<&str> = refused.iter().map(|s| s.keys.as_str()).collect();
    let (title, message) = match keys.as_slice() {
        [] => return None,
        [one] => (format!("{one} does not work"), "Another program uses this shortcut."),
        many => (format!("{} do not work", many.join(", ")), "Other programs use these shortcuts."),
    };
    let message = format!("{message} You can choose another one in Settings, under Keyboard shortcuts.");
    Some(Notice { message: Some(message), ..Notice::new(NoticeLevel::Warning, title) })
}

/// No shortcut works while the user records new keys, or while LINGUA is closing.
pub fn pause(handle: &AppHandle, paused: bool) {
    let shortcuts = handle.state::<Shortcuts>();
    shortcuts.paused.store(paused, Ordering::Relaxed);
    // What is refused now was refused before, and the user knows about it.
    shortcuts.activate(handle, &handle.state::<App>().settings().shortcuts);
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
    let shortcuts = handle.state::<Shortcuts>();
    let old = handle.state::<App>().settings().shortcuts;
    shortcuts.replace(handle, &old, wanted)?;
    let saved = save.await;
    // Somebody who left the field meanwhile has brought the old ones back.
    shortcuts.activate(handle, if saved.is_ok() { wanted } else { &old });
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
    use std::cell::RefCell;

    /// Another program has the keys in `taken`.
    #[derive(Default)]
    struct FakeKeyboard {
        taken: Vec<Keys>,
        registered: RefCell<Vec<Keys>>,
    }

    impl Keyboard for FakeKeyboard {
        fn release_all(&self) {
            self.registered.borrow_mut().clear();
        }

        fn register(&self, keys: Keys) -> bool {
            let is_free = !self.taken.contains(&keys);
            if is_free {
                self.registered.borrow_mut().push(keys);
            }
            is_free
        }
    }

    fn keyboard(taken: &str) -> FakeKeyboard {
        FakeKeyboard { taken: vec![taken.parse().unwrap()], ..Default::default() }
    }

    /// The defaults with other keys for one of them.
    fn with(action: ShortcutAction, keys: &str) -> Vec<Shortcut> {
        let mut all = default_shortcuts();
        all.iter_mut().filter(|s| s.action == action).for_each(|s| s.keys = keys.into());
        all
    }

    #[test]
    fn a_shortcut_of_another_program_leaves_the_others_alone() {
        let (keyboard, shortcuts) = (keyboard("Ctrl+Shift+S"), Shortcuts::default());
        let refused = shortcuts.activate(&keyboard, &default_shortcuts());
        assert_eq!(keyboard.registered.borrow().len(), 4);
        assert_eq!(shortcuts.action_of(&"Ctrl+Shift+H".parse().unwrap()), Some(ShortcutAction::ToggleOverlay));
        assert_eq!(shortcuts.action_of(&"Ctrl+Shift+S".parse().unwrap()), None);

        let notice = warning(&refused).unwrap();
        assert_eq!((notice.level, notice.title.as_str()), (NoticeLevel::Warning, "Ctrl+Shift+S does not work"));
        assert!(warning(&default_shortcuts()[..2]).unwrap().title.starts_with("Ctrl+Shift+S, Ctrl+Shift+D do not"));
        assert!(warning(&[]).is_none());
    }

    #[test]
    fn the_first_keys_for_the_lock_give_way_to_another_program() {
        let lock = ShortcutAction::ToggleOverlayLock;
        let start = |taken: &str, mut stored: Vec<Shortcut>| {
            let (keyboard, shortcuts) = (keyboard(taken), Shortcuts::default());
            let refused = shortcuts.start(&keyboard, &mut stored);
            let keys = stored.into_iter().find(|s| s.action == lock).unwrap().keys;
            assert_eq!(shortcuts.action_of(&keys.parse().unwrap()), refused.is_empty().then_some(lock));
            keys
        };
        let first = || with(lock, FIRST_LOCK);
        assert_eq!(start(FIRST_LOCK, first()), "Ctrl+Shift+K");
        assert_eq!(start("F12", first()), FIRST_LOCK, "the user knows them by now");
        let mut others = first();
        others[0].keys = "Ctrl+Shift+K".into();
        assert_eq!(start(FIRST_LOCK, others), FIRST_LOCK, "the new keys do something else");
    }

    #[test]
    fn a_change_is_refused_only_for_the_changed_shortcut() {
        let (keyboard, shortcuts) = (keyboard("Ctrl+Shift+S"), Shortcuts::default());
        let old = default_shortcuts();
        let new = with(ShortcutAction::CycleMode, "Ctrl+Alt+M");
        shortcuts.replace(&keyboard, &old, &new).unwrap();
        assert_eq!(shortcuts.action_of(&"Ctrl+Alt+M".parse().unwrap()), Some(ShortcutAction::CycleMode));

        let taken = with(ShortcutAction::CycleMode, "Ctrl+Shift+S");
        let error = shortcuts.replace(&keyboard, &new, &taken).unwrap_err();
        assert_eq!(error.code, ErrorCode::ShortcutUnavailable);
        assert_eq!(shortcuts.action_of(&"Ctrl+Alt+M".parse().unwrap()), Some(ShortcutAction::CycleMode));
    }

    #[test]
    fn refused_keys_do_not_wake_the_shortcuts_while_the_user_records() {
        let (keyboard, shortcuts) = (keyboard("F12"), Shortcuts::default());
        let old = default_shortcuts();
        shortcuts.paused.store(true, Ordering::Relaxed);
        assert!(shortcuts.replace(&keyboard, &old, &with(ShortcutAction::CycleMode, "F12")).is_err());
        assert_eq!(keyboard.registered.borrow().len(), 0);
        assert_eq!(shortcuts.action_of(&"Ctrl+Shift+S".parse().unwrap()), None);
        shortcuts.paused.store(false, Ordering::Relaxed);
        assert!(shortcuts.activate(&keyboard, &old).is_empty());
        assert_eq!(keyboard.registered.borrow().len(), old.len());
    }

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
