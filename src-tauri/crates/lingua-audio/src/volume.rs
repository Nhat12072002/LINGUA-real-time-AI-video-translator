//! Turns the original sound down while LINGUA speaks, and always back up again.
//!
//! Windows remembers the volume of an application across restarts, so leaving it
//! low would make a browser quiet for good. Three rules prevent that:
//! 1. The original volume is written to a journal file before the first change.
//! 2. What could not be restored, for example because the application was closed
//!    or LINGUA crashed, is restored as soon as the application plays again.
//! 3. When the user moves a volume slider meanwhile, the user wins.

use crate::capture::CaptureControl;
use crate::com::ComGuard;
use crate::process::ProcessTable;
use crate::sessions::{self, SessionHandle};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Volume factor that is inaudible next to a voice, yet keeps the signal intact
/// for the recogniser. A real mute would silence the capture as well.
pub const MUTED_LEVEL: f32 = 0.002;

const TICK: Duration = Duration::from_millis(15);
const RESCAN: Duration = Duration::from_millis(600);
const FADE_DOWN: Duration = Duration::from_millis(120);
const FADE_UP: Duration = Duration::from_millis(350);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeTarget {
    AllApplications,
    /// Main process of one application.
    Application(u32),
}

/// Controls the volume of the original sound. Dropping it restores everything.
pub struct OriginalVolume {
    level: Option<Sender<f32>>,
    thread: Option<JoinHandle<()>>,
}

impl OriginalVolume {
    /// `capture` receives the inverse gain, so recognition does not notice the change.
    pub fn new(target: VolumeTarget, journal: PathBuf, capture: Option<Arc<CaptureControl>>) -> Self {
        let (level, wanted) = channel();
        let thread = std::thread::Builder::new()
            .name("lingua-volume".into())
            .spawn(move || {
                let _com = ComGuard::new();
                let mixer = WindowsMixer { target, sessions: HashMap::new() };
                control_loop(Keeper::new(mixer, Ledger::load(journal)), wanted, capture);
            })
            .ok();
        Self { level: Some(level), thread }
    }

    /// 1.0 is the original volume.
    pub fn set_level(&self, level: f32) {
        if let Some(tx) = &self.level {
            let _ = tx.send(level.clamp(MUTED_LEVEL, 1.0));
        }
    }
}

