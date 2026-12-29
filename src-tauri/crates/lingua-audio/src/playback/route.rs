use super::PlayerEvent;
use lingua_types::{AppError, AppResult};
use std::time::{Duration, Instant};

/// Windows needs a moment after a device was lost. Often the same one is back by then.
const SETTLE: Duration = Duration::from_millis(150);
/// How often a device is looked for while there is none at all.
const RETRY: Duration = Duration::from_secs(1);
/// How often the chosen device is looked for while the default one plays in its place.
const RETURN: Duration = Duration::from_secs(5);

/// Keeps the chosen device open, or the Windows default in its place.
///
/// `open` opens a device by its id, and `None` stands for the default one. `O` is an open device.
pub(super) struct Route<O, F> {
    open: F,
    chosen: Option<String>,
    /// The device to play on.
    pub output: Option<O>,
    /// The chosen device cannot be used, and the listener knows it.
    is_missing: bool,
    next_try: Instant,
}

impl<O, F: Fn(Option<&str>) -> AppResult<O>> Route<O, F> {
    /// Fails when there is no device that could play. Somebody may connect one at any time.
    pub fn new(open: F, chosen: Option<String>, on_event: &mut impl FnMut(PlayerEvent)) -> AppResult<Self> {
        let now = Instant::now();
        let mut route = Self { open, chosen, output: None, is_missing: false, next_try: now };
        match route.connect(now) {
            Err(error) if route.output.is_none() => return Err(error.retryable(true)),
            result => route.report(result, on_event),
        }
        Ok(route)
    }

    pub fn chosen(&self) -> Option<&str> {
        self.chosen.as_deref()
    }

    pub fn choose(&mut self, chosen: Option<String>, now: Instant, on_event: &mut impl FnMut(PlayerEvent)) {
        (self.chosen, self.output) = (chosen, None);
        let result = self.connect(now);
        // A second device that cannot be used is news, although the first one was missing too.
        self.is_missing &= result.is_ok();
        self.report(result, on_event);
    }

    /// Looks for a device when that is necessary. The default one makes room for the chosen one only
    /// while nothing plays, so that no line is cut.
    pub fn keep_open(&mut self, now: Instant, is_idle: bool, on_event: &mut impl FnMut(PlayerEvent)) {
        let is_wanted = self.output.is_none() || (self.is_missing && is_idle);
        if is_wanted && now >= self.next_try {
            let result = self.connect(now);
            self.report(result, on_event);
        }
    }

    /// The open device does not work any more.
    pub fn lost(&mut self, error: AppError, now: Instant, on_event: &mut impl FnMut(PlayerEvent)) {
        self.output = None;
        self.next_try = now + SETTLE;
        self.report(Err(error), on_event);
    }

    /// The error says why the chosen device is not the one that plays.
    fn connect(&mut self, now: Instant) -> AppResult<()> {
        let result = (self.open)(self.chosen()).map(|output| self.output = Some(output));
        if result.is_err() {
            if self.output.is_none() && self.chosen.is_some() {
                self.output = (self.open)(None).ok();
            }
            self.next_try = now + if self.output.is_some() { RETURN } else { RETRY };
        }
        result
    }

