//! The window with the subtitles. It floats above everything else and stays out of the way.
//!
//! A thread of its own watches the mouse while the window is visible. The window takes the mouse only
//! where the page has something to click on, and lets it through everywhere else. Otherwise an
//! invisible window would cover the buttons of the video player.

use crate::main_window::{self, MAIN};
use crate::native::{self, Handle, Rect};
use lingua_app::App;
use lingua_types::{AppEvent, EngineState, OverlaySettings, Settings};
use serde::Deserialize;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const LABEL: &str = "overlay";

/// How often the mouse is looked at while the window is visible.
const TICK: Duration = Duration::from_millis(60);
/// The last line stays for a moment after the session.
const LINGER: Duration = Duration::from_millis(2_500);
/// After a failure the window says why LINGUA has stopped, and that takes longer to read.
const EXPLAIN: Duration = Duration::from_secs(7);
/// Without a session, the window stays this long after the user has turned to something else.
const ARRANGE: Duration = Duration::from_secs(8);
/// A window that is being moved is stored once, when it has come to rest.
const REST: Duration = Duration::from_millis(600);

const SHARE_OF_SCREEN: f64 = 0.6;
/// Logical pixels.
const WIDEST: f64 = 1_400.0;
const HEIGHT: f64 = 240.0;
const SMALLEST: (f64, f64) = (320.0, 90.0);
/// Distance to the task bar. The controls of most video players fit in between.
const MARGIN: f64 = 72.0;

/// Where the page needs the mouse. Physical pixels, measured from the corner of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct MouseArea {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

enum Message {
    Settings(Wanted),
    Status(EngineState),
    MouseArea(Option<MouseArea>),
    /// The user has moved or resized the window, or Windows has.
    Moved,
    Dismiss,
    Quit,
}

/// What the settings say about the window.
#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    overlay: OverlaySettings,
    has_subtitles: bool,
}

impl From<&Settings> for Wanted {
    fn from(settings: &Settings) -> Self {
        let features = settings.features;
        Self {
            overlay: settings.overlay.clone(),
            has_subtitles: features.original_subtitles || features.translated_subtitles,
        }
    }
}

/// The way to the thread that keeps the window.
pub struct Overlay(Mutex<Sender<Message>>);

impl Overlay {
    pub fn start(handle: &AppHandle, settings: &Settings) -> std::io::Result<Self> {
        let (sender, messages) = channel();
        let keeper = Keeper {
            handle: handle.clone(),
            window: None,
            wanted: settings.into(),
            running: false,
            until: None,
            area: None,
            takes_mouse: false,
            shown: false,
            place: None,
            moved: None,
            foreground: native::foreground(),
            main: None,
        };
        std::thread::Builder::new().name("lingua-overlay".into()).spawn(move || keeper.run(&messages))?;
        Ok(Self(Mutex::new(sender)))
    }

    fn send(&self, message: Message) {
        // The thread ends only with the program.
        let _ = self.0.lock().unwrap_or_else(|e| e.into_inner()).send(message);
    }

    pub fn follow(&self, event: &AppEvent) {
        match event {
            AppEvent::Settings { settings } => self.send(Message::Settings(settings.into())),
            AppEvent::Status { status } => {
                self.send(Message::Status(status.state));
            }
            _ => {}
        }
    }

    pub fn set_mouse_area(&self, area: Option<MouseArea>) {
        self.send(Message::MouseArea(area));
    }

    /// Hides the window that is only there to be arranged. A session shows it again.
    pub fn dismiss(&self) {
        self.send(Message::Dismiss);
    }

    pub fn quit(&self) {
        self.send(Message::Quit);
    }

    pub fn on_window_event(&self, event: &WindowEvent) {
        match event {
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => self.send(Message::Moved),
            // Only LINGUA itself closes this window.
            WindowEvent::CloseRequested { api, .. } => api.prevent_close(),
            _ => {}
        }
    }
}

struct Keeper {
    handle: AppHandle,
    window: Option<Handle>,
    wanted: Wanted,
    running: bool,
    /// Without a session the window is visible until then.
    until: Option<Instant>,
    area: Option<MouseArea>,
    takes_mouse: bool,
    shown: bool,
    /// Where LINGUA has put the window. `None` until it is shown for the first time.
    place: Option<Rect>,
    moved: Option<Instant>,
    foreground: Handle,
    main: Option<Handle>,
}

impl Keeper {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let message = if self.shown || self.moved.is_some() {
                messages.recv_timeout(TICK)
            } else {
                messages.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match message {
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => {
                    self.running = false;
                    self.until = None;
                    self.update();
                    return;
                }
                Ok(message) => self.receive(message),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.update();
        }
    }

