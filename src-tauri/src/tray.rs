//! The icon in the notification area. It also shows whether LINGUA is listening.

use crate::{actions, main_window};
use lingua_app::App;
use lingua_types::{AppEvent, EngineState, Settings, ShortcutAction};
use serde::Deserialize;
use std::sync::{Mutex, PoisonError};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const OPEN: &str = "open";
const TRANSLATE: &str = "translate";
const SUBTITLES: &str = "subtitles";
const LOCK: &str = "lock";
const QUIT: &str = "quit";

const RECORDING_RED: [u8; 4] = [239, 68, 68, 255];

/// What the menu says. The page of the window knows the language of the user and sends it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayTexts {
    open: String,
    start: String,
    stop: String,
    subtitles: String,
    lock: String,
    quit: String,
    listening: String,
}

impl Default for TrayTexts {
    fn default() -> Self {
        Self {
            open: "Open LINGUA".into(),
            start: "Start translating".into(),
            stop: "Stop translating".into(),
            subtitles: "Show subtitles".into(),
            lock: "Lock subtitles".into(),
            quit: "Quit LINGUA".into(),
            listening: "LINGUA is listening".into(),
        }
    }
}

impl TrayTexts {
    fn translate(&self, state: EngineState) -> &str {
        match state {
            EngineState::Idle | EngineState::Failed => &self.start,
            EngineState::Starting | EngineState::Listening | EngineState::Stopping => &self.stop,
        }
    }
}

pub struct Tray {
    icon: TrayIcon<Wry>,
    open: MenuItem<Wry>,
    translate: MenuItem<Wry>,
    subtitles: CheckMenuItem<Wry>,
    lock: CheckMenuItem<Wry>,
    quit: MenuItem<Wry>,
    texts: Mutex<TrayTexts>,
}

pub fn create(handle: &AppHandle, settings: &Settings) -> tauri::Result<Tray> {
    let overlay = &settings.overlay;
    let texts = TrayTexts::default();
    let open = MenuItem::with_id(handle, OPEN, &texts.open, true, None::<&str>)?;
    let translate = MenuItem::with_id(handle, TRANSLATE, &texts.start, true, None::<&str>)?;
    let subtitles = CheckMenuItem::with_id(handle, SUBTITLES, &texts.subtitles, true, overlay.visible, None::<&str>)?;
    let lock = CheckMenuItem::with_id(handle, LOCK, &texts.lock, true, overlay.locked, None::<&str>)?;
    let quit = MenuItem::with_id(handle, QUIT, &texts.quit, true, None::<&str>)?;
    let line = || PredefinedMenuItem::separator(handle);
    let menu = Menu::with_items(handle, &[&open, &translate, &line()?, &subtitles, &lock, &line()?, &quit])?;

    let mut builder = TrayIconBuilder::with_id("lingua")
        .tooltip("LINGUA")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|handle, event| match event.id().as_ref() {
            OPEN => main_window::show(handle),
            TRANSLATE => actions::run(handle, ShortcutAction::ToggleListening),
            SUBTITLES => actions::run(handle, ShortcutAction::ToggleOverlay),
            LOCK => actions::run(handle, ShortcutAction::ToggleOverlayLock),
            QUIT => main_window::quit(handle),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                main_window::show(tray.app_handle());
            }
        });
    if let Some(icon) = handle.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    Ok(Tray { icon: builder.build(handle)?, open, translate, subtitles, lock, quit, texts: Mutex::new(texts) })
}

impl Tray {
    pub fn hide(&self) {
        if let Err(error) = self.icon.set_visible(false) {
            tracing::warn!(%error, "the icon in the notification area could not be removed");
        }
    }

    /// Another language. `state` is what LINGUA does at the moment.
    pub fn rename(&self, texts: TrayTexts, state: EngineState) -> tauri::Result<()> {
        self.open.set_text(&texts.open)?;
        self.subtitles.set_text(&texts.subtitles)?;
        self.lock.set_text(&texts.lock)?;
        self.quit.set_text(&texts.quit)?;
        *self.texts.lock().unwrap_or_else(PoisonError::into_inner) = texts;
        self.describe(state)
    }

