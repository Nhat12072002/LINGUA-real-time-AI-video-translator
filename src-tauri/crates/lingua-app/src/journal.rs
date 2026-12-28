//! Writes sessions into the database while they run, if the user wants a history.

use crate::outbox::Outbox;
use lingua_engine::ports;
use lingua_store::Store;
use lingua_types::{
    AppError, AppResult, ErrorCode, PrivacySettings, Session, SessionDetail, SpeakerProfile, TranscriptSegment,
};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;

const DAY_MS: i64 = 86_400_000;
const LONGEST_TITLE: usize = 60;
/// Time until the next try, when the disk is full or another program blocks the database.
const PAUSE: Duration = Duration::from_secs(5);

/// The database works in a thread of its own, because the engine must never wait for the disk.
pub(crate) struct Journal {
    entries: Sender<Entry>,
    latest: Latest,
}

/// The running session, or the last one since LINGUA started. Known also when no history is kept.
type Latest = Arc<Mutex<Option<Session>>>;

enum Entry {
    Started(Session),
    Changed(Change),
    Finished(Session),
    Privacy(PrivacySettings),
    /// All lines of the latest session have been sent again.
    Repeated,
    Forget(Option<String>),
    /// Answered when everything before it is stored.
    Flush(oneshot::Sender<()>),
}

/// What the database has to learn.
enum Change {
    /// The session has to be there before its lines.
    Session(Session),
    Line(TranscriptSegment),
    Speaker(SpeakerProfile),
    SpeakerRemoved(String),
    /// Nothing follows any more but corrections.
    End(Session),
    /// The user has switched the history off while this session runs.
    Unwanted(String),
}

impl Journal {
    pub fn new(store: Arc<Store>, outbox: Arc<Outbox>, privacy: PrivacySettings) -> AppResult<Self> {
        let (entries, inbox) = channel();
        let latest = Latest::default();
        let writer = Writer {
            store,
            outbox,
            privacy,
            latest: latest.clone(),
            running: false,
            backlog: Backlog::default(),
            told: false,
        };
        std::thread::Builder::new()
            .name("lingua-journal".into())
            .spawn(move || writer.run(&inbox))
            .map_err(|e| AppError::internal(format!("The thread for the history could not start: {e}")))?;
        Ok(Self { entries, latest })
    }

    fn send(&self, entry: Entry) {
        let _ = self.entries.send(entry);
    }

    /// Takes effect at once: switching the history off also deletes what was stored of the running
    /// session. After switching it on, the caller sends what there is already, see [`Self::repeat`].
    pub fn set_privacy(&self, privacy: PrivacySettings) {
        self.send(Entry::Privacy(privacy));
    }

    /// Adds the latest session to a history that was switched on after its start.
    pub fn repeat(&self, speakers: Vec<SpeakerProfile>, lines: Vec<TranscriptSegment>) {
        let (speakers, lines) = (speakers.into_iter().map(Change::Speaker), lines.into_iter().map(Change::Line));
        speakers.chain(lines).for_each(|change| self.send(Entry::Changed(change)));
        self.send(Entry::Repeated);
    }

    /// Waits until the database knows everything that has happened so far.
    pub async fn flush(&self) {
        let (done, finished) = oneshot::channel();
        self.send(Entry::Flush(done));
        let _ = finished.await;
    }

    /// The running session, or the last one since LINGUA started.
    pub fn latest(&self) -> Option<Session> {
        lock(&self.latest).clone()
    }

    /// The user deletes a session, or all of them. Nothing of it reaches the database any more.
    pub async fn forget(&self, session_id: Option<&str>) {
        lock(&self.latest).take_if(|s| session_id.is_none_or(|id| s.id == id));
        self.send(Entry::Forget(session_id.map(Into::into)));
        self.flush().await;
    }
}

impl ports::Journal for Journal {
    fn started(&self, session: &Session) {
        *lock(&self.latest) = Some(session.clone());
        self.send(Entry::Started(session.clone()));
    }
    fn segment(&self, segment: &TranscriptSegment) {
        self.send(Entry::Changed(Change::Line(segment.clone())));
    }
    fn speaker(&self, speaker: &SpeakerProfile) {
        self.send(Entry::Changed(Change::Speaker(speaker.clone())));
    }
    fn speaker_removed(&self, id: &str) {
        self.send(Entry::Changed(Change::SpeakerRemoved(id.into())));
    }
    fn finished(&self, session: &Session) {
        self.send(Entry::Finished(session.clone()));
    }
}

