//! The window with the subtitles. It floats above everything else and stays out of the way.
//!
//! A thread of its own watches the mouse while the window is visible. The window takes the mouse only
//! where the page has something to click on, and lets it through everywhere else. Otherwise an
//! invisible window would cover the buttons of the video player.

use crate::main_window::{self, MAIN};
use crate::native::{self, Handle, Rect};
use crate::recovery::{self, Damage};
use lingua_app::App;
use lingua_types::{AppEvent, EngineState, OutputFeatures, OverlaySettings, Settings};
use serde::Deserialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const LABEL: &str = "overlay";
/// Tells the page that the subtitles stay after all.
const STAY_EVENT_NAME: &str = "lingua:stay";

/// How often the mouse is looked at while the window is visible.
const TICK: Duration = Duration::from_millis(60);
/// The last line stays for a moment after the session. The page keeps it until the window is gone.
const LINGER: Duration = Duration::from_millis(2_500);
/// After a failure the window says why LINGUA has stopped, and that takes longer to read.
const EXPLAIN: Duration = Duration::from_secs(7);
/// A window that is being arranged stays this long after the user has turned to something else.
const ARRANGE: Duration = Duration::from_secs(8);
/// How often in a row LINGUA goes above the window in front. Some, like the start menu, stay on top whatever it does.
const TRIES: u32 = 10;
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
    Broken(Damage),
    BringBack,
    Toggle,
    Dismiss,
    Stay,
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
        Self { overlay: settings.overlay.clone(), has_subtitles: has_subtitles(settings.features) }
    }
}

/// Why the window is on the screen, and until when.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Reason {
    Session,
    /// A session has just ended.
    Ending(Instant),
    /// Nothing is running. The user wants to see where the window is and what it looks like.
    Arranging(Instant),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// Puts the window into its place and shows it. A visible one only moves.
    Show,
    Hide,
}

/// Decides when the window is visible and where. The time is an argument, and nothing here touches the window.
struct Plan {
    wanted: Wanted,
    reason: Option<Reason>,
    /// The window does not work. It is tried again with the next news about a session, or when the user asks for it.
    is_broken: bool,
    shown: bool,
    /// Where LINGUA has put the window. `None` until it is shown for the first time, and after a reset.
    place: Option<Rect>,
    /// The last move that is not stored yet.
    moved: Option<Instant>,
}

impl Plan {
    fn new(wanted: Wanted) -> Self {
        Self { wanted, reason: None, is_broken: false, shown: false, place: None, moved: None }
    }

    fn next_step(&self, now: Instant) -> Option<Step> {
        match (self.shown, self.is_visible(now)) {
            (false, true) => Some(Step::Show),
            (true, true) if self.place.is_none() => Some(Step::Show),
            (true, false) => Some(Step::Hide),
            _ => None,
        }
    }

    fn is_visible(&self, now: Instant) -> bool {
        let has_reason = match self.reason {
            Some(Reason::Session) => true,
            Some(Reason::Ending(until) | Reason::Arranging(until)) => now < until,
            None => false,
        };
        has_reason && !self.is_broken && self.wanted.overlay.visible && self.wanted.has_subtitles
    }

    fn change_settings(&mut self, wanted: Wanted, now: Instant) {
        let old = std::mem::replace(&mut self.wanted, wanted).overlay;
        let new = &self.wanted.overlay;
        let switches = |o: &OverlaySettings| (o.visible, o.locked, o.click_through);
        if old.x.is_some() && new.x.is_none() {
            self.bring_back(now);
        } else if switches(&old) != switches(new) {
            // The user wants to see what a switch does, also when nothing is running.
            self.arrange(now);
        }
    }

    /// Back to the first place.
    fn bring_back(&mut self, now: Instant) {
        // This may come before the settings that say the same.
        forget_place(&mut self.wanted.overlay);
        (self.place, self.moved) = (None, None);
        self.arrange(now);
    }

    fn follow(&mut self, state: EngineState, now: Instant) {
        if is_session(state) {
            (self.reason, self.is_broken) = (Some(Reason::Session), false);
        } else if self.reason == Some(Reason::Session) {
            let stays = if state == EngineState::Failed { EXPLAIN } else { LINGER };
            self.reason = Some(Reason::Ending(now + stays));
        }
    }

