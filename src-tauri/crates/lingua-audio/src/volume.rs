//! Turns the original sound down while LINGUA speaks, and always back up again.
//!
//! Windows remembers the volume of an application across restarts, so leaving it
//! low would make a browser quiet for good. Four rules prevent that:
//! 1. The volume the user chose is written to a journal file before the first change.
//! 2. Every session has its own entry there, because two windows of one program can
//!    have different volumes.
//! 3. What could not be restored, for example because the application was closed
//!    or LINGUA crashed, is restored as soon as the application plays again.
//! 4. When the user moves a volume slider meanwhile, the user wins.

use crate::capture::CaptureControl;
use crate::com::ComGuard;
use crate::process::{self, ProcessTable};
use crate::sessions::{self, SessionHandle};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Volume factor that is inaudible next to a voice, yet keeps the signal intact
/// for the recogniser. A real mute would silence the capture as well.
pub const MUTED_LEVEL: f32 = 0.002;

const TICK: Duration = Duration::from_millis(15);
const RESCAN: Duration = Duration::from_millis(600);
/// How often LINGUA looks for applications that are still to be restored while nobody controls the volume.
const LOOK_AGAIN: Duration = Duration::from_secs(2);
const FADE_DOWN: Duration = Duration::from_millis(120);
const FADE_UP: Duration = Duration::from_millis(350);

/// Whose volume LINGUA controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VolumeTarget {
    AllApplications,
    /// Main process of one application.
    Application(u32),
    /// Id of a playback device. Everything that plays there.
    Device(String),
}

impl VolumeTarget {
    /// Whether it includes what a process plays on a device.
    fn includes(&self, process_id: u32, device_id: Option<&str>, processes: &ProcessTable) -> bool {
        match self {
            Self::AllApplications => true,
            Self::Application(root) => processes.is_within(process_id, *root),
            Self::Device(id) => device_id == Some(id),
        }
    }
}

/// Looks after the volumes of other applications as long as LINGUA runs.
///
/// One thread does it for everybody who asks. So a new control never meets volumes that the
/// previous one has not restored yet.
pub struct Volumes {
    controls: Sender<Control>,
}

struct Control {
    target: VolumeTarget,
    level: Receiver<f32>,
    capture: Arc<CaptureControl>,
    /// Dropped once everything is restored.
    _done: Sender<()>,
}

impl Volumes {
    /// Restores at once what an earlier run could not restore.
    pub fn new(journal: PathBuf) -> Self {
        let (controls, wanted) = channel();
        let thread = std::thread::Builder::new().name("lingua-volume".into()).spawn(move || {
            let _com = ComGuard::new();
            look_after(Keeper::new(WindowsMixer::default(), Ledger::load(journal)), &wanted, LOOK_AGAIN);
        });
        if let Err(error) = thread {
            tracing::error!(%error, "nobody controls the volumes, so they stay as they are");
        }
        Self { controls }
    }

    /// Takes control of the volume of what `capture` hears. It receives the inverse gain, so
    /// recognition does not notice the change.
    pub fn control(&self, target: VolumeTarget, capture: Arc<CaptureControl>) -> OriginalVolume {
        let (level, wanted) = channel();
        let (done, restored) = channel();
        let _ = self.controls.send(Control { target, level: wanted, capture, _done: done });
        OriginalVolume { level: Some(level), restored: Mutex::new(restored) }
    }
}

/// Controls the volume of the original sound. Dropping it restores everything.
pub struct OriginalVolume {
    level: Option<Sender<f32>>,
    restored: Mutex<Receiver<()>>,
}

impl OriginalVolume {
    /// 1.0 is the original volume.
    pub fn set_level(&self, level: f32) {
        if let Some(tx) = &self.level {
            let _ = tx.send(level.clamp(MUTED_LEVEL, 1.0));
        }
    }
}

impl Drop for OriginalVolume {
    fn drop(&mut self) {
        self.level = None; // ends the control, which restores the volumes
        let _ = self.restored.get_mut().unwrap_or_else(|e| e.into_inner()).recv();
    }
}

