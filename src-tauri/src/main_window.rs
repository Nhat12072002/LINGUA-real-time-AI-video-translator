//! The window of the application, and how LINGUA ends.

use crate::overlay::Overlay;
use crate::recovery::{self, Damage};
use crate::tray::{self, Tray};
use crate::{native, shortcuts};
use lingua_app::App;
use lingua_types::Theme;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::window::Color;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const MAIN: &str = "main";

const SIZE: (f64, f64) = (1_280.0, 800.0);
const SMALLEST: (f64, f64) = (960.0, 640.0);
/// The window is shown when its page is ready. When that never happens, an empty window is better than none.
const PATIENCE: Duration = Duration::from_secs(6);
/// The user has already closed the window, so the rest has to be quick.
const GOODBYE: Duration = Duration::from_secs(6);

type Builder<'a> = WebviewWindowBuilder<'a, tauri::Wry, AppHandle>;

/// The rules for every page of LINGUA: it shows only the files that belong to LINGUA, and remembers nothing.
pub fn prepare<'a>(handle: &AppHandle, builder: Builder<'a>) -> Builder<'a> {
    let builder = builder
        .on_navigation(is_own_page)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .general_autofill_enabled(false)
        .browser_accelerator_keys(cfg!(debug_assertions));
    match crate::own_folder() {
        // Two copies of LINGUA cannot share the memory of the web view.
        Some(_) => builder.data_directory(handle.state::<App>().paths().local.join("webview")),
        None => builder,
    }
}

fn is_own_page(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    host == "tauri.localhost" || (cfg!(debug_assertions) && host == "localhost")
}

/// Opens the window. It appears when its page is ready.
pub fn open(handle: &AppHandle) -> tauri::Result<()> {
    build(handle, |window| window.visible(false)).map(drop)
}

/// `look` says how the window appears.
fn build(handle: &AppHandle, look: impl FnOnce(Builder) -> Builder) -> tauri::Result<WebviewWindow> {
    let theme = handle.state::<App>().settings().general.theme;
    // The same colours as in `src/styles/tokens.css`. They are visible until the page has drawn itself.
    let background = if theme == Theme::Light { Color(247, 248, 251, 255) } else { Color(11, 13, 18, 255) };
    let builder = WebviewWindowBuilder::new(handle, MAIN, WebviewUrl::App("index.html".into()));
    let builder = prepare(handle, builder)
        .title("LINGUA")
        .inner_size(SIZE.0, SIZE.1)
        .min_inner_size(SMALLEST.0, SMALLEST.1)
        .prevent_overflow()
        .center()
        .decorations(false)
        .background_color(background)
        .on_page_load(|window, page| {
            if page.event() == PageLoadEvent::Finished && !WAS_SHOWN.load(Ordering::Relaxed) {
                show(window.app_handle());
            }
        });
    let window = look(builder).build()?;
    let (app, native) = (handle.clone(), native::Handle::from(window.hwnd()?));
    handle.run_on_main_thread(move || {
        native::on_new_taskbar_button(native, move || {
            let app = app.clone();
            // Not at once, because the window is still busy with the message of Windows.
            tauri::async_runtime::spawn(async move { tray::mark_taskbar_button(&app) });
        });
    })?;
    let app = handle.clone();
    recovery::watch(&window, move |damage| {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || repair(&app, damage));
    })?;
    let app = handle.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PATIENCE).await;
        if !WAS_SHOWN.load(Ordering::Relaxed) {
            tracing::warn!("the page of the main window did not load in time");
            show(&app);
        }
    });
    Ok(window)
}

fn repair(handle: &AppHandle, damage: Damage) {
    let Some(window) = handle.get_webview_window(MAIN).filter(|_| !is_quitting()) else { return };
    // The lost page may have been recording a shortcut.
    shortcuts::pause(handle, false);
    let repaired = match damage {
        Damage::Page => window.reload(),
        Damage::Window => replace(&window),
        // The session goes on, and the user can still end LINGUA in the notification area.
        Damage::Lasting => Ok(()),
    };
    if let Err(error) = repaired {
        tracing::error!(%error, "the main window could not be repaired, so LINGUA starts again");
        WANTED_AGAIN.store(true, Ordering::Relaxed);
        quit(handle);
    }
}

