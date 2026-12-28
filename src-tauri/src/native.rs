//! The few things that need Windows itself.
//!
//! The subtitle window is controlled here and not through Tauri, because Tauri activates a window
//! whenever it changes one of its properties. That would take the keyboard away from the video.

use std::iter::successors;
use std::sync::LazyLock;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST, MB_ICONERROR, MB_OK, MESSAGEBOX_STYLE,
    MessageBoxW, RegisterWindowMessageW, SM_SHUTTINGDOWN, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_NCDESTROY, WS_EX_APPWINDOW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_SIZEBOX,
};
use windows::core::{HSTRING, w};

/// Physical pixels on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.width as i32).contains(&x) && (self.y..self.y + self.height as i32).contains(&y)
    }

    /// The part that both have in common, in square pixels.
    pub fn overlap(&self, other: &Rect) -> u64 {
        let along = |a: i32, a_size: u32, b: i32, b_size: u32| {
            ((a + a_size as i32).min(b + b_size as i32) - a.max(b)).max(0) as u64
        };
        along(self.x, self.width, other.x, other.width) * along(self.y, self.height, other.y, other.height)
    }
}

/// A window of this program, or the one in front. The number is a handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle(isize);

impl From<HWND> for Handle {
    fn from(window: HWND) -> Self {
        Self(window.0 as isize)
    }
}

impl Handle {
    fn window(self) -> HWND {
        HWND(self.0 as *mut _)
    }

    fn change_style(
        self,
        index: windows::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX,
        add: u32,
        remove: u32,
    ) {
        // SAFETY: the calls only read and write numbers of the window, and fail harmlessly when it is gone.
        unsafe {
            let old = GetWindowLongPtrW(self.window(), index);
            let new = (old & !(remove as isize)) | add as isize;
            if new != old {
                SetWindowLongPtrW(self.window(), index, new);
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
                let _ = SetWindowPos(self.window(), None, 0, 0, 0, 0, flags);
            }
        }
    }

    /// Keeps the window out of the task bar and the window switcher, and never gives it the keyboard.
    pub fn float(self) {
        self.change_style(GWL_EXSTYLE, WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0, WS_EX_APPWINDOW.0);
    }

    /// The mouse reaches what lies below the window.
    pub fn let_mouse_through(self, through: bool) {
        let style = WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0;
        if through { self.change_style(GWL_EXSTYLE, style, 0) } else { self.change_style(GWL_EXSTYLE, 0, style) }
    }

    pub fn allow_resizing(self, allow: bool) {
        if allow {
            self.change_style(GWL_STYLE, WS_SIZEBOX.0, 0)
        } else {
            self.change_style(GWL_STYLE, 0, WS_SIZEBOX.0)
        }
    }

    pub fn show(self) {
        // SAFETY: as above.
        unsafe {
            let _ = ShowWindow(self.window(), SW_SHOWNOACTIVATE);
        }
        self.raise();
    }

    pub fn hide(self) {
        // SAFETY: as above.
        unsafe {
            let _ = ShowWindow(self.window(), SW_HIDE);
        }
    }

    /// Above all windows, also above those that came to the top later.
    pub fn raise(self) {
        // SAFETY: as above.
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.window(), Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }

    pub fn place(self, to: Rect) {
        // SAFETY: as above.
        unsafe {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            let (width, height) = (to.width as i32, to.height as i32);
            let _ = SetWindowPos(self.window(), None, to.x, to.y, width, height, flags);
        }
    }

    /// Whether this window would cover the other one.
    pub fn is_above(self, other: Self) -> bool {
        // SAFETY: the call only reads, and fails harmlessly when the window is gone.
        let next = |window: &HWND| unsafe { GetWindow(*window, GW_HWNDPREV) }.ok();
        // The order may change meanwhile, so the search needs an end.
        successors(next(&other.window()), next).take(1_000).any(|window| window == self.window())
    }

    pub fn is_own(self) -> bool {
        let mut process = 0;
        // SAFETY: the pointer is valid during the call.
        unsafe { GetWindowThreadProcessId(self.window(), Some(&mut process)) };
        process == std::process::id()
    }