    fn describe(&self, state: EngineState) -> tauri::Result<()> {
        let texts = self.texts.lock().unwrap_or_else(PoisonError::into_inner).clone();
        self.translate.set_text(texts.translate(state))?;
        let is_listening = state == EngineState::Listening;
        self.icon.set_tooltip(Some(if is_listening { &texts.listening } else { "LINGUA" }))
    }

    pub fn follow(&self, handle: &AppHandle, event: &AppEvent) {
        let done = match event {
            AppEvent::Status { status } => self.show_state(handle, status.state),
            AppEvent::Settings { settings } => {
                let overlay = &settings.overlay;
                self.subtitles.set_checked(overlay.visible).and_then(|()| self.lock.set_checked(overlay.locked))
            }
            _ => Ok(()),
        };
        if let Err(error) = done {
            tracing::warn!(%error, "the icon in the notification area could not be changed");
        }
    }

    fn show_state(&self, handle: &AppHandle, state: EngineState) -> tauri::Result<()> {
        let is_listening = state == EngineState::Listening;
        self.describe(state)?;
        let Some(icon) = handle.default_window_icon() else { return Ok(()) };
        self.icon.set_icon(Some(if is_listening { with_dot(icon) } else { icon.clone() }))?;
        mark_taskbar_button(handle);
        Ok(())
    }
}

/// The same sign on the button in the task bar. A new button does not have it yet.
pub fn mark_taskbar_button(handle: &AppHandle) {
    let Some(window) = handle.get_webview_window(main_window::MAIN) else { return };
    let is_listening = handle.state::<App>().status().state == EngineState::Listening;
    let dot = is_listening.then(|| with_dot(&Image::new_owned(vec![0; 32 * 32 * 4], 32, 32)));
    if let Err(error) = window.set_overlay_icon(dot) {
        tracing::warn!(%error, "the button in the task bar could not be changed");
    }
}

/// A red dot in the lower right corner, or in the whole picture when that is empty.
fn with_dot(icon: &Image<'_>) -> Image<'static> {
    let (width, height) = (icon.width(), icon.height());
    let mut pixels = icon.rgba().to_vec();
    let is_empty = pixels.iter().all(|value| *value == 0);
    let size = width.min(height) as f32;
    let radius = if is_empty { size * 0.42 } else { size * 0.24 };
    let center = |length: u32| if is_empty { length as f32 / 2.0 } else { length as f32 - radius - size * 0.03 };
    let (x, y) = (center(width), center(height));
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (column, row) = (index as u32 % width, index as u32 / width);
        let distance = (column as f32 + 0.5 - x).hypot(row as f32 + 0.5 - y);
        // The edge fades over one pixel.
        let share = (radius - distance + 0.5).clamp(0.0, 1.0);
        for (old, new) in pixel.iter_mut().zip(RECORDING_RED) {
            *old = (f32::from(*old) * (1.0 - share) + f32::from(new) * share).round() as u8;
        }
    }
    Image::new_owned(pixels, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dot_covers_only_its_corner() {
        let icon = Image::new_owned([10, 20, 30, 255].repeat(32 * 32), 32, 32);
        let marked = with_dot(&icon);
        let pixel = |x: usize, y: usize| <[u8; 4]>::try_from(&marked.rgba()[(y * 32 + x) * 4..][..4]).unwrap();
        assert_eq!(pixel(2, 2), [10, 20, 30, 255]);
        assert_eq!(pixel(23, 23), RECORDING_RED);
        assert_eq!((marked.width(), marked.height()), (32, 32));
    }

    #[test]
    fn an_empty_picture_becomes_a_dot() {
        let dot = with_dot(&Image::new_owned(vec![0; 16 * 16 * 4], 16, 16));
        assert_eq!(dot.rgba()[(8 * 16 + 8) * 4..][..4], RECORDING_RED);
        assert_eq!(dot.rgba()[..4], [0, 0, 0, 0]);
    }
}