/// The new window is visible and in front when the old one was. Otherwise the film keeps the keyboard.
fn replace(old: &WebviewWindow) -> tauri::Result<()> {
    let (was_visible, was_in_front) = (old.is_visible()?, native::foreground().is_own());
    recovery::remove(old)?;
    let new = build(old.app_handle(), |window| window.visible(was_visible).focused(was_in_front))?;
    // Its button in the task bar may have come before anybody watched for it.
    tray::mark_taskbar_button(old.app_handle());
    if was_in_front {
        new.set_focus()?;
    }
    Ok(())
}

/// The window appears once by itself. After that only the user decides whether it is visible.
static WAS_SHOWN: AtomicBool = AtomicBool::new(false);

/// Brings the window to the front, wherever it is.
pub fn show(handle: &AppHandle) {
    let Some(window) = handle.get_webview_window(MAIN).filter(|_| !is_quitting()) else { return };
    WAS_SHOWN.store(true, Ordering::Relaxed);
    let shown = window.show().and_then(|()| window.unminimize()).and_then(|()| window.set_focus());
    if let Err(error) = shown {
        tracing::warn!(%error, "the main window could not be shown");
    }
}

/// The user has started LINGUA a second time. One that is closing cannot come back, but it starts anew when
/// everything is stored.
pub fn open_again(handle: &AppHandle) {
    WANTED_AGAIN.store(is_quitting(), Ordering::Relaxed);
    show(handle);
}

/// The user has closed the window. LINGUA goes on in the notification area when the user wants that.
pub fn close(handle: &AppHandle) {
    let stays = handle.state::<App>().settings().general.close_to_tray;
    match handle.get_webview_window(MAIN) {
        Some(window) if stays => drop(window.hide()),
        _ => quit(handle),
    }
}

static QUITTING: AtomicBool = AtomicBool::new(false);
/// The user has started LINGUA again while it was closing.
static WANTED_AGAIN: AtomicBool = AtomicBool::new(false);
static FINISHED: AtomicBool = AtomicBool::new(false);

fn is_quitting() -> bool {
    QUITTING.load(Ordering::Relaxed)
}

/// Stops a running session, stores its last lines and ends the program.
pub fn quit(handle: &AppHandle) {
    if QUITTING.swap(true, Ordering::Relaxed) {
        return;
    }
    // For the user LINGUA is gone at once. Nothing is left that could start another session.
    shortcuts::pause(handle, true);
    handle.state::<Tray>().hide();
    handle.state::<Overlay>().quit();
    if let Some(window) = handle.get_webview_window(MAIN) {
        let _ = window.hide();
    }
    let handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        finish(&handle, GOODBYE).await;
        if WANTED_AGAIN.load(Ordering::Relaxed) {
            handle.request_restart();
        } else {
            handle.exit(0);
        }
    });
}

/// Windows is shutting down and waits only for a moment. After a normal end there is nothing left to do.
pub fn finish_now(handle: &AppHandle) {
    tauri::async_runtime::block_on(finish(handle, Duration::from_secs(3)));
}

async fn finish(handle: &AppHandle, limit: Duration) {
    if FINISHED.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(app) = handle.try_state::<App>() else { return };
    if tokio::time::timeout(limit, app.close()).await.is_err() {
        tracing::warn!("the last session did not end in time");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_cannot_leave_the_application() {
        let is_own = |url: &str| is_own_page(&url.parse().unwrap());
        assert!(is_own("http://tauri.localhost/index.html"));
        assert!(!is_own("https://example.com/"));
        assert!(!is_own("https://tauri.localhost.example.com/"));
        assert!(!is_own("file:///C:/secret.txt"));
        assert!(!is_own("data:text/html,hello"));
    }
}