    pub fn rect(self) -> Option<Rect> {
        let mut rect = RECT::default();
        // SAFETY: the pointer is valid during the call.
        unsafe { GetWindowRect(self.window(), &mut rect) }.ok()?;
        let (width, height) = ((rect.right - rect.left).max(0) as u32, (rect.bottom - rect.top).max(0) as u32);
        Some(Rect { x: rect.left, y: rect.top, width, height })
    }
}

type Action = Box<dyn Fn()>;

/// Windows makes a new button in the task bar whenever the window was hidden, and after a crash of Explorer.
/// Only the thread of the window may call this.
pub fn on_new_taskbar_button(window: Handle, action: impl Fn() + 'static) {
    let action: *mut Action = Box::into_raw(Box::new(Box::new(action)));
    // SAFETY: `watch_taskbar` frees the action together with the window. Without it nobody else knows the pointer.
    unsafe {
        if !SetWindowSubclass(window.window(), Some(watch_taskbar), 0, action as usize).as_bool() {
            drop(Box::from_raw(action));
        }
    }
}

/// # Safety
/// `action` comes from `on_new_taskbar_button`.
unsafe extern "system" fn watch_taskbar(
    window: HWND,
    message: u32,
    first: WPARAM,
    second: LPARAM,
    id: usize,
    action: usize,
) -> LRESULT {
    // SAFETY: the name is a constant.
    static NEW_BUTTON: LazyLock<u32> = LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) });
    let action = action as *mut Action;
    // SAFETY: the action lives as long as the window, and all calls come from its thread.
    unsafe {
        if message == *NEW_BUTTON {
            (*action)();
        } else if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(window, Some(watch_taskbar), id);
            drop(Box::from_raw(action));
        }
        DefSubclassProc(window, message, first, second)
    }
}

/// The window that has the keyboard.
pub fn foreground() -> Handle {
    // SAFETY: no parameters.
    unsafe { GetForegroundWindow() }.into()
}

pub fn mouse() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    // SAFETY: the pointer is valid during the call.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some((point.x, point.y))
}

pub fn is_mouse_pressed() -> bool {
    // SAFETY: no pointers.
    let is_down = |key: u16| unsafe { GetAsyncKeyState(key.into()) } < 0;
    is_down(VK_LBUTTON.0) || is_down(VK_RBUTTON.0)
}

/// Windows is ending all programs, one after the other.
pub fn is_shutting_down() -> bool {
    // SAFETY: no pointers.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// For problems at a time when there is no window yet.
pub fn show_message(title: &str, text: &str) {
    let style: MESSAGEBOX_STYLE = MB_OK | MB_ICONERROR;
    // SAFETY: both strings live during the call.
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SendMessageW, WM_NULL, WS_EX_TOPMOST, WS_POPUP,
    };

    /// It never appears on the screen, but it has a place among the other windows.
    fn hidden_window() -> Handle {
        let style = WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        // SAFETY: the class belongs to Windows, and the caller destroys the window on the same thread.
        unsafe { CreateWindowExW(style, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None) }
            .unwrap()
            .into()
    }

    #[test]
    fn a_player_above_the_subtitles_is_noticed() {
        let (player, subtitles) = (hidden_window(), hidden_window());
        subtitles.raise();
        assert!(!player.is_above(subtitles));
        // The player stays in front, but goes above all others when the video starts.
        player.raise();
        assert!(player.is_above(subtitles));
        subtitles.raise();
        assert!(!player.is_above(subtitles));
        assert!(subtitles.is_own() && !Handle(0).is_own());
        for window in [player, subtitles] {
            // SAFETY: this thread has created the window.
            unsafe { DestroyWindow(window.window()) }.unwrap();
        }
    }

    #[test]
    fn a_new_button_in_the_task_bar_is_noticed_as_long_as_the_window_lives() {
        let window = hidden_window();
        let count = Rc::new(Cell::new(0));
        let counter = count.clone();
        on_new_taskbar_button(window, move || counter.set(counter.get() + 1));
        // SAFETY: this thread has created the window.
        unsafe {
            let message = RegisterWindowMessageW(w!("TaskbarButtonCreated"));
            SendMessageW(window.window(), message, None, None);
            SendMessageW(window.window(), WM_NULL, None, None);
            SendMessageW(window.window(), message, None, None);
            DestroyWindow(window.window()).unwrap();
        }
        assert_eq!(count.get(), 2);
        assert_eq!(Rc::strong_count(&count), 1);
    }
}