    /// Tells the listener once that the chosen device fails, and once that it plays again.
    fn report(&mut self, result: AppResult<()>, on_event: &mut impl FnMut(PlayerEvent)) {
        let was_missing = std::mem::replace(&mut self.is_missing, result.is_err());
        match result {
            Ok(()) if was_missing => on_event(PlayerEvent::DeviceReady),
            Err(mut error) if !was_missing => {
                if self.chosen.is_some() {
                    let advice = error.hint.take().map_or(String::new(), |hint| hint + " ");
                    error.hint = Some(advice + "For now the voice uses the Windows default device.");
                }
                on_event(PlayerEvent::DeviceProblem(error));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::ErrorCode;
    use std::cell::RefCell;

    /// Playback devices of a computer. The first one is the default.
    struct Devices {
        connected: RefCell<Vec<&'static str>>,
        /// How often a device was opened, or not.
        attempts: RefCell<Vec<Option<String>>>,
    }

    impl Devices {
        fn new(connected: &[&'static str]) -> Self {
            Self { connected: RefCell::new(connected.to_vec()), attempts: RefCell::default() }
        }

        fn open(&self, id: Option<&str>) -> AppResult<&'static str> {
            self.attempts.borrow_mut().push(id.map(str::to_owned));
            let connected = self.connected.borrow();
            let found = connected.iter().find(|name| id.is_none_or(|id| id == **name));
            found.copied().ok_or_else(|| AppError::new(ErrorCode::NoAudioDevice, "It is not connected."))
        }
    }

    /// `P` for a problem, `R` for a device that is ready again.
    fn log(events: &[PlayerEvent]) -> String {
        let letter = |event: &PlayerEvent| match event {
            PlayerEvent::DeviceProblem(_) => 'P',
            PlayerEvent::DeviceReady => 'R',
            other => panic!("{other:?}"),
        };
        events.iter().map(letter).collect()
    }

    #[test]
    fn the_default_device_plays_while_the_chosen_one_is_missing() {
        let devices = Devices::new(&["speakers"]);
        let mut events = vec![];
        let on_event = &mut |event| events.push(event);
        let route = Route::new(|id| devices.open(id), Some("headset".into()), on_event).unwrap();
        assert_eq!(route.output, Some("speakers"));
        let [PlayerEvent::DeviceProblem(error)] = events.as_slice() else { panic!("{events:?}") };
        assert_eq!(error.message, "It is not connected.");
        assert_eq!(error.hint.as_deref(), Some("For now the voice uses the Windows default device."));
    }

    #[test]
    fn a_computer_without_a_device_cannot_play() {
        let devices = Devices::new(&[]);
        for chosen in [None, Some("headset".into())] {
            let on_event = &mut |event| panic!("{event:?}");
            let error = Route::new(|id| devices.open(id), chosen, on_event).err().unwrap();
            assert!(error.retryable, "somebody may connect one");
        }
    }

    #[test]
    fn the_voice_returns_to_the_chosen_device_between_two_lines() {
        let devices = Devices::new(&["speakers"]);
        let mut events = vec![];
        let on_event = &mut |event| events.push(event);
        let mut route = Route::new(|id| devices.open(id), Some("headset".into()), on_event).unwrap();
        let start = Instant::now();

        devices.connected.borrow_mut().push("headset");
        route.keep_open(start + RETURN, false, on_event);
        assert_eq!(route.output, Some("speakers"), "a line was cut");
        route.keep_open(start + RETURN, true, on_event);
        assert_eq!(route.output, Some("headset"));
        route.keep_open(start + RETURN * 3, true, on_event);
        assert_eq!(devices.attempts.borrow().len(), 3, "a device that works is left alone");
        assert_eq!(log(&events), "PR");
    }

    #[test]
    fn a_missing_device_is_looked_for_now_and_then() {
        let devices = Devices::new(&["speakers"]);
        let on_event = &mut |_| {};
        let mut route = Route::new(|id| devices.open(id), Some("headset".into()), on_event).unwrap();
        let start = Instant::now();
        devices.attempts.borrow_mut().clear();
        for ms in (0..20_000).step_by(10) {
            route.keep_open(start + Duration::from_millis(ms), true, on_event);
        }
        assert_eq!(route.output, Some("speakers"));
        let attempts = devices.attempts.borrow();
        assert!((3..=4).contains(&attempts.len()), "{attempts:?}");
    }

    #[test]
    fn a_device_that_was_lost_is_opened_again() {
        let devices = Devices::new(&["speakers", "headset"]);
        let mut events = vec![];
        let on_event = &mut |event| events.push(event);
        let mut route = Route::new(|id| devices.open(id), Some("headset".into()), on_event).unwrap();
        let lost = || AppError::new(ErrorCode::AudioDeviceLost, "It is gone.");
        let now = Instant::now();

        // A short interruption.
        route.lost(lost(), now, on_event);
        route.keep_open(now, true, on_event);
        assert_eq!(route.output, None);
        route.keep_open(now + SETTLE, true, on_event);
        assert_eq!(route.output, Some("headset"));

        // Everything is unplugged, and only the speakers come back.
        devices.connected.borrow_mut().clear();
        route.lost(lost(), now, on_event);
        route.keep_open(now + SETTLE, true, on_event);
        assert_eq!(route.output, None);
        devices.connected.borrow_mut().push("speakers");
        route.keep_open(now + SETTLE + RETRY, false, on_event);
        assert_eq!(route.output, Some("speakers"));
        assert_eq!(log(&events), "PRP");
    }

    #[test]
    fn another_choice_is_opened_at_once_and_reported_when_it_fails() {
        let devices = Devices::new(&["speakers", "headset"]);
        let mut events = vec![];
        let on_event = &mut |event| events.push(event);
        let mut route = Route::new(|id| devices.open(id), None, on_event).unwrap();
        let now = Instant::now();
        for (choice, plays) in
            [("headset", "headset"), ("tv", "speakers"), ("monitor", "speakers"), ("headset", "headset")]
        {
            route.choose(Some(choice.into()), now, on_event);
            assert_eq!(route.output, Some(plays));
        }
        assert_eq!(log(&events), "PPR", "both missing devices, and the one that works");
    }
}