impl Drop for OriginalVolume {
    fn drop(&mut self) {
        self.level = None; // ends the loop, which restores the volumes
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Restores volumes that an earlier run could not restore. Cheap when there is nothing to do.
pub fn restore_leftovers(journal: &Path) {
    if !journal.exists() {
        return;
    }
    let _com = ComGuard::new();
    let mixer = WindowsMixer { target: VolumeTarget::AllApplications, sessions: HashMap::new() };
    Keeper::new(mixer, Ledger::load(journal.into())).restore();
}

fn control_loop<M: Mixer>(mut keeper: Keeper<M>, wanted: Receiver<f32>, capture: Option<Arc<CaptureControl>>) {
    let mut fade = Fade::new();
    let mut scanned = Instant::now();
    keeper.restore(); // leftovers of an earlier run must not be mistaken for originals
    loop {
        let idle = if fade.done() { RESCAN } else { TICK };
        match wanted.recv_timeout(idle) {
            Ok(level) => fade.start(level, Instant::now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if scanned.elapsed() >= RESCAN {
            scanned = Instant::now();
            keeper.mixer.refresh();
        }
        let moving = !fade.done();
        let level = fade.level(Instant::now());
        if moving || level < 1.0 {
            keeper.apply(level);
            if let Some(c) = &capture {
                c.set_makeup_gain(1.0 / level);
            }
        }
    }
    keeper.restore();
    if let Some(c) = &capture {
        c.set_makeup_gain(1.0);
    }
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

/// The part of the Windows mixer that is needed here. Replaced by a fake in tests.
trait Mixer {
    fn refresh(&mut self);
    /// `(instance, identifier)` of every session to control.
    fn sessions(&self) -> Vec<(String, String)>;
    fn volume(&self, instance: &str) -> Option<f32>;
    fn set_volume(&self, instance: &str, volume: f32) -> bool;
}

struct WindowsMixer {
    target: VolumeTarget,
    sessions: HashMap<String, (String, SessionHandle)>,
}

impl Mixer for WindowsMixer {
    fn refresh(&mut self) {
        let Ok((sessions, _)) = sessions::all() else { return };
        let table = ProcessTable::snapshot();
        let own = std::process::id();
        self.sessions = sessions
            .into_iter()
            .filter(|s| !table.is_within(s.process_id, own))
            .filter(|s| match self.target {
                VolumeTarget::AllApplications => true,
                VolumeTarget::Application(root) => table.is_within(s.process_id, root),
            })
            .filter_map(|s| Some((s.instance()?, (s.identifier()?, s))))
            .collect();
    }

    fn sessions(&self) -> Vec<(String, String)> {
        self.sessions.iter().map(|(instance, (id, _))| (instance.clone(), id.clone())).collect()
    }

    fn volume(&self, instance: &str) -> Option<f32> {
        unsafe { self.sessions.get(instance)?.1.volume.GetMasterVolume().ok() }
    }

    fn set_volume(&self, instance: &str, volume: f32) -> bool {
        self.sessions
            .get(instance)
            .is_some_and(|(_, s)| unsafe { s.volume.SetMasterVolume(volume, std::ptr::null()).is_ok() })
    }
}

/// Original volumes by session identifier, mirrored to a file.
struct Ledger {
    path: PathBuf,
    originals: BTreeMap<String, f32>,
}

impl Ledger {
    fn load(path: PathBuf) -> Self {
        let originals = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, originals }
    }

    fn save(&self) {
        // Without the file a crash could leave an application quiet, but refusing
        // to duck because of a full disk would help nobody.
        if self.originals.is_empty() {
            let _ = std::fs::remove_file(&self.path);
        } else if let Ok(json) = serde_json::to_vec(&self.originals) {
            if let Some(folder) = self.path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(&self.path, json);
        }
    }
}

struct Keeper<M> {
    mixer: M,
    ledger: Ledger,
    /// Last volume LINGUA set, by session instance.
    ours: HashMap<String, f32>,
    /// Sessions whose slider was moved by somebody else.
    released: HashSet<String>,
}

/// Difference that is rounding and not a moved slider.
const SAME: f32 = 0.004;

impl<M: Mixer> Keeper<M> {
    fn new(mut mixer: M, ledger: Ledger) -> Self {
        mixer.refresh();
        Self { mixer, ledger, ours: HashMap::new(), released: HashSet::new() }
    }

    fn apply(&mut self, level: f32) {
        let mut changes = vec![];
        let mut ledger_changed = false;
        for (instance, identifier) in self.mixer.sessions() {
            if self.released.contains(&instance) {
                continue;
            }
            let Some(now) = self.mixer.volume(&instance) else { continue };
            if self.ours.get(&instance).is_some_and(|ours| (now - ours).abs() > SAME) {
                self.released.insert(instance);
                ledger_changed |= self.ledger.originals.remove(&identifier).is_some();
                continue;
            }
            // A new session of a known application inherits the lowered volume,
            // so the ledger is asked before the mixer.
            let original = *self.ledger.originals.entry(identifier).or_insert_with(|| {
                ledger_changed = true;
                now
            });
            changes.push((instance, original * level));
        }
        if ledger_changed {
            self.ledger.save();
        }
        for (instance, volume) in changes {
            if self.mixer.set_volume(&instance, volume) {
                self.ours.insert(instance, volume);
            }
        }
    }

    /// Puts every session back. Applications that are closed right now stay in the journal.
    fn restore(&mut self) {
        if self.ledger.originals.is_empty() {
            return;
        }
        self.mixer.refresh();
        let mut restored = HashSet::new();
        for (instance, identifier) in self.mixer.sessions() {
            let Some(original) = self.ledger.originals.get(&identifier) else { continue };
            let moved = self
                .ours
                .get(&instance)
                .is_some_and(|ours| self.mixer.volume(&instance).is_some_and(|now| (now - ours).abs() > SAME));
            if moved || self.released.contains(&instance) || self.mixer.set_volume(&instance, *original) {
                restored.insert(identifier);
            }
        }
        self.ledger.originals.retain(|id, _| !restored.contains(id));
        self.ledger.save();
        self.ours.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Default)]
    struct FakeMixer(Rc<RefCell<BTreeMap<String, (String, f32)>>>);

    impl FakeMixer {
        fn put(&self, instance: &str, id: &str, volume: f32) {
            self.0.borrow_mut().insert(instance.into(), (id.into(), volume));
        }
        fn get(&self, instance: &str) -> f32 {
            self.0.borrow()[instance].1
        }
    }

    impl Mixer for FakeMixer {
        fn refresh(&mut self) {}
        fn sessions(&self) -> Vec<(String, String)> {
            self.0.borrow().iter().map(|(i, (id, _))| (i.clone(), id.clone())).collect()
        }
        fn volume(&self, instance: &str) -> Option<f32> {
            self.0.borrow().get(instance).map(|s| s.1)
        }
        fn set_volume(&self, instance: &str, volume: f32) -> bool {
            self.0.borrow_mut().get_mut(instance).map(|s| s.1 = volume).is_some()
        }
    }

    fn setup(name: &str) -> (FakeMixer, PathBuf) {
        let path = std::env::temp_dir().join(format!("lingua-volume-{name}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        (FakeMixer::default(), path)
    }

    fn keeper(mixer: &FakeMixer, path: &Path) -> Keeper<FakeMixer> {
        Keeper::new(mixer.clone(), Ledger::load(path.into()))
    }

    #[test]
    fn ducks_and_restores_the_exact_volume() {
        let (mixer, path) = setup("exact");
        mixer.put("chrome#1", "chrome", 0.8);
        let mut k = keeper(&mixer, &path);
        k.apply(0.5);
        k.apply(0.2);
        assert!((mixer.get("chrome#1") - 0.16).abs() < 1e-6);
        assert!(path.exists(), "the journal must exist while the volume is changed");
        k.restore();
        assert_eq!(mixer.get("chrome#1"), 0.8);
        assert!(!path.exists());
    }

    #[test]
    fn a_crash_is_repaired_by_the_next_run() {
        let (mixer, path) = setup("crash");
        mixer.put("chrome#1", "chrome", 0.9);
        keeper(&mixer, &path).apply(MUTED_LEVEL); // dropped without restore
        assert!(mixer.get("chrome#1") < 0.01);
        keeper(&mixer, &path).restore();
        assert_eq!(mixer.get("chrome#1"), 0.9);
    }

    #[test]
    fn a_closed_application_is_restored_when_it_returns() {
        let (mixer, path) = setup("closed");
        mixer.put("vlc#1", "vlc", 0.7);
        let mut k = keeper(&mixer, &path);
        k.apply(0.2);
        mixer.0.borrow_mut().clear();
        k.restore();
        assert!(path.exists());
        mixer.put("vlc#2", "vlc", 0.14); // Windows remembered the lowered volume
        keeper(&mixer, &path).restore();
        assert_eq!(mixer.get("vlc#2"), 0.7);
        assert!(!path.exists());
    }

    #[test]
    fn a_new_session_of_a_ducked_application_keeps_the_true_original() {
        let (mixer, path) = setup("second");
        mixer.put("chrome#1", "chrome", 1.0);
        let mut k = keeper(&mixer, &path);
        k.apply(0.2);
        mixer.put("chrome#2", "chrome", 0.2);
        k.apply(0.2);
        assert!((mixer.get("chrome#2") - 0.2).abs() < 1e-6);
        k.restore();
        assert_eq!((mixer.get("chrome#1"), mixer.get("chrome#2")), (1.0, 1.0));
    }

    #[test]
    fn the_user_wins() {
        let (mixer, path) = setup("user");
        mixer.put("chrome#1", "chrome", 1.0);
        let mut k = keeper(&mixer, &path);
        k.apply(0.2);
        mixer.put("chrome#1", "chrome", 0.6);
        k.apply(0.2);
        assert_eq!(mixer.get("chrome#1"), 0.6);
        k.restore();
        assert_eq!(mixer.get("chrome#1"), 0.6);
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
