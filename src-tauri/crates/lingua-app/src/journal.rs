//! Writes sessions into the database while they run, if the user wants a history.

use crate::outbox::Outbox;
use lingua_engine::ports;
use lingua_store::Store;
use lingua_types::{
    AppError, AppResult, ErrorCode, PrivacySettings, Session, SessionDetail, SpeakerProfile, TranscriptSegment,
};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;

const DAY_MS: i64 = 86_400_000;
const LONGEST_TITLE: usize = 60;

/// The database works in a thread of its own, because the engine must never wait for the disk.
pub(crate) struct Journal {
    entries: Sender<Entry>,
    latest: Latest,
}

/// The running session, or the last one since LINGUA started. Known also when no history is kept.
type Latest = Arc<Mutex<Option<Session>>>;

enum Entry {
    Started(Session),
    Segment(TranscriptSegment),
    Speaker(SpeakerProfile),
    SpeakerRemoved(String),
    Finished(Session),
    Privacy(PrivacySettings),
    /// Answered when everything before it is stored.
    Flush(oneshot::Sender<()>),
}

impl Journal {
    pub fn new(store: Arc<Store>, outbox: Arc<Outbox>, privacy: PrivacySettings) -> AppResult<Self> {
        let (entries, inbox) = channel();
        let latest = Latest::default();
        let mut writer = Writer {
            store,
            outbox,
            privacy,
            latest: latest.clone(),
            running: false,
            first_title: String::new(),
            told: false,
        };
        std::thread::Builder::new()
            .name("lingua-journal".into())
            .spawn(move || {
                writer.forget_old_sessions();
                for entry in inbox {
                    writer.write(entry);
                }
            })
            .map_err(|e| AppError::internal(format!("The thread for the history could not start: {e}")))?;
        Ok(Self { entries, latest })
    }

    fn send(&self, entry: Entry) {
        let _ = self.entries.send(entry);
    }

    /// Takes effect at once: switching the history off also deletes what was stored of the running
    /// session. After switching it on, the caller sends the lines that exist already.
    pub fn set_privacy(&self, privacy: PrivacySettings) {
        self.send(Entry::Privacy(privacy));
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

    pub fn forget(&self, session_id: Option<&str>) {
        lock(&self.latest).take_if(|s| session_id.is_none_or(|id| s.id == id));
    }
}

impl ports::Journal for Journal {
    fn started(&self, session: &Session) {
        *lock(&self.latest) = Some(session.clone());
        self.send(Entry::Started(session.clone()));
    }
    fn segment(&self, segment: &TranscriptSegment) {
        self.send(Entry::Segment(segment.clone()));
    }
    fn speaker(&self, speaker: &SpeakerProfile) {
        self.send(Entry::Speaker(speaker.clone()));
    }
    fn speaker_removed(&self, id: &str) {
        self.send(Entry::SpeakerRemoved(id.into()));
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
    /// The title before anybody changed it.
    first_title: String,
    /// The user knows that the history has a problem.
    told: bool,
}

impl Writer {
    fn write(&mut self, entry: Entry) {
        let keep = self.privacy.save_history;
        let result = match entry {
            Entry::Started(session) => {
                (self.running, self.told) = (true, false);
                self.first_title.clone_from(&session.title);
                self.forget_old_sessions();
                if keep { self.store.save_session(&session) } else { Ok(()) }
            }
            Entry::Segment(line) if keep => self.store.save_segment(&line),
            Entry::Speaker(speaker) if keep => self.store.save_speaker(&speaker),
            Entry::SpeakerRemoved(id) if keep => self.store.delete_speaker(&id),
            Entry::Finished(session) => {
                self.running = false;
                self.finish(session)
            }
            Entry::Privacy(privacy) => self.adopt(privacy),
            Entry::Flush(done) => {
                let _ = done.send(());
                Ok(())
            }
            Entry::Segment(_) | Entry::Speaker(_) | Entry::SpeakerRemoved(_) => Ok(()),
        };
        self.report(result);
    }

    fn report(&mut self, result: AppResult<()>) {
        match result {
            // The session was deleted, or it is from a time without history.
            Err(error) if error.code == ErrorCode::NotFound => {}
            // One message is enough. A full disk would otherwise report every line.
            Err(error) if !std::mem::replace(&mut self.told, true) => {
                self.outbox.problem("The transcript could not be saved", &error);
            }
            _ => {}
        }
    }

    fn finish(&mut self, mut session: Session) -> AppResult<()> {
        let mut result = Ok(());
        if self.privacy.save_history {
            result = self.store.session(&session.id).and_then(|stored| {
                if stored.segments.is_empty() {
                    // Nobody spoke, so there is nothing to look up later.
                    return self.store.delete_session(&session.id);
                }
                session.title = match stored.session.title {
                    title if title != self.first_title => title,
                    title => title_from(&stored.segments).unwrap_or(title),
                };
                self.store.save_session(&session)
            });
        }
        if let Some(latest) = lock(&self.latest).as_mut().filter(|s| s.id == session.id) {
            *latest = session;
        }
        result
    }

    fn adopt(&mut self, privacy: PrivacySettings) -> AppResult<()> {
        let before = std::mem::replace(&mut self.privacy, privacy);
        self.forget_old_sessions();
        if !self.running || before.save_history == self.privacy.save_history {
            return Ok(());
        }
        let Some(session) = lock(&self.latest).clone() else { return Ok(()) };
        if self.privacy.save_history {
            self.store.save_session(&session)
        } else {
            self.store.delete_session(&session.id)
        }
    }

    /// The user can limit how long sessions are kept.
    fn forget_old_sessions(&mut self) {
        let Some(days) = self.privacy.history_days else { return };
        let result = self.store.delete_sessions_before(unix_ms() - i64::from(days) * DAY_MS);
        self.report(result.map(drop));
    }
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

    #[test]
    fn a_long_title_ends_with_a_whole_word() {
        assert_eq!(shorten("Short"), "Short");
        let long = "The quick brown fox jumps over the lazy dog, and then it sleeps until noon.";
        assert_eq!(shorten(long), "The quick brown fox jumps over the lazy dog, and then it…");
        // Without spaces there is no better place.
        assert_eq!(shorten(&"字".repeat(80)), format!("{}…", "字".repeat(60)));
    }
}