fn lock(latest: &Mutex<Option<Session>>) -> MutexGuard<'_, Option<Session>> {
    latest.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

struct Writer {
    store: Arc<Store>,
    outbox: Arc<Outbox>,
    privacy: PrivacySettings,
    latest: Latest,
    running: bool,
    backlog: Backlog,
    /// The user knows that the history has a problem.
    told: bool,
}

impl Writer {
    fn run(mut self, inbox: &Receiver<Entry>) {
        self.forget_old_sessions();
        loop {
            let entry = match self.backlog.retry_at {
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match entry {
                Ok(entry) => self.write(entry),
                Err(RecvTimeoutError::Timeout) => self.work_off(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn write(&mut self, entry: Entry) {
        match entry {
            Entry::Started(session) => {
                (self.running, self.told) = (true, false);
                self.forget_old_sessions();
                if self.privacy.save_history {
                    self.add(Change::Session(session));
                }
            }
            // After the end only the user changes something. When the session is in the history, his
            // corrections belong there too, and otherwise the database refuses them.
            Entry::Changed(change) => {
                if self.privacy.save_history || !self.running {
                    self.add(change);
                }
            }
            Entry::Finished(session) => {
                self.running = false;
                if let Some(latest) = lock(&self.latest).as_mut().filter(|s| s.id == session.id) {
                    latest.clone_from(&session);
                }
                if self.privacy.save_history {
                    self.add(Change::End(session));
                }
            }
            Entry::Privacy(privacy) => self.adopt(privacy),
            Entry::Repeated => {
                let latest = lock(&self.latest).clone();
                if let Some(session) = latest.filter(|_| !self.running) {
                    self.add(Change::End(session));
                }
            }
            Entry::Forget(session_id) => self.backlog.forget(session_id.as_deref()),
            Entry::Flush(done) => {
                self.work_off();
                let _ = done.send(());
            }
        }
    }

    fn adopt(&mut self, privacy: PrivacySettings) {
        let before = std::mem::replace(&mut self.privacy, privacy);
        self.forget_old_sessions();
        let latest = lock(&self.latest).clone();
        let Some(session) = latest.filter(|_| before.save_history != self.privacy.save_history) else { return };
        if self.privacy.save_history {
            self.add(Change::Session(session));
        } else if self.running {
            self.backlog.forget(Some(&session.id));
            self.add(Change::Unwanted(session.id));
        }
    }

    fn add(&mut self, change: Change) {
        self.backlog.add(change);
        if self.backlog.retry_at.is_none() {
            self.work_off();
        }
    }

    fn work_off(&mut self) {
        match self.backlog.work_off(|change| apply(&self.store, change)) {
            Ok(()) => self.told = false,
            // One message is enough. A full disk would otherwise report every line.
            Err(error) if !std::mem::replace(&mut self.told, true) => {
                let title = if error.retryable {
                    "The transcript is not saved yet"
                } else {
                    "The transcript could not be saved"
                };
                self.outbox.problem(title, &error);
            }
            Err(_) => {}
        }
    }

    /// The user can limit how long sessions are kept.
    fn forget_old_sessions(&self) {
        let Some(days) = self.privacy.history_days else { return };
        if let Err(error) = self.store.delete_sessions_before(unix_ms() - i64::from(days) * DAY_MS) {
            tracing::warn!(code = ?error.code, "old sessions could not be deleted, the next session tries it again");
        }
    }
}

fn apply(store: &Store, change: &Change) -> AppResult<()> {
    match change {
        Change::Session(session) => match store.session(&session.id) {
            // A session that is there already may have a title from the user.
            Err(error) if error.code == ErrorCode::NotFound => store.save_session(session),
            known => known.map(drop),
        },
        Change::Line(line) => store.save_segment(line),
        Change::Speaker(speaker) => store.save_speaker(speaker),
        Change::SpeakerRemoved(id) => store.delete_speaker(id),
        Change::End(session) => complete(store, session),
        Change::Unwanted(session_id) => store.delete_session(session_id),
    }
}

/// Changes that the database does not have yet, in their order.
#[derive(Default)]
struct Backlog {
    changes: VecDeque<Change>,
    /// Set while the database cannot take the first of them.
    retry_at: Option<Instant>,
}

impl Backlog {
    fn add(&mut self, change: Change) {
        for earlier in &mut self.changes {
            // Of a line or a speaker, only the newest state counts.
            let is_newer = match (&change, &*earlier) {
                (Change::Line(new), Change::Line(old)) if new.id == old.id => new.revision >= old.revision,
                (Change::Speaker(new), Change::Speaker(old)) if new.id == old.id => true,
                _ => continue,
            };
            if is_newer {
                *earlier = change;
            }
            return;
        }
        self.changes.push_back(change);
    }

    /// What the database cannot take right now waits for the next call, together with everything behind it.
    fn work_off(&mut self, apply: impl Fn(&Change) -> AppResult<()>) -> AppResult<()> {
        self.retry_at = None;
        let mut outcome = Ok(());
        while let Some(change) = self.changes.front() {
            match apply(change) {
                Err(error) if error.retryable => {
                    self.retry_at = Some(Instant::now() + PAUSE);
                    return Err(error);
                }
                // The session was deleted, or it is from a time without history.
                Err(error) if error.code == ErrorCode::NotFound => {}
                // Another try would end like this one. The changes behind it may go well.
                Err(error) => outcome = Err(error),
                Ok(()) => {}
            }
            self.changes.pop_front();
        }
        outcome
    }

    /// `None` means all sessions.
    fn forget(&mut self, session_id: Option<&str>) {
        self.changes.retain(|change| {
            let id = match change {
                Change::Session(session) | Change::End(session) => &session.id,
                Change::Line(line) => &line.session_id,
                Change::Speaker(speaker) => &speaker.session_id,
                // Deleting what is not there does no harm.
                Change::SpeakerRemoved(_) | Change::Unwanted(_) => return true,
            };
            session_id.is_some_and(|gone| gone != id)
        });
    }
}

/// Stores the end of a session. It gets a title from its first words, if the user has not given it
/// one. A session in which nobody spoke goes, because there is nothing to look up later.
pub(crate) fn complete(store: &Store, session: &Session) -> AppResult<()> {
    let stored = store.session(&session.id)?;
    if stored.segments.is_empty() {
        return store.delete_session(&session.id);
    }
    let title = match stored.session.title {
        title if title != session.capture_label => title,
        title => title_from(&stored.segments).unwrap_or(title),
    };
    store.save_session(&Session { title, ..session.clone() })
}

/// The first line that says something, in the language of the user.
fn title_from(lines: &[TranscriptSegment]) -> Option<String> {
    let text = |line: &TranscriptSegment| {
        let text = line.translated_text.as_ref().unwrap_or(&line.original_text);
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let says_something = |text: &String| text.chars().filter(|c| c.is_alphanumeric()).count() >= 8;
    let title = lines.iter().take(20).map(text).find(says_something).or_else(|| lines.first().map(text))?;
    Some(shorten(&title)).filter(|t| !t.is_empty())
}

/// Cuts at the end of a word where there is one.
fn shorten(text: &str) -> String {
    let Some((end, _)) = text.char_indices().nth(LONGEST_TITLE) else { return text.to_owned() };
    let cut = &text[..end];
    let cut = cut.rfind(' ').filter(|at| *at > end / 2).map_or(cut, |at| &cut[..at]);
    format!("{}…", cut.trim_end_matches([' ', ',', '.', ';', ':', '-', '，', '、', '。']))
}

/// The last session from memory, for a user who keeps no history.
pub(crate) fn from_memory(
    mut session: Session,
    segments: Vec<TranscriptSegment>,
    speakers: Vec<SpeakerProfile>,
) -> SessionDetail {
    session.segment_count = segments.len() as u32;
    session.word_count = segments.iter().map(|l| l.original_text.split_whitespace().count() as u32).sum();
    session.duration_ms = segments.iter().map(|l| l.end_ms).max().unwrap_or(0);
    SessionDetail { session, segments, speakers }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::NoWindows;
    use lingua_engine::ports::Journal as _;
    use lingua_types::{Gender, OutputFeatures, TranscriptionStatus, TranslationStatus, VoiceStatus};
    use std::cell::RefCell;

    fn session(id: &str) -> Session {
        Session {
            id: id.into(),
            title: "All applications".into(),
            source_language: None,
            target_language: "vi".into(),
            capture_label: "All applications".into(),
            features: OutputFeatures::default(),
            recognition_name: None,
            translation_name: None,
            speech_name: None,
            started_at: unix_ms(),
            ended_at: None,
            duration_ms: 0,
            segment_count: 0,
            word_count: 0,
        }
    }

    fn line(session_id: &str, revision: u32, text: &str) -> TranscriptSegment {
        TranscriptSegment {
            id: format!("{session_id}/line"),
            session_id: session_id.into(),
            sequence: 1,
            revision,
            start_ms: 0,
            end_ms: 1_000,
            original_text: text.into(),
            translated_text: None,
            source_language: None,
            target_language: "vi".into(),
            speaker_id: None,
            transcription_status: TranscriptionStatus::Final,
            translation_status: TranslationStatus::Skipped,
            voice_status: VoiceStatus::Off,
            words: vec![],
            error: None,
            latency: Default::default(),
            created_at: 1,
            updated_at: 1,
        }
    }

    fn speaker(session_id: &str, name: &str) -> SpeakerProfile {
        SpeakerProfile {
            id: format!("{session_id}/speaker"),
            session_id: session_id.into(),
            number: 1,
            name: Some(name.into()),
            voice_type: Gender::Unknown,
            voice: None,
            voice_locked: false,
            speech_ms: 1_000,
        }
    }

    fn privacy(save_history: bool) -> PrivacySettings {
        PrivacySettings { save_history, ..Default::default() }
    }

    fn journal(save_history: bool) -> (Journal, Arc<Store>) {
        let store = Arc::new(Store::in_memory().unwrap());
        let outbox = Arc::new(Outbox::new(Arc::new(NoWindows)).unwrap());
        (Journal::new(store.clone(), outbox, privacy(save_history)).unwrap(), store)
    }

    /// A session with one speaker who says one line.
    fn record(journal: &Journal, id: &str) {
        journal.started(&session(id));
        journal.speaker(&speaker(id, "Lan"));
        journal.segment(&line(id, 1, "The ship is late."));
        journal.finished(&Session { ended_at: Some(unix_ms()), ..session(id) });
    }

    #[tokio::test]
    async fn a_session_is_stored_with_a_title_from_its_first_words() {
        let (journal, store) = journal(true);
        record(&journal, "a");
        journal.started(&session("nobody spoke"));
        journal.finished(&session("nobody spoke"));
        journal.flush().await;
        let stored = store.session("a").unwrap();
        assert_eq!((stored.session.title.as_str(), stored.session.ended_at.is_some()), ("The ship is late.", true));
        assert_eq!((stored.segments.len(), stored.speakers.len()), (1, 1));
        assert!(store.session("nobody spoke").is_err());
    }

    #[tokio::test]
    async fn corrections_of_a_stored_session_count_after_the_history_was_switched_off() {
        let (journal, store) = journal(true);
        record(&journal, "stored");
        journal.set_privacy(privacy(false));
        journal.segment(&line("stored", 2, "The train is late."));
        journal.speaker(&speaker("stored", "Mai"));
        journal.flush().await;
        let stored = store.session("stored").unwrap();
        assert_eq!(stored.segments[0].original_text, "The train is late.");
        assert_eq!(stored.speakers[0].name.as_deref(), Some("Mai"));

        record(&journal, "unwanted");
        journal.segment(&line("unwanted", 2, "The train is late."));
        journal.flush().await;
        assert_eq!(store.session("unwanted").unwrap_err().code, ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn the_last_session_joins_a_history_that_is_switched_on_after_it() {
        let (journal, store) = journal(false);
        record(&journal, "a");
        let repeat =
            |revision| journal.repeat(vec![speaker("a", "Mai")], vec![line("a", revision, "The ship is late.")]);
        journal.set_privacy(privacy(true));
        repeat(3);
        journal.flush().await;
        let stored = store.session("a").unwrap();
        assert_eq!((stored.session.title.as_str(), stored.session.ended_at.is_some()), ("The ship is late.", true));
        assert_eq!((stored.segments[0].revision, stored.speakers[0].name.as_deref()), (3, Some("Mai")));

        // Doing it again changes nothing that the user has written.
        store.rename_session("a", "Film night").unwrap();
        journal.set_privacy(privacy(false));
        journal.set_privacy(privacy(true));
        repeat(4);
        journal.flush().await;
        let stored = store.session("a").unwrap();
        assert_eq!((stored.session.title.as_str(), stored.segments[0].revision), ("Film night", 4));
    }

    #[tokio::test]
    async fn the_running_session_leaves_the_history_and_comes_back_as_the_user_wants() {
        let (journal, store) = journal(true);
        journal.started(&session("a"));
        journal.segment(&line("a", 1, "The ship"));
        journal.set_privacy(privacy(false));
        journal.segment(&line("a", 2, "The ship is late."));
        journal.flush().await;
        assert!(store.session("a").is_err());

        journal.set_privacy(privacy(true));
        journal.repeat(vec![], vec![line("a", 2, "The ship is late.")]);
        journal.flush().await;
        let stored = store.session("a").unwrap();
        assert_eq!((stored.segments[0].revision, stored.session.ended_at), (2, None));
        journal.finished(&Session { ended_at: Some(unix_ms()), ..session("a") });
        journal.flush().await;
        assert!(store.session("a").unwrap().session.ended_at.is_some());
    }

    #[tokio::test]
    async fn a_deleted_session_does_not_come_back() {
        let (journal, store) = journal(true);
        record(&journal, "a");
        journal.forget(Some("a")).await;
        store.delete_session("a").unwrap();
        journal.segment(&line("a", 2, "Too late"));
        journal.flush().await;
        assert!(store.session("a").is_err() && journal.latest().is_none());
    }

    /// Takes nothing as long as it is full.
    #[derive(Default)]
    struct Disk {
        is_full: bool,
        stored: RefCell<Vec<String>>,
    }

    impl Disk {
        fn take(&self, change: &Change) -> AppResult<()> {
            if self.is_full {
                return Err(AppError::new(ErrorCode::Database, "The disk is full.").retryable(true));
            }
            let mut stored = self.stored.borrow_mut();
            let entry = match change {
                Change::Line(line) if line.original_text == "unreadable" => {
                    return Err(AppError::new(ErrorCode::Database, "The local database is damaged."));
                }
                Change::Session(session) => format!("start {}", session.id),
                // Like in the database, a line needs its session.
                Change::Line(line) if !stored.contains(&format!("start {}", line.session_id)) => {
                    return Err(AppError::new(ErrorCode::NotFound, "This session no longer exists."));
                }
                Change::Line(line) => format!("{} in {}", line.original_text, line.session_id),
                Change::End(session) => format!("end {}", session.id),
                Change::Speaker(_) | Change::SpeakerRemoved(_) | Change::Unwanted(_) => return Ok(()),
            };
            stored.push(entry);
            Ok(())
        }
    }

    #[test]
    fn what_the_database_refuses_is_stored_as_soon_as_it_can() {
        let (mut backlog, mut disk) = (Backlog::default(), Disk { is_full: true, ..Default::default() });
        for change in [
            Change::Session(session("a")),
            Change::Line(line("a", 1, "The ship")),
            Change::Line(TranscriptSegment { id: "a/other".into(), ..line("a", 1, "Really?") }),
            Change::Line(line("a", 2, "The ship is late.")),
            // An old state that arrives late.
            Change::Line(line("a", 1, "The ship")),
        ] {
            backlog.add(change);
            assert!(backlog.work_off(|change| disk.take(change)).is_err());
            assert!(backlog.retry_at.is_some());
        }
        disk.is_full = false;
        backlog.add(Change::End(session("a")));
        backlog.work_off(|change| disk.take(change)).unwrap();
        assert_eq!((backlog.retry_at, backlog.changes.len()), (None, 0));
        let stored = disk.stored.into_inner();
        assert_eq!(stored, ["start a", "The ship is late. in a", "Really? in a", "end a"]);
    }

    #[test]
    fn a_change_that_can_never_be_stored_does_not_hold_up_the_others() {
        let (mut backlog, disk) = (Backlog::default(), Disk::default());
        backlog.add(Change::Session(session("a")));
        backlog.add(Change::Line(line("a", 1, "unreadable")));
        backlog.add(Change::End(session("a")));
        assert_eq!(backlog.work_off(|change| disk.take(change)).unwrap_err().message, "The local database is damaged.");
        assert_eq!((backlog.retry_at, backlog.changes.len()), (None, 0));
        assert_eq!(*disk.stored.borrow(), ["start a", "end a"]);
    }

    #[test]
    fn what_waits_of_a_deleted_session_is_forgotten() {
        let (mut backlog, disk) = (Backlog::default(), Disk::default());
        for id in ["gone", "kept"] {
            backlog.add(Change::Session(session(id)));
            backlog.add(Change::Line(line(id, 1, "Hello")));
        }
        backlog.forget(Some("gone"));
        backlog.work_off(|change| disk.take(change)).unwrap();
        assert_eq!(*disk.stored.borrow(), ["start kept", "Hello in kept"]);
        backlog.add(Change::Session(session("gone too")));
        backlog.forget(None);
        assert!(backlog.changes.is_empty());
    }

    #[test]
    fn a_long_title_ends_with_a_whole_word() {
        assert_eq!(shorten("Short"), "Short");
        let long = "The quick brown fox jumps over the lazy dog, and then it sleeps until noon.";
        assert_eq!(shorten(long), "The quick brown fox jumps over the lazy dog, and then it…");
        // Without spaces there is no better place.
        assert_eq!(shorten(&"字".repeat(80)), format!("{}…", "字".repeat(60)));
    }
}