    fn arrange(&mut self, now: Instant) {
        self.is_broken = false;
        if self.reason != Some(Reason::Session) {
            self.reason = Some(Reason::Arranging(now + ARRANGE));
        }
    }

    /// Whoever points at the window or looks at LINGUA is still arranging it. Nobody can arrange a locked window,
    /// so looking does not keep that one. What a session has left behind goes in any case.
    fn keep(&mut self, is_pointed_at: bool, is_lingua_in_front: bool, now: Instant) {
        let is_busy = is_pointed_at || (is_lingua_in_front && !self.wanted.overlay.locked);
        if let Some(Reason::Arranging(until)) = &mut self.reason
            && is_busy
        {
            *until = now + ARRANGE;
        }
    }

    fn dismiss(&mut self) {
        if self.reason != Some(Reason::Session) {
            self.reason = None;
        }
    }

    fn toggle(&mut self, now: Instant) {
        if self.shown { self.dismiss() } else { self.arrange(now) }
    }

    /// The window was moved. A locked one is only moved by Windows, and that does not count.
    fn note_move(&mut self, now: Instant) {
        if self.shown && !self.wanted.overlay.locked {
            self.moved = Some(now);
        }
    }

    fn has_come_to_rest(&self, now: Instant) -> bool {
        self.moved.is_some_and(|moved| now.duration_since(moved) > REST)
    }

    /// Takes over where the window is now. Returns whether this is a new place that has to be stored.
    fn settle(&mut self, place: Rect) -> bool {
        self.moved.take().is_some() && self.place.replace(place) != Some(place)
    }
}

/// The window in front. It must not cover the subtitles.
#[derive(Default)]
struct Front {
    window: Option<Handle>,
    /// How often in a row it was found above the subtitles.
    tries: u32,
}

impl Front {
    /// Returns whether the subtitles have to go up again. A player may put itself above all others, also long after it
    /// has come to the front, and more than once.
    fn look_at(&mut self, window: Handle, is_above: bool) -> bool {
        if self.window.replace(window) != Some(window) {
            self.tries = 0;
            return true;
        }
        self.tries = if is_above { self.tries + 1 } else { 0 };
        (1..=TRIES).contains(&self.tries)
    }
}

/// Between START and the end of the last line.
pub fn is_session(state: EngineState) -> bool {
    !matches!(state, EngineState::Idle | EngineState::Failed)
}

pub fn has_subtitles(features: OutputFeatures) -> bool {
    features.original_subtitles || features.translated_subtitles
}

/// The window goes back to its first place.
pub fn forget_place(overlay: &mut OverlaySettings) {
    (overlay.x, overlay.y, overlay.width, overlay.height) = (None, None, None, None);
}

/// The way to the thread that keeps the window.
pub struct Overlay {
    keeper: Mutex<Sender<Message>>,
    /// The page says that the subtitles are hidden, and which keys bring them back. The window goes a moment later.
    says_goodbye: AtomicBool,
}

impl Overlay {
    pub fn start(handle: &AppHandle, settings: &Settings) -> std::io::Result<Self> {
        let (sender, messages) = channel();
        let keeper = Keeper {
            handle: handle.clone(),
            window: None,
            plan: Plan::new(settings.into()),
            area: None,
            takes_mouse: false,
            front: Front::default(),
        };
        std::thread::Builder::new().name("lingua-overlay".into()).spawn(move || keeper.run(&messages))?;
        Ok(Self::new(sender))
    }

    fn new(keeper: Sender<Message>) -> Self {
        Self { keeper: Mutex::new(keeper), says_goodbye: AtomicBool::new(false) }
    }