    fn receive(&mut self, message: Message) {
        match message {
            Message::Settings(wanted) => {
                let old = std::mem::replace(&mut self.wanted, wanted);
                let (old, new) = (&old.overlay, &self.wanted.overlay);
                let was_reset = old.x.is_some() && new.x.is_none();
                let switches = |o: &OverlaySettings| (o.visible, o.locked, o.click_through);
                if was_reset {
                    self.place = None;
                }
                // The user wants to see what a switch does, also when nothing is running.
                if !self.running && new.visible && (was_reset || switches(old) != switches(new)) {
                    self.until = Some(Instant::now() + ARRANGE);
                }
                if let Some(window) = self.window {
                    let resizable = !new.locked;
                    self.on_main_thread(move || window.allow_resizing(resizable));
                }
            }
            Message::Status(state) => {
                let running = !matches!(state, EngineState::Idle | EngineState::Failed);
                if self.running && !running {
                    let stays = if state == EngineState::Failed { EXPLAIN } else { LINGER };
                    self.until = Some(Instant::now() + stays);
                }
                self.running = running;
            }
            Message::MouseArea(area) => self.area = area,
            Message::Moved if self.shown => self.moved = Some(Instant::now()),
            Message::Moved | Message::Quit => {}
            Message::Dismiss => self.until = None,
        }
    }

    fn on_main_thread(&self, work: impl FnOnce() + Send + 'static) {
        if let Err(error) = self.handle.run_on_main_thread(work) {
            tracing::warn!(%error, "the subtitle window could not be changed");
        }
    }

    fn update(&mut self) {
        let is_wanted = self.wanted.overlay.visible && self.wanted.has_subtitles;
        let show = is_wanted && (self.running || self.until.is_some_and(|until| Instant::now() < until));
        if show != self.shown {
            if show {
                self.show();
            } else if let Some(window) = self.window {
                self.on_main_thread(move || window.hide());
                self.shown = false;
            }
        }
        let Some(window) = self.window else { return };
        if self.shown {
            self.watch_mouse(window);
            self.watch_foreground(window);
        }
        if self.moved.is_some_and(|moved| moved.elapsed() > REST) && !native::is_mouse_pressed() {
            self.moved = None;
            self.remember_place(window);
        }
    }

    fn show(&mut self) {
        let window = match self.window {
            Some(window) => window,
            None => match self.create() {
                Ok(window) => *self.window.insert(window),
                Err(error) => {
                    tracing::error!(%error, "the subtitle window could not be created");
                    // Without this the next moment would try it again, and the one after that as well.
                    self.wanted.overlay.visible = false;
                    return;
                }
            },
        };
        let place = self.find_place();
        self.place = Some(place);
        let resizable = !self.wanted.overlay.locked;
        self.on_main_thread(move || {
            window.float();
            window.allow_resizing(resizable);
            window.let_mouse_through(true);
            window.place(place);
            // On a screen with another scale, Windows changes the size after the window has arrived there.
            window.place(place);
            window.show();
        });
        (self.shown, self.takes_mouse) = (true, false);
    }

    fn create(&self) -> tauri::Result<Handle> {
        let builder = WebviewWindowBuilder::new(&self.handle, LABEL, WebviewUrl::App("overlay.html".into()));
        let window = main_window::prepare(&self.handle, builder)
            .title("LINGUA subtitles")
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focusable(false)
            .focused(false)
            .maximizable(false)
            .minimizable(false)
            .min_inner_size(SMALLEST.0, SMALLEST.1)
            .visible(false)
            .build()?;
        Ok(window.hwnd()?.into())
    }

    /// Switches the mouse on over the text and off beside it.
    fn watch_mouse(&mut self, window: Handle) {
        // While a button is held, something is being dragged: this window, or something below it.
        if native::is_mouse_pressed() {
            return;
        }
        let takes_mouse = self.is_mouse_wanted(window);
        if takes_mouse != self.takes_mouse {
            self.takes_mouse = takes_mouse;
            self.on_main_thread(move || window.let_mouse_through(!takes_mouse));
        }
    }

    fn is_mouse_wanted(&self, window: Handle) -> bool {
        let overlay = &self.wanted.overlay;
        if overlay.locked && overlay.click_through {
            return false;
        }
        let (Some(area), Some(rect), Some((x, y))) = (self.area, window.rect(), native::mouse()) else { return false };
        Rect { x: rect.x + area.x, y: rect.y + area.y, width: area.width, height: area.height }.contains(x, y)
    }

    fn watch_foreground(&mut self, window: Handle) {
        let foreground = native::foreground();
        if std::mem::replace(&mut self.foreground, foreground) != foreground {
            // A player that fills the screen may put itself above all others.
            self.on_main_thread(move || window.raise());
        }
        if self.main.is_none() {
            self.main = self.handle.get_webview_window(MAIN).and_then(|w| w.hwnd().ok()).map(Handle::from);
        }
        // Whoever looks at LINGUA or points at the subtitles is still arranging them.
        if !self.running && (self.takes_mouse || self.main == Some(foreground)) {
            self.until = self.until.max(Some(Instant::now() + ARRANGE));
        }
    }

