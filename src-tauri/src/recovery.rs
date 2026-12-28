//! Notices when a window is broken. The pages of LINGUA run in processes of the web view, and when one of them ends,
//! the window shows an error page or nothing at all, while the rest of LINGUA goes on.

use crate::native;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{Manager, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
};
use webview2_com::ProcessFailedEventHandler;

/// A window that breaks again so soon would do it every time.
const RESPITE: Duration = Duration::from_secs(10);
/// How long Windows may take to remove a window.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Damage {
    /// The page is lost. The window can load it again.
    Page,
    /// The whole web view is lost. Only a new window helps.
    Window,
    /// The window has just been repaired and is broken again. With another repair it would only flicker.
    Lasting,
}

impl Damage {
    /// The web view replaces all other processes itself, and a page that is only slow may come back.
    fn of(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Option<Self> {
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Some(Self::Page),
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Some(Self::Window),
            _ => None,
        }
    }
}

/// Tells when the window is broken. This happens on the main thread, so `repair` must not wait for it.
pub fn watch(window: &WebviewWindow, repair: impl Fn(Damage) + Send + 'static) -> tauri::Result<()> {
    let label = window.label().to_owned();
    window.with_webview(move |webview| {
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, failure| {
            let Some(failure) = failure else { return Ok(()) };
            let mut kind = Default::default();
            // SAFETY: the pointer is valid during the call.
            unsafe { failure.ProcessFailedKind(&mut kind) }?;
            // Windows may end the web view before it ends LINGUA. A new window would only be in its way.
            if let Some(damage) = Damage::of(kind).filter(|_| !native::is_shutting_down()) {
                let is_lasting = is_broken_again(&label, damage, Instant::now());
                let damage = if is_lasting { Damage::Lasting } else { damage };
                tracing::error!(window = label, ?damage, "a process of the web view has ended");
                repair(damage);
            }
            Ok(())
        }));
        // SAFETY: Tauri calls this on the thread of the web view, and the web view keeps the handler alive.
        let watched =
            unsafe { webview.controller().CoreWebView2().and_then(|page| page.add_ProcessFailed(&handler, &mut 0)) };
        if let Err(error) = watched {
            tracing::warn!(%error, "a crash of the web view would go unnoticed");
        }
    })
}

/// When the whole web view ends, it may lose the page a moment before. So each kind of damage counts for itself.
fn is_broken_again(window: &str, damage: Damage, now: Instant) -> bool {
    static LAST: Mutex<BTreeMap<(String, Damage), Instant>> = Mutex::new(BTreeMap::new());
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).insert((window.to_owned(), damage), now);
    last.is_some_and(|last| now.duration_since(last) < RESPITE)
}

/// Takes a broken window away. Tauri gives its name to a new one only when Windows has finished.
/// The main thread does the work, so it must not wait here.
pub fn remove(window: &WebviewWindow) -> tauri::Result<()> {
    window.destroy()?;
    let start = Instant::now();
    while window.get_webview_window(window.label()).is_some() && start.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;

    #[test]
    fn only_a_window_that_stays_broken_is_repaired() {
        assert_eq!(Damage::of(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED), Some(Damage::Page));
        assert_eq!(Damage::of(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED), Some(Damage::Window));
        assert_eq!(Damage::of(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE), None);
        assert_eq!(Damage::of(COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED), None);
        assert_eq!(Damage::of(COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED), None);
    }

    #[test]
    fn a_window_is_not_repaired_again_and_again() {
        let first = Instant::now();
        assert!(!is_broken_again("one", Damage::Page, first));
        assert!(!is_broken_again("one", Damage::Window, first));
        // The process that has ended may belong to both windows.
        assert!(!is_broken_again("other", Damage::Page, first));
        let second = first + RESPITE / 2;
        assert!(is_broken_again("one", Damage::Page, second));
        // Every time counts, also one without a repair.
        assert!(is_broken_again("one", Damage::Page, second + RESPITE / 2));
        assert!(!is_broken_again("one", Damage::Page, second + 2 * RESPITE));
    }
}