    fn send(&self, message: Message) {
        // The thread ends only with the program.
        let _ = self.keeper.lock().unwrap_or_else(|e| e.into_inner()).send(message);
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

    /// Puts the window into its first place, at once when it is visible.
    pub fn bring_back(&self) {
        self.send(Message::BringBack);
    }

    /// Without a session: shows the window for a while, or hides it again.
    pub fn toggle(&self) {
        self.send(Message::Toggle);
    }

    /// Hides the window that is only there to be arranged. A session shows it again.
    pub fn dismiss(&self) {
        self.send(Message::Dismiss);
    }

    pub fn set_goodbye(&self, says_goodbye: bool) {
        self.says_goodbye.store(says_goodbye, Ordering::SeqCst);
    }

    /// Brings the subtitles back while the window says goodbye. Returns whether it did.
    pub fn stay(&self) -> bool {
        // Only once, because a page that has broken down does not take its goodbye back.
        let says_goodbye = self.says_goodbye.swap(false, Ordering::SeqCst);
        if says_goodbye {
            self.send(Message::Stay);
        }
        says_goodbye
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
    plan: Plan,
    area: Option<MouseArea>,
    takes_mouse: bool,
    front: Front,
}

impl Keeper {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let message = if self.plan.shown {
                messages.recv_timeout(TICK)
            } else {
                messages.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match message {
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => {
                    self.plan.reason = None;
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
        let now = Instant::now();
        match message {
            Message::Settings(wanted) => {
                self.plan.change_settings(wanted, now);
                if let Some(window) = self.window {
                    let resizable = !self.plan.wanted.overlay.locked;
                    self.on_main_thread(move || window.allow_resizing(resizable));
                }
            }
            Message::Status(state) => self.plan.follow(state, now),
            Message::MouseArea(area) => self.area = area,
            Message::Moved => self.plan.note_move(now),
            Message::Broken(damage) => self.replace(damage),
            Message::BringBack => self.plan.bring_back(now),
            Message::Toggle => self.plan.toggle(now),
            Message::Dismiss => self.plan.dismiss(),
            Message::Stay => {
                self.plan.arrange(now);
                if let Err(error) = self.handle.emit_to(LABEL, STAY_EVENT_NAME, ()) {
                    tracing::warn!(%error, "the subtitle window did not hear that it stays");
                }
            }
            Message::Quit => {}
        }
    }

    /// Takes a broken window away, so that no error page covers the film. A new one comes when it is needed,
    /// and that may be at once.
    fn replace(&mut self, damage: Damage) {
        let Some(window) = self.handle.get_webview_window(LABEL) else { return };
        // The new page tells where it needs the mouse.
        (self.window, self.area, self.plan.shown) = (None, None, false);
        self.plan.is_broken = damage == Damage::Lasting;
        if let Err(error) = recovery::remove(&window) {
            tracing::error!(%error, "the broken subtitle window could not be removed");
        }
    }

    fn on_main_thread(&self, work: impl FnOnce() + Send + 'static) {
        if let Err(error) = self.handle.run_on_main_thread(work) {
            tracing::warn!(%error, "the subtitle window could not be changed");
        }
    }

    fn update(&mut self) {
        let step = self.plan.next_step(Instant::now());
        if step == Some(Step::Show) {
            self.show();
        }
        let Some(window) = self.window else { return };
        if step == Some(Step::Hide) {
            self.remember_place(window);
            self.on_main_thread(move || window.hide());
            self.plan.shown = false;
        }
        if !self.plan.shown {
            return;
        }
        self.watch_mouse(window);
        self.watch_foreground(window);
        if self.plan.has_come_to_rest(Instant::now()) && !native::is_mouse_pressed() {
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
                    self.plan.is_broken = true;
                    return;
                }
            },
        };
        let place = self.find_place();
        self.plan.place = Some(place);
        let resizable = !self.plan.wanted.overlay.locked;
        self.on_main_thread(move || {
            window.float();
            window.allow_resizing(resizable);
            window.let_mouse_through(true);
            window.place(place);
            // On a screen with another scale, Windows changes the size after the window has arrived there.
            window.place(place);
            window.show();
        });
        (self.plan.shown, self.takes_mouse) = (true, false);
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
        let handle = self.handle.clone();
        recovery::watch(&window, move |damage| handle.state::<Overlay>().send(Message::Broken(damage)))?;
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
        let overlay = &self.plan.wanted.overlay;
        if overlay.locked && overlay.click_through {
            return false;
        }
        let (Some(area), Some(rect), Some((x, y))) = (self.area, window.rect(), native::mouse()) else { return false };
        Rect { x: rect.x + area.x, y: rect.y + area.y, width: area.width, height: area.height }.contains(x, y)
    }

    fn watch_foreground(&mut self, window: Handle) {
        let foreground = native::foreground();
        if self.front.look_at(foreground, foreground.is_above(window)) {
            self.on_main_thread(move || window.raise());
        }
        self.plan.keep(self.takes_mouse, foreground.is_own(), Instant::now());
    }

    fn remember_place(&mut self, window: Handle) {
        let Some(place) = window.rect().filter(|place| self.plan.settle(*place)) else { return };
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
        let known = self.plan.place.or(stored(&self.plan.wanted.overlay));
        if let Some(place) = known.filter(|place| is_reachable(place, &screens)) {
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
    use windows::Win32::Foundation::HWND;

    const SECOND: Duration = Duration::from_secs(1);

    fn plan(reason: Option<Reason>) -> Plan {
        Plan { reason, ..Plan::new((&Settings::default()).into()) }
    }

    /// What the thread does when it shows the window.
    fn show(plan: &mut Plan, place: Rect) {
        (plan.shown, plan.place) = (true, Some(place));
    }

    #[test]
    fn after_a_session_the_window_goes_although_the_user_looks_at_lingua() {
        let end = Instant::now();
        let mut plan = plan(None);
        plan.follow(EngineState::Listening, end - SECOND);
        assert!(plan.is_visible(end));
        plan.follow(EngineState::Idle, end);
        plan.keep(true, true, end + SECOND);
        assert!(plan.is_visible(end + SECOND));
        assert!(!plan.is_visible(end + LINGER));
    }

    #[test]
    fn a_failure_stays_until_it_is_read() {
        let end = Instant::now();
        let mut plan = plan(Some(Reason::Session));
        plan.follow(EngineState::Failed, end);
        // Later news about the same state do not prolong it.
        plan.follow(EngineState::Failed, end + SECOND);
        assert!(plan.is_visible(end + LINGER));
        assert!(!plan.is_visible(end + EXPLAIN));
    }

    #[test]
    fn a_window_that_is_being_arranged_stays_until_the_user_turns_away() {
        let start = Instant::now();
        let mut plan = plan(None);
        assert!(!plan.is_visible(start));
        plan.arrange(start);
        let turned_away = start + ARRANGE - SECOND;
        plan.keep(false, true, turned_away);
        plan.keep(false, false, turned_away + SECOND / 2);
        plan.follow(EngineState::Idle, turned_away);
        assert!(plan.is_visible(start + ARRANGE));
        assert!(!plan.is_visible(turned_away + ARRANGE));
    }

    #[test]
    fn a_locked_window_shows_only_for_a_while_where_it_is() {
        let start = Instant::now();
        let mut plan = plan(None);
        let mut wanted = plan.wanted.clone();
        wanted.overlay.locked = true;
        plan.change_settings(wanted, start);
        assert!(plan.is_visible(start));
        plan.keep(false, true, start + SECOND);
        assert!(!plan.is_visible(start + ARRANGE));
        // The mouse is on its way to the button that unlocks it.
        plan.keep(true, true, start + SECOND);
        assert!(plan.is_visible(start + ARRANGE));
    }

    #[test]
    fn the_shortcut_shows_the_window_and_sends_it_away_again() {
        let now = Instant::now();
        let mut plan = plan(None);
        plan.toggle(now);
        assert_eq!(plan.next_step(now), Some(Step::Show));
        show(&mut plan, bottom_center(&DESK));
        plan.toggle(now);
        assert_eq!(plan.next_step(now), Some(Step::Hide));
        assert!(plan.wanted.overlay.visible);
    }

    #[test]
    fn the_shortcut_brings_the_subtitles_back_while_the_window_says_goodbye() {
        let (keeper, messages) = channel();
        let overlay = Overlay::new(keeper);
        assert!(!overlay.stay());
        overlay.set_goodbye(true);
        assert!(overlay.stay());
        assert!(matches!(messages.try_recv(), Ok(Message::Stay)));
        // The page may have broken down. From now on the shortcut does what it always does.
        assert!(!overlay.stay());
        overlay.set_goodbye(true);
        overlay.set_goodbye(false);
        assert!(!overlay.stay());
        assert!(messages.try_recv().is_err());
    }

    #[test]
    fn a_window_that_does_not_work_is_tried_again_in_the_next_session() {
        let now = Instant::now();
        let mut plan = plan(Some(Reason::Session));
        assert_eq!(plan.next_step(now), Some(Step::Show));
        plan.is_broken = true;
        assert_eq!(plan.next_step(now), None);
        plan.follow(EngineState::Idle, now);
        assert_eq!(plan.next_step(now), None);
        plan.follow(EngineState::Starting, now);
        assert_eq!(plan.next_step(now), Some(Step::Show));
    }

    #[test]
    fn a_window_that_the_user_brings_back_stays_for_the_whole_session() {
        let now = Instant::now();
        let mut plan = plan(Some(Reason::Session));
        plan.is_broken = true;
        plan.arrange(now);
        assert!(plan.is_visible(now + 2 * ARRANGE));
    }

    #[test]
    fn nothing_but_the_settings_hides_the_subtitles_of_a_session() {
        let now = Instant::now();
        let mut plan = plan(Some(Reason::Session));
        show(&mut plan, bottom_center(&DESK));
        plan.arrange(now);
        plan.toggle(now);
        plan.dismiss();
        assert!(plan.is_visible(now + 2 * ARRANGE));
        plan.wanted.has_subtitles = false;
        assert!(!plan.is_visible(now));
        (plan.wanted.has_subtitles, plan.wanted.overlay.visible) = (true, false);
        assert!(!plan.is_visible(now));
    }

    #[test]
    fn a_reset_moves_a_window_that_is_visible() {
        let now = Instant::now();
        let place = bottom_center(&DESK);
        let mut plan = plan(Some(Reason::Session));
        assert_eq!(plan.next_step(now), Some(Step::Show));
        show(&mut plan, place);
        assert_eq!(plan.next_step(now), None);
        // Nothing was stored, so the settings do not change. The message alone has to be enough.
        plan.bring_back(now);
        assert_eq!(plan.next_step(now), Some(Step::Show));

        show(&mut plan, place);
        let mut stored = plan.wanted.clone();
        stored.overlay.x = Some(-2000);
        plan.change_settings(stored.clone(), now);
        assert_eq!(plan.next_step(now), None);
        forget_place(&mut stored.overlay);
        plan.change_settings(stored, now);
        assert_eq!(plan.next_step(now), Some(Step::Show));
    }

    #[test]
    fn a_reset_shows_where_the_window_is_now() {
        let now = Instant::now();
        let mut plan = plan(None);
        plan.wanted.overlay = OverlaySettings { x: Some(-2000), y: Some(0), width: Some(500), ..Default::default() };
        // The settings that say the same may arrive later.
        plan.bring_back(now);
        assert_eq!(plan.next_step(now), Some(Step::Show));
        assert_eq!(plan.wanted.overlay, OverlaySettings::default());
        show(&mut plan, bottom_center(&DESK));
        assert_eq!(plan.next_step(now + ARRANGE), Some(Step::Hide));
    }

    #[test]
    fn a_move_right_before_locking_is_not_lost() {
        let now = Instant::now();
        let (first, second) = (bottom_center(&DESK), Rect { x: 10, y: 10, width: 500, height: 200 });
        let mut plan = plan(Some(Reason::Session));
        show(&mut plan, first);
        plan.note_move(now);
        plan.wanted.overlay.locked = true;
        assert!(!plan.has_come_to_rest(now + REST));
        assert!(plan.has_come_to_rest(now + 2 * REST));
        assert!(plan.settle(second));
        assert_eq!(plan.place, Some(second));
        // Nobody drags a locked window. It moves only when Windows changes the screens.
        plan.note_move(now);
        assert!(!plan.settle(first));
    }

    #[test]
    fn a_place_that_lingua_has_chosen_is_not_stored() {
        let now = Instant::now();
        let mut plan = plan(Some(Reason::Session));
        show(&mut plan, bottom_center(&DESK));
        plan.note_move(now);
        assert!(!plan.settle(bottom_center(&DESK)));
        assert!(!plan.has_come_to_rest(now + 2 * REST));
    }

    fn window(number: usize) -> Handle {
        HWND(number as *mut _).into()
    }

    #[test]
    fn a_player_that_goes_up_twice_in_a_row_does_not_stay_above_the_subtitles() {
        let (player, mut front) = (window(1), Front::default());
        assert!(front.look_at(player, false));
        assert!(!front.look_at(player, false));
        // It fills the screen, and puts itself above all others once more before the next look.
        assert!(front.look_at(player, true));
        assert!(front.look_at(player, true));
        assert!(!front.look_at(player, false));
        assert!(front.look_at(player, true));
    }

    #[test]
    fn a_window_that_nothing_can_cover_is_left_alone() {
        let mut front = Front::default();
        for menu in [1, 2] {
            let tries = (0..100).filter(|_| front.look_at(window(menu), true)).count();
            assert!((2..20).contains(&tries), "{tries}");
        }
    }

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