    fn remember_place(&mut self, window: Handle) {
        let Some(place) = window.rect().filter(|_| self.shown && !self.wanted.overlay.locked) else { return };
        if self.place.replace(place) == Some(place) {
            return;
        }
        let app = self.handle.state::<App>().inner().clone();
        tauri::async_runtime::spawn(async move {
            let stored = app.change_settings(|settings| {
                let overlay = &mut settings.overlay;
                (overlay.x, overlay.y) = (Some(place.x), Some(place.y));
                (overlay.width, overlay.height) = (Some(place.width), Some(place.height));
            });
            if let Err(error) = stored.await {
                tracing::warn!(code = ?error.code, "the place of the subtitles could not be stored");
            }
        });
    }

    fn find_place(&self) -> Rect {
        let screens = self.handle.available_monitors().unwrap_or_default();
        let screens: Vec<Screen> = screens.iter().map(Screen::from).collect();
        if let Some(place) = self.place.or(stored(&self.wanted.overlay)).filter(|place| is_reachable(place, &screens)) {
            return place;
        }
        let main: Option<WebviewWindow> = self.handle.get_webview_window(MAIN);
        let screen = main.and_then(|window| window.current_monitor().ok().flatten());
        let screen = screen.or_else(|| self.handle.primary_monitor().ok().flatten());
        screen.as_ref().map(Screen::from).or(screens.first().copied()).map_or(FALLBACK, |screen| bottom_center(&screen))
    }
}

/// For a computer whose screens are unknown.
const FALLBACK: Rect = Rect { x: 200, y: 600, width: 1_000, height: 240 };

#[derive(Debug, Clone, Copy)]
struct Screen {
    /// Without the task bar.
    area: Rect,
    scale: f64,
}

impl From<&Monitor> for Screen {
    fn from(monitor: &Monitor) -> Self {
        let area = monitor.work_area();
        let area = Rect { x: area.position.x, y: area.position.y, width: area.size.width, height: area.size.height };
        Self { area, scale: monitor.scale_factor() }
    }
}

fn stored(overlay: &OverlaySettings) -> Option<Rect> {
    Some(Rect { x: overlay.x?, y: overlay.y?, width: overlay.width?.max(80), height: overlay.height?.max(40) })
}

/// A screen may have been unplugged. A third of the window is enough to pull it back.
fn is_reachable(place: &Rect, screens: &[Screen]) -> bool {
    let visible: u64 = screens.iter().map(|screen| screen.area.overlap(place)).sum();
    visible * 3 >= u64::from(place.width) * u64::from(place.height)
}

fn bottom_center(screen: &Screen) -> Rect {
    let Screen { area, scale } = *screen;
    let most = f64::from(area.width);
    let width = (most * SHARE_OF_SCREEN).min(WIDEST * scale).max((SMALLEST.0 * scale).min(most));
    let height = (HEIGHT * scale).min(f64::from(area.height) / 2.0);
    let margin = (MARGIN * scale).min(f64::from(area.height) / 8.0);
    Rect {
        x: area.x + ((most - width) / 2.0) as i32,
        y: area.y + (f64::from(area.height) - height - margin) as i32,
        width: width as u32,
        height: height as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: Screen = Screen { area: Rect { x: 0, y: 0, width: 1920, height: 1040 }, scale: 1.0 };
    const LEFT_4K: Screen = Screen { area: Rect { x: -3840, y: -200, width: 3840, height: 2088 }, scale: 2.0 };

    #[test]
    fn the_first_place_is_at_the_bottom_of_the_screen() {
        assert_eq!(bottom_center(&DESK), Rect { x: 384, y: 728, width: 1152, height: 240 });
        let place = bottom_center(&LEFT_4K);
        assert_eq!((place.width, place.height), (2304, 480));
        assert_eq!(DESK.area.overlap(&place), 0);
        assert_eq!(LEFT_4K.area.overlap(&place), 2304 * 480);
    }

    #[test]
    fn it_fits_on_a_small_screen_and_not_across_a_wide_one() {
        let small = Screen { area: Rect { x: 0, y: 0, width: 300, height: 200 }, scale: 1.0 };
        assert_eq!(small.area.overlap(&bottom_center(&small)), 300 * 100);
        let wide = Screen { area: Rect { x: 0, y: 0, width: 5120, height: 1400 }, scale: 1.0 };
        assert_eq!(bottom_center(&wide).width, 1400);
    }

    #[test]
    fn a_window_on_a_missing_screen_comes_back() {
        let on_left = Rect { x: -2000, y: 300, width: 1000, height: 240 };
        assert!(is_reachable(&on_left, &[DESK, LEFT_4K]));
        assert!(!is_reachable(&on_left, &[DESK]));
        // Half of it hangs over the edge, which the user may want.
        assert!(is_reachable(&Rect { x: 1500, y: 900, width: 840, height: 200 }, &[DESK]));
        assert!(!is_reachable(&on_left, &[]));
    }

    #[test]
    fn an_incomplete_place_is_no_place() {
        let overlay = OverlaySettings { x: Some(10), y: Some(20), width: Some(500), ..Default::default() };
        assert_eq!(stored(&overlay), None);
        let overlay = OverlaySettings { height: Some(100), ..overlay };
        assert_eq!(stored(&overlay), Some(Rect { x: 10, y: 20, width: 500, height: 100 }));
    }
}
