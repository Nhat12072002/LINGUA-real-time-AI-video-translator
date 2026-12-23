//! The few things that need Windows itself.
//!
//! The subtitle window is controlled here and not through Tauri, because Tauri activates a window
//! whenever it changes one of its properties. That would take the keyboard away from the video.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST,
    MB_ICONERROR, MB_OK, MESSAGEBOX_STYLE, MessageBoxW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_APPWINDOW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_SIZEBOX,
};
use windows::core::HSTRING;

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

/// A window of this program. The number is a handle that is only used on a living window.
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

    pub fn rect(self) -> Option<Rect> {
        let mut rect = RECT::default();
        // SAFETY: the pointer is valid during the call.
        unsafe { GetWindowRect(self.window(), &mut rect) }.ok()?;
        let (width, height) = ((rect.right - rect.left).max(0) as u32, (rect.bottom - rect.top).max(0) as u32);
        Some(Rect { x: rect.left, y: rect.top, width, height })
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

/// For problems at a time when there is no window yet.
pub fn show_message(title: &str, text: &str) {
    let style: MESSAGEBOX_STYLE = MB_OK | MB_ICONERROR;
    // SAFETY: both strings live during the call.
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) };
}