/// Serves one control after the other. In between it restores what is left to restore, because an
/// application that was closed while it was low may come back at any time.
fn look_after<M: Mixer>(mut keeper: Keeper<M>, controls: &Receiver<Control>, look_again: Duration) {
    let mut pause = Duration::ZERO;
    loop {
        let wait = if keeper.ledger.changes.is_empty() { Duration::MAX } else { pause };
        match controls.recv_timeout(wait) {
            Ok(control) => serve(&mut keeper, &control),
            Err(RecvTimeoutError::Timeout) => keeper.restore(),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        pause = look_again;
    }
}

fn serve<M: Mixer>(keeper: &mut Keeper<M>, control: &Control) {
    let mut fade = Fade::new();
    let mut looked: Option<Instant> = None;
    loop {
        if looked.is_none_or(|at| at.elapsed() >= RESCAN) {
            looked = Some(Instant::now());
            keeper.look(Some(&control.target));
        }
        let level = fade.level(Instant::now());
        control.capture.set_makeup_gain(keeper.apply(level, !fade.done()));
        let idle = if fade.done() { RESCAN } else { TICK };
        match control.level.recv_timeout(idle) {
            Ok(level) => fade.start(level, Instant::now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    keeper.restore();
    control.capture.set_makeup_gain(1.0);
}

/// Moves the level evenly in decibels, which sounds smooth.
struct Fade {
    from: f32,
    to: f32,
    started: Instant,
    length: Duration,
    finished: bool,
}

impl Fade {
    fn new() -> Self {
        Self { from: 1.0, to: 1.0, started: Instant::now(), length: FADE_UP, finished: true }
    }

    fn start(&mut self, to: f32, now: Instant) {
        if to == self.to {
            return;
        }
        self.from = self.level(now);
        self.length = if to < self.from { FADE_DOWN } else { FADE_UP };
        (self.to, self.started, self.finished) = (to, now, false);
    }

    fn done(&self) -> bool {
        self.finished
    }

    fn level(&mut self, now: Instant) -> f32 {
        let t = now.duration_since(self.started).as_secs_f32() / self.length.as_secs_f32();
        if t >= 1.0 {
            self.finished = true;
            return self.to;
        }
        self.from * (self.to / self.from).powf(t)
    }
}

/// A slider of the Windows mixer: the volume of one session that is open.
#[derive(Clone)]
struct Slider {
    instance: String,
    process_id: u32,
    /// The same for all windows of a program that play on the same device.
    program: String,
    /// LINGUA listens to it.
    is_target: bool,
    /// Sound comes out of it at this moment.
    is_heard: bool,
    volume: f32,
}

impl Slider {
    fn session(&self) -> Session {
        (self.instance.clone(), self.process_id)
    }
}

/// The part of the Windows mixer that is needed here. Replaced by a fake in tests.
trait Mixer {
    /// Looks for the sessions of this moment. LINGUA listens to those of the `target`.
    fn refresh(&mut self, target: Option<&VolumeTarget>);
    /// Ends the hold on the sessions. Windows keeps a closed one alive as long as somebody holds it.
    fn let_go(&mut self);
    fn sliders(&self) -> Vec<Slider>;
    fn set_volume(&self, instance: &str, volume: f32) -> bool;
    fn is_running(&self, process_id: u32) -> bool;
}

#[derive(Default)]
struct WindowsMixer {
    sessions: BTreeMap<String, WindowsSession>,
    /// Windows did not say which sessions there are.
    is_blind: bool,
}

struct WindowsSession {
    program: String,
    is_target: bool,
    handle: SessionHandle,
}

impl Mixer for WindowsMixer {
    fn refresh(&mut self, target: Option<&VolumeTarget>) {
        let (sessions, devices) = match sessions::all() {
            Ok(found) => found,
            Err(error) => {
                // LINGUA looks again soon, so this is said once.
                if !std::mem::replace(&mut self.is_blind, true) {
                    tracing::warn!(%error, "the volumes of other programs stay as they are");
                }
                return;
            }
        };
        self.is_blind = false;
        let devices: Vec<_> = devices.iter().map(sessions::device_id).collect();
        let table = ProcessTable::snapshot();
        let own = std::process::id();
        self.sessions = sessions
            .into_iter()
            .filter(|s| !table.is_within(s.process_id, own))
            .filter_map(|handle| {
                let device = devices[handle.device_index].as_deref();
                let is_target = target.is_some_and(|t| t.includes(handle.process_id, device, &table));
                Some((handle.instance()?, WindowsSession { program: handle.identifier()?, is_target, handle }))
            })
            .collect();
    }

    fn let_go(&mut self) {
        self.sessions.clear();
    }

    fn sliders(&self) -> Vec<Slider> {
        let slider = |(instance, session): (&String, &WindowsSession)| {
            Some(Slider {
                instance: instance.clone(),
                process_id: session.handle.process_id,
                program: session.program.clone(),
                is_target: session.is_target,
                is_heard: session.handle.peak() > 0.0,
                volume: session.handle.get_volume()?,
            })
        };
        self.sessions.iter().filter_map(slider).collect()
    }

    fn set_volume(&self, instance: &str, volume: f32) -> bool {
        self.sessions.get(instance).is_some_and(|s| s.handle.set_volume(volume))
    }

    fn is_running(&self, process_id: u32) -> bool {
        process::is_running(process_id)
    }
}

/// Difference that is rounding and not a moved slider.
const SAME: f32 = 0.004;

/// The instance of a session, and the process that began it.
type Session = (String, u32);

/// What LINGUA did to the volume of one session.
struct Change {
    /// `None` when the session is over. Then the entry only matters because Windows gives a new
    /// session the volume of an earlier one of its program.
    session: Option<Session>,
    program: String,
    /// The volume the user chose.
    original: f32,
    /// The volume LINGUA set. Unknown while it moves, because the journal is not written for every step.
    ours: Option<f32>,
    /// Sessions of the program that were open after this one was over.
    later: HashSet<Session>,
}

impl Change {
    fn is_of(&self, slider: &Slider) -> bool {
        self.session.as_ref().is_some_and(|(instance, _)| *instance == slider.instance)
    }

    /// How far a volume is from the one LINGUA set. `None` when the user has set it.
    fn distance(&self, volume: f32) -> Option<f32> {
        match self.ours {
            Some(ours) => Some((volume - ours).abs()).filter(|d| *d <= SAME),
            // LINGUA only turns down.
            None => (volume <= self.original).then_some(SAME),
        }
    }
}

/// Volumes that are not what the user chose, mirrored to a file.
struct Ledger {
    path: PathBuf,
    changes: Vec<Change>,
    /// Content of the file.
    written: Vec<u8>,
    /// The file could not be written the last time.
    is_stuck: bool,
}

/// A [`Change`] in the file.
type Entry = (Option<Session>, String, f32, Option<f32>);

impl Ledger {
    fn load(path: PathBuf) -> Self {
        let written = std::fs::read(&path).unwrap_or_default();
        Self { path, changes: Self::parse(&written), written, is_stuck: false }
    }

    fn parse(json: &[u8]) -> Vec<Change> {
        let entries = serde_json::from_slice::<Vec<Entry>>(json).or_else(|_| {
            // Earlier versions wrote nothing but the original volume of every program.
            let originals: BTreeMap<String, f32> = serde_json::from_slice(json)?;
            serde_json::Result::Ok(originals.into_iter().map(|(program, o)| (None, program, o, None)).collect())
        });
        let change =
            |(session, program, original, ours)| Change { session, program, original, ours, later: HashSet::new() };
        entries.unwrap_or_default().into_iter().map(change).collect()
    }

    fn json(&self) -> Vec<u8> {
        let entry = |c: &Change| (c.session.clone(), c.program.clone(), c.original, c.ours);
        let entries: Vec<Entry> = self.changes.iter().map(entry).collect();
        if entries.is_empty() { vec![] } else { serde_json::to_vec(&entries).unwrap_or_default() }
    }

    /// Forgets what is restored, and writes the rest if it is not in the file yet.
    fn save(&mut self) {
        self.changes.retain(|c| c.ours != Some(c.original));
        let json = self.json();
        if json == self.written {
            return;
        }
        // Without the file a crash could leave an application quiet, but refusing
        // to duck because of a full disk would help nobody.
        let result = self.write(&json);
        let was_stuck = std::mem::replace(&mut self.is_stuck, result.is_err());
        match result {
            Ok(()) => self.written = json,
            Err(error) if !was_stuck => tracing::warn!(%error, "a crash could leave other programs quiet now"),
            // Every step of a fade tries it again.
            Err(_) => {}
        }
    }

    fn write(&self, json: &[u8]) -> std::io::Result<()> {
        if json.is_empty() {
            return std::fs::remove_file(&self.path);
        }
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // A crash must not leave half a file behind.
        let fresh = self.path.with_extension("new");
        std::fs::write(&fresh, json)?;
        std::fs::rename(fresh, &self.path)
    }

    /// The volume the user chose for a program whose new session has started with a volume LINGUA set.
    fn inherited(&mut self, new: &Slider) -> Option<f32> {
        let program = self.changes.iter_mut().filter(|c| c.program == new.program);
        let ours = program.filter_map(|c| Some((c.distance(new.volume)?, c)));
        let original = ours.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, change)| {
            if change.session.is_none() {
                change.ours.get_or_insert(new.volume);
            }
            change.original
        });
        // The first new session has shown which volume Windows remembered. Nothing is unknown any more.
        self.changes.retain(|c| c.program != new.program || c.session.is_some() || c.ours.is_some());
        original
    }
}

struct Keeper<M> {
    mixer: M,
    ledger: Ledger,
    /// Sessions that were open the last time.
    known: HashSet<String>,
    /// Sessions whose slider the user has moved while the sound was low. They are left alone until it is up again.
    released: HashSet<String>,
}

impl<M: Mixer> Keeper<M> {
    fn new(mixer: M, ledger: Ledger) -> Self {
        Self { mixer, ledger, known: HashSet::new(), released: HashSet::new() }
    }

    /// Finds out which sessions are open, and forgets those that are over and no longer matter.
    ///
    /// Windows remembers the volume of the session of a program that ended last. So the entry of a
    /// session is needed until one that was open later is over too.
    fn look(&mut self, target: Option<&VolumeTarget>) {
        self.mixer.refresh(target);
        let open = self.mixer.sliders();
        let Self { mixer, ledger, .. } = self;
        // As long as its process runs, a session can come back with the volume it had.
        let is_over = |(instance, process_id): &Session| {
            !open.iter().any(|s| s.instance == *instance) && !mixer.is_running(*process_id)
        };
        ledger.changes.retain_mut(|change| {
            if change.session.as_ref().is_some_and(|s| !is_over(s)) {
                return true;
            }
            change.session = None;
            let is_replaced = change.later.iter().any(is_over);
            change.later.extend(open.iter().filter(|s| s.program == change.program).map(Slider::session));
            !is_replaced
        });
    }

    /// Gives every session LINGUA listens to `level` times the volume its user chose, and all others
    /// that volume. While the level is `moving`, the next call follows at once.
    ///
    /// Returns the gain that makes up for it.
    fn apply(&mut self, level: f32, moving: bool) -> f32 {
        if level == 1.0 {
            self.released.clear();
        }
        let mut sliders = self.mixer.sliders();
        // Asked before anything changes: what happens to one window says nothing about the next one.
        let originals: Vec<_> = sliders.iter().map(|s| self.original(s)).collect();
        let mut steps = vec![];
        for (slider, original) in sliders.iter_mut().zip(originals) {
            let level = if slider.is_target { level } else { 1.0 };
            let was_away = !self.known.contains(&slider.instance);
            self.ledger.changes.retain_mut(|change| {
                if !change.is_of(slider) {
                    return true;
                }
                // Windows may have remembered the volume while the session was away.
                change.session = None;
                was_away && change.ours.is_some()
            });
            let Some((original, now)) = original else {
                if level < 1.0 {
                    self.released.insert(slider.instance.clone());
                }
                continue;
            };
            let wanted = original * level;
            self.ledger.changes.push(Change {
                session: Some(slider.session()),
                program: slider.program.clone(),
                original,
                ours: (now == wanted).then_some(wanted),
                later: HashSet::new(),
            });
            if now != wanted {
                steps.push((slider, wanted));
            }
        }
        self.ledger.save();
        for (slider, wanted) in steps {
            if self.mixer.set_volume(&slider.instance, wanted)
                && let Some(change) = self.ledger.changes.iter_mut().find(|c| c.is_of(slider))
            {
                change.ours = Some(wanted);
                slider.volume = wanted;
            }
        }
        if !moving {
            self.ledger.save();
        }
        let gain = makeup_gain(&sliders, level);
        self.known = sliders.into_iter().map(|s| s.instance).collect();
        gain
    }

    /// The volume the user chose for a session, and the volume it has now.
    /// `None` when the user has moved the slider while LINGUA held it down.
    fn original(&mut self, slider: &Slider) -> Option<(f32, f32)> {
        let own = self.ledger.changes.iter().find(|c| c.is_of(slider));
        if let Some(change) = own.filter(|c| c.distance(slider.volume).is_some()) {
            return Some((change.original, change.ours.unwrap_or(slider.volume)));
        }
        let is_known = self.known.contains(&slider.instance);
        let is_moved = self.released.contains(&slider.instance) || (is_known && own.is_some());
        if !is_known && let Some(original) = self.ledger.inherited(slider) {
            return Some((original, slider.volume));
        }
        (!is_moved).then_some((slider.volume, slider.volume))
    }

    /// Puts every session back. Applications that are closed right now stay in the journal.
    fn restore(&mut self) {
        self.look(None);
        self.apply(1.0, false);
        self.mixer.let_go();
    }
}

/// The inverse of `level`, but only if everything that is heard has been turned down that far.
/// A program that the user has turned up again is loud enough without it.
///
/// While nothing is heard, one program that is turned down is enough. Otherwise its first words after
/// a pause would be lost, because they are too quiet.
fn makeup_gain(sliders: &[Slider], level: f32) -> f32 {
    let is_low = |s: &Slider| s.volume <= level + SAME;
    let targets = || sliders.iter().filter(|s| s.is_target);
    let mut heard = targets().filter(|s| s.is_heard).peekable();
    let makes_up = if heard.peek().is_some() { heard.all(is_low) } else { targets().any(is_low) };
    if makes_up { 1.0 / level } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::testing::table;
    use std::ops::Deref;
    use std::path::Path;
    use std::sync::MutexGuard;

    /// The mixer of Windows, and programs that come and go. Every window is a process with one session.
    #[derive(Clone, Default)]
    struct FakeMixer(Arc<Mutex<World>>);

    #[derive(Default)]
    struct World {
        /// The sessions of all windows, and whether they are open.
        windows: BTreeMap<String, (Slider, bool)>,
        /// The volume of the session that ended last, by program. A new session starts with it.
        remembered: BTreeMap<String, f32>,
        /// Whether a session ends when the player stops, or only together with its window.
        ends_with_playing: bool,
        opened: u32,
        /// Processes that ended while others went on with their session.
        ended: HashSet<u32>,
    }

    impl FakeMixer {
        fn world(&self) -> MutexGuard<'_, World> {
            self.0.lock().unwrap()
        }

        /// Opens a window, which plays at once.
        fn open(&self, program: &str) -> String {
            let mut world = self.world();
            world.opened += 1;
            let slider = Slider {
                instance: format!("{program}#{:02}", world.opened),
                process_id: world.opened,
                program: program.into(),
                is_target: program != "game",
                is_heard: true,
                volume: world.remembered.get(program).copied().unwrap_or(1.0),
            };
            world.windows.insert(slider.instance.clone(), (slider.clone(), true));
            slider.instance
        }

        fn open_at(&self, program: &str, volume: f32) -> String {
            let window = self.open(program);
            self.set(&window, volume);
            window
        }

        /// The session stays open without a sound.
        fn pause(&self, window: &str) {
            self.world().windows.get_mut(window).unwrap().0.is_heard = false;
        }

        /// The player lets its session go. The window stays.
        fn stop(&self, window: &str) {
            let world = &mut *self.world();
            let (slider, is_open) = world.windows.get_mut(window).unwrap();
            if std::mem::take(is_open) && world.ends_with_playing {
                world.remembered.insert(slider.program.clone(), slider.volume);
            }
        }

        /// The window plays again after it was paused or stopped.
        fn play(&self, window: &str) {
            let world = &mut *self.world();
            let (slider, is_open) = world.windows.get_mut(window).unwrap();
            slider.is_heard = true;
            if !std::mem::replace(is_open, true) && world.ends_with_playing {
                slider.volume = world.remembered[&slider.program];
            }
        }

        fn close(&self, window: &str) {
            self.stop(window);
            let world = &mut *self.world();
            let (slider, _) = world.windows.remove(window).unwrap();
            if !world.ends_with_playing {
                world.remembered.insert(slider.program, slider.volume);
            }
        }

        fn set(&self, window: &str, volume: f32) {
            self.world().windows.get_mut(window).unwrap().0.volume = volume;
        }

        fn get(&self, window: &str) -> f32 {
            self.world().windows[window].0.volume
        }

        /// All windows, with the volume of those that play.
        fn volumes(&self) -> Vec<(String, Option<f32>)> {
            self.world().windows.iter().map(|(w, (s, is_open))| (w.clone(), is_open.then_some(s.volume))).collect()
        }
    }

    impl Mixer for FakeMixer {
        fn refresh(&mut self, _: Option<&VolumeTarget>) {}
        fn let_go(&mut self) {}

        fn sliders(&self) -> Vec<Slider> {
            self.world().windows.values().filter(|(_, is_open)| *is_open).map(|(s, _)| s.clone()).collect()
        }

        fn set_volume(&self, instance: &str, volume: f32) -> bool {
            self.world().windows.get_mut(instance).map(|(s, _)| s.volume = volume).is_some()
        }

        fn is_running(&self, process_id: u32) -> bool {
            let world = self.world();
            !world.ended.contains(&process_id) && world.windows.values().any(|(s, _)| s.process_id == process_id)
        }
    }

    /// The journal of a test. It is removed with the value.
    struct TestFile(PathBuf);

    impl Deref for TestFile {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn setup(name: &str) -> (FakeMixer, TestFile) {
        let path = std::env::temp_dir().join(format!("lingua-volume-{name}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        (FakeMixer::default(), TestFile(path))
    }

    /// LINGUA after a start.
    fn keeper(mixer: &FakeMixer, path: &Path) -> Keeper<FakeMixer> {
        let mut keeper = Keeper::new(mixer.clone(), Ledger::load(path.into()));
        keeper.restore();
        keeper
    }

    #[test]
    fn ducks_and_restores_the_exact_volume() {
        let (mixer, path) = setup("exact");
        let (chrome, game) = (mixer.open_at("chrome", 0.8), mixer.open_at("game", 0.9));
        let mut k = keeper(&mixer, &path);
        k.apply(0.5, true);
        k.apply(0.2, false);
        assert_eq!(mixer.get(&chrome), 0.8 * 0.2);
        assert_eq!(mixer.get(&game), 0.9, "LINGUA does not listen to it");
        assert!(path.exists(), "the journal must exist while the volume is changed");
        k.restore();
        assert_eq!(mixer.get(&chrome), 0.8);
        assert!(!path.exists());
    }

    #[test]
    fn a_crash_is_repaired_by_the_next_run() {
        let (mixer, path) = setup("crash");
        let chrome = mixer.open_at("chrome", 0.9);
        for (level, moving) in [(0.5, true), (MUTED_LEVEL, false)] {
            keeper(&mixer, &path).apply(level, moving); // dropped without restore
            assert!(mixer.get(&chrome) < 0.5);
            let mut k = keeper(&mixer, &path);
            assert_eq!(mixer.get(&chrome), 0.9);
            let other = mixer.open_at("chrome", 0.3);
            k.restore();
            assert_eq!(mixer.get(&other), 0.3, "the user chose it after the crash");
            mixer.close(&other);
        }
    }

    #[test]
    fn a_volume_that_was_repaired_by_hand_after_a_crash_stays() {
        let (mixer, path) = setup("repaired");
        let (vlc, chrome) = (mixer.open("vlc"), mixer.open("chrome"));
        keeper(&mixer, &path).apply(MUTED_LEVEL, false);
        mixer.set(&vlc, 0.5);
        mixer.close(&chrome);
        let chrome = mixer.open_at("chrome", 0.4);
        keeper(&mixer, &path);
        assert_eq!((mixer.get(&vlc), mixer.get(&chrome)), (0.5, 0.4));
    }

    #[test]
    fn a_closed_application_is_restored_when_it_returns() {
        let (mixer, path) = setup("closed");
        let vlc = mixer.open_at("vlc", 0.7);
        let mut k = keeper(&mixer, &path);
        k.apply(0.2, false);
        let low = mixer.get(&vlc);
        mixer.close(&vlc);
        k.restore();
        assert!(path.exists());

        // Every new window starts with the low volume until one of them is closed.
        let mut k = keeper(&mixer, &path);
        let windows = [mixer.open("vlc"), mixer.open("vlc")];
        assert_eq!(windows.each_ref().map(|w| mixer.get(w)), [low, low]);
        k.restore();
        assert_eq!(windows.each_ref().map(|w| mixer.get(w)), [0.7, 0.7]);
        // From then on the same volume is one that the user chose.
        mixer.set(&windows[0], low);
        mixer.close(&windows[0]);
        let window = mixer.open("vlc");
        k.restore();
        assert_eq!(mixer.get(&window), low);
        assert!(!path.exists());
    }

    #[test]
    fn a_player_that_stopped_while_the_sound_was_low_is_restored_when_it_plays_again() {
        let (mixer, path) = setup("stopped");
        let (film, other) = (mixer.open_at("vlc", 0.7), mixer.open_at("vlc", 0.4));
        let mut k = keeper(&mixer, &path);
        k.apply(0.2, false);
        mixer.stop(&film);
        k.restore();
        mixer.close(&other);
        k.restore();
        mixer.play(&film);
        assert_eq!(mixer.get(&film), 0.7 * 0.2);
        k.restore();
        assert_eq!(mixer.get(&film), 0.7);
    }

    #[test]
    fn a_session_can_outlive_the_process_that_began_it() {
        let (mixer, path) = setup("outlives");
        let chrome = mixer.open_at("chrome", 0.7);
        let mut k = keeper(&mixer, &path);
        k.apply(0.2, false);
        mixer.world().ended.insert(1);
        for _ in 0..2 {
            k.look(None);
            k.apply(0.2, false);
            assert_eq!(mixer.get(&chrome), 0.7 * 0.2);
        }
        k.restore();
        assert_eq!(mixer.get(&chrome), 0.7);
    }

    #[test]
    fn a_low_volume_that_windows_remembered_does_not_stay_with_the_next_window() {
        let (mixer, path) = setup("next-window");
        mixer.world().ends_with_playing = true;
        let film = mixer.open_at("vlc", 0.7);
        let mut k = keeper(&mixer, &path);
        k.apply(0.2, false);
        mixer.stop(&film);
        k.apply(0.2, false);
        mixer.play(&film);
        k.restore();
        let next = mixer.open("vlc");
        assert_eq!((mixer.get(&film), mixer.get(&next)), (0.7, 0.7 * 0.2));
        k.restore();
        assert_eq!(mixer.get(&next), 0.7);
    }

    #[test]
    fn a_new_session_of_a_ducked_application_keeps_the_true_original() {
        let (mixer, path) = setup("second");
        let first = mixer.open_at("chrome", 0.9);
        let mut k = keeper(&mixer, &path);
        k.apply(0.2, false);
        let second = mixer.open_at("chrome", mixer.get(&first));
        k.apply(0.2, false);
        assert_eq!(mixer.get(&second), mixer.get(&first));
        k.restore();
        assert_eq!((mixer.get(&first), mixer.get(&second)), (0.9, 0.9));
    }

    #[test]
    fn every_window_of_a_program_keeps_its_own_volume() {
        let (mixer, path) = setup("windows");
        let (loud, quiet) = (mixer.open_at("vlc", 0.8), mixer.open_at("vlc", 0.3));
        let volumes = || (mixer.get(&loud), mixer.get(&quiet));
        let mut k = keeper(&mixer, &path);
        k.apply(0.2, false);
        assert_eq!(volumes(), (0.8 * 0.2, 0.3 * 0.2));
        k.restore();
        assert_eq!(volumes(), (0.8, 0.3));
        k.apply(MUTED_LEVEL, false);
        let mut k = keeper(&mixer, &path); // after a crash
        assert_eq!(volumes(), (0.8, 0.3));

        k.apply(MUTED_LEVEL, false);
        mixer.close(&loud);
        mixer.close(&quiet);
        let returned = mixer.open("vlc");
        k.restore();
        assert_eq!(mixer.get(&returned), 0.3, "Windows remembers the window that was closed last");
    }

    #[test]
    fn a_slider_that_is_moved_while_the_sound_is_low_belongs_to_the_user() {
        let (mixer, path) = setup("user");
        let (moved, other) = (mixer.open("vlc"), mixer.open("vlc"));
        let mut k = keeper(&mixer, &path);
        k.apply(0.2, false);
        mixer.set(&moved, 0.6);
        for level in [0.2, 0.2, 0.5] {
            k.apply(level, false);
            assert_eq!((mixer.get(&moved), mixer.get(&other)), (0.6, level));
        }
        mixer.stop(&moved);
        k.apply(0.5, false);
        mixer.play(&moved);
        k.apply(0.5, false);
        assert_eq!(mixer.get(&moved), 0.6);
        k.restore();
        assert_eq!((mixer.get(&moved), mixer.get(&other)), (0.6, 1.0));
    }

    #[test]
    fn a_player_that_the_user_turned_up_can_come_back_with_a_low_volume() {
        let (mixer, path) = setup("came-back");
        mixer.world().ends_with_playing = true;
        let (film, other) = (mixer.open_at("vlc", 0.9), mixer.open_at("vlc", 0.6));
        let mut k = keeper(&mixer, &path);
        k.apply(0.2, false);
        mixer.set(&film, 0.8);
        k.apply(0.2, false);
        mixer.stop(&film);
        mixer.stop(&other);
        k.apply(0.2, false);
        mixer.play(&film);
        assert_eq!(mixer.get(&film), 0.6 * 0.2);
        k.apply(0.2, false);
        k.restore();
        assert_eq!(mixer.get(&film), 0.6);
    }

    #[test]
    fn a_target_includes_only_what_lingua_listens_to() {
        let processes = table(&[(10, 1, "chrome.exe"), (11, 10, "chrome.exe"), (20, 1, "vlc.exe")]);
        let included = |target: VolumeTarget| {
            [(11, "television"), (20, "headset")].map(|(id, device)| target.includes(id, Some(device), &processes))
        };
        assert_eq!(included(VolumeTarget::AllApplications), [true, true]);
        assert_eq!(included(VolumeTarget::Application(10)), [true, false]);
        assert_eq!(included(VolumeTarget::Device("headset".into())), [false, true]);
    }

    #[test]
    fn the_gain_makes_up_only_for_sound_that_is_turned_down() {
        let (mixer, path) = setup("gain");
        let mut k = keeper(&mixer, &path);
        mixer.open("game");
        assert_eq!(k.apply(0.2, false), 1.0, "LINGUA does not listen to what plays");
        let (film, call) = (mixer.open_at("vlc", 0.6), mixer.open("teams"));
        assert_eq!(k.apply(0.25, true), 4.0);
        assert_eq!(k.apply(0.2, false), 5.0);
        mixer.pause(&film);
        mixer.pause(&call);
        assert_eq!(k.apply(0.2, false), 5.0, "the first words after a pause must be heard");

        mixer.play(&film);
        mixer.play(&call);
        mixer.set(&call, 0.8);
        assert_eq!(k.apply(0.2, false), 1.0, "the user has turned the call up");
        mixer.pause(&call);
        assert_eq!(k.apply(0.2, false), 5.0, "now only the film is heard");
        mixer.pause(&film);
        assert_eq!(k.apply(0.2, false), 5.0, "the film is more likely to go on than the call");
        mixer.play(&film);
        mixer.set(&film, 0.7);
        assert_eq!(k.apply(0.2, false), 1.0);
        assert_eq!(k.apply(1.0, false), 1.0);
    }

    #[test]
    fn a_moved_slider_does_not_keep_the_next_line_from_turning_the_sound_down() {
        let (mixer, path) = setup("next-line");
        let vlc = mixer.open("vlc");
        let mut k = keeper(&mixer, &path);
        for (moved_while_low, volume) in [(false, 0.6), (true, 0.5)] {
            k.apply(0.2, false);
            if moved_while_low {
                mixer.set(&vlc, volume);
                k.apply(0.2, false);
            }
            k.apply(1.0, false);
            mixer.set(&vlc, volume);
            k.apply(0.2, false);
            assert_eq!(mixer.get(&vlc), volume * 0.2);
            k.apply(1.0, false);
            assert_eq!(mixer.get(&vlc), volume);
        }
        assert!(!path.exists());
    }

    #[test]
    fn a_journal_of_an_earlier_version_is_read() {
        let (mixer, path) = setup("old");
        std::fs::write(&*path, r#"{"vlc":0.7,"chrome":1.0,"firefox":0.6}"#).unwrap();
        let (vlc, firefox) = (mixer.open_at("vlc", 0.14), mixer.open_at("firefox", 0.8));
        let mut k = keeper(&mixer, &path);
        assert_eq!((mixer.get(&vlc), mixer.get(&firefox)), (0.7, 0.8));
        let windows = [mixer.open_at("vlc", 0.14), mixer.open_at("firefox", 0.5)];
        k.restore();
        assert_eq!(windows.map(|w| mixer.get(&w)), [0.7, 0.5]);
        mixer.set(&vlc, 0.5);
        let chrome = mixer.open_at("chrome", MUTED_LEVEL);
        keeper(&mixer, &path);
        assert_eq!((mixer.get(&vlc), mixer.get(&chrome)), (0.5, 1.0));
    }

    /// The same numbers with every run.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as usize % sides
        }

        fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
            if from.is_empty() { None } else { Some(from[self.roll(from.len())].clone()) }
        }
    }

    /// The same things happen in two worlds, but LINGUA runs only in the first one. Windows come and go, the
    /// user moves sliders, LINGUA speaks, crashes and starts again. Whenever it is silent, both worlds are equal.
    /// Only a window that opened and stopped while LINGUA did not run is left out: nobody could know about it.
    #[test]
    fn whatever_happens_every_window_has_the_volume_its_user_chose() {
        for life in 0..100 {
            let worlds = [FakeMixer::default(), FakeMixer::default()];
            worlds.iter().for_each(|w| w.world().ends_with_playing = life % 2 == 0);
            let start = |journal: Vec<u8>| {
                let ledger = Ledger {
                    path: PathBuf::new(),
                    changes: Ledger::parse(&journal),
                    written: journal,
                    is_stuck: false,
                };
                Keeper::new(worlds[0].clone(), ledger)
            };
            let mut dice = Dice(life);
            // Without LINGUA there is only its journal.
            let mut lingua = Ok(start(vec![]));
            let (mut level, mut seen, mut story) = (1.0, HashSet::new(), String::new());
            for step in 0..60 {
                let windows = worlds[0].volumes();
                let playing: Vec<_> = windows.iter().filter(|w| w.1.is_some()).cloned().collect();
                let event = if step == 59 { 8 } else { dice.roll(9) };
                let window = dice.pick(if event == 2 || event == 3 { &playing } else { &windows }).map(|w| w.0);
                let volume = dice.pick(&[0.31, 0.47, 0.59, 0.73, 0.89, 1.0]).unwrap();
                for world in &worlds {
                    match (event, &window) {
                        (0 | 1, _) => drop(world.open("vlc")),
                        (2, Some(window)) if seen.contains(window) => world.stop(window),
                        (3, Some(window)) => world.set(window, volume),
                        (4, Some(window)) => world.play(window),
                        (5, Some(window)) => world.close(window),
                        _ => {}
                    }
                }
                match event {
                    6 => lingua = Err(lingua.map_or_else(|journal| journal, |k| k.ledger.json())),
                    7 | 8 => {
                        level = if event == 8 { 1.0 } else { dice.pick(&[0.2, 0.23]).unwrap() };
                        lingua = Ok(lingua.unwrap_or_else(&start));
                    }
                    _ => {}
                }
                story += &format!("{event} {window:?} {level} {:?}\n", worlds[0].volumes());
                if let Ok(k) = &mut lingua {
                    k.look(None);
                    k.apply(level, false);
                    seen.extend(worlds[0].volumes().into_iter().map(|w| w.0));
                    if level == 1.0 {
                        assert_eq!(worlds[0].volumes(), worlds[1].volumes(), "life {life}\n{story}");
                    }
                }
            }
        }
    }

    fn wait_until(done: impl Fn() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(5), "it never happened");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn volumes_are_looked_after_from_the_start_to_the_end_of_lingua() {
        let (mixer, path) = setup("life");
        // An earlier run has left two programs silent. One of them is closed.
        let (film, closed) = (mixer.open_at("vlc", 0.7), mixer.open_at("chrome", 0.8));
        keeper(&mixer, &path).apply(MUTED_LEVEL, false);
        mixer.close(&closed);

        let (controls, wanted) = channel();
        let keeper = Keeper::new(mixer.clone(), Ledger::load(path.to_path_buf()));
        let thread = std::thread::spawn(move || look_after(keeper, &wanted, Duration::from_millis(5)));
        let volumes = Volumes { controls };
        wait_until(|| mixer.get(&film) == 0.7);
        let returned = mixer.open("chrome");
        wait_until(|| mixer.get(&returned) == 0.8);

        let capture = Arc::new(CaptureControl::default());
        let original = volumes.control(VolumeTarget::AllApplications, capture.clone());
        original.set_level(MUTED_LEVEL);
        wait_until(|| capture.makeup_gain() == 1.0 / MUTED_LEVEL);
        assert!(mixer.get(&film) < 0.01 && mixer.get(&returned) < 0.01);
        mixer.close(&film);
        drop(original);
        assert_eq!((mixer.get(&returned), capture.makeup_gain()), (0.8, 1.0), "at once");
        let film = mixer.open("vlc");
        wait_until(|| mixer.get(&film) == 0.7);

        drop(volumes);
        thread.join().unwrap();
    }

    #[test]
    fn fades_are_smooth_and_end_exactly() {
        let mut f = Fade::new();
        let t = f.started;
        f.start(0.2, t);
        let mut last = 1.0;
        for ms in (0..120).step_by(15) {
            let level = f.level(t + Duration::from_millis(ms));
            assert!(level <= last && level > last * 0.75, "jump from {last} to {level}");
            last = level;
        }
        assert_eq!(f.level(t + FADE_DOWN), 0.2);
        assert!(f.done());
    }
}
