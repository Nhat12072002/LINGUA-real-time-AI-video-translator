use crate::network;
use crate::ports::Events;
use lingua_types::{
    AppError, AppEvent, EngineState, EngineStatus, ErrorCode, Notice, NoticeLevel, OutputFeatures, PipelineActivity,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The same problem is reported again only after this time.
const REPEAT_NOTICE: Duration = Duration::from_secs(45);

/// What the windows see of the engine. Every real change is sent, nothing else.
pub(crate) struct Board {
    pub events: Arc<dyn Events>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    status: EngineStatus,
    activity: PipelineActivity,
    noticed: HashMap<(String, ErrorCode), Instant>,
}

/// Work that is visible while it runs.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Work {
    Transcribing,
    Translating,
    GeneratingVoice,
}

impl Board {
    pub fn new(events: Arc<dyn Events>) -> Self {
        Self { events, state: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> EngineStatus {
        self.lock().status.clone()
    }

    pub fn update(&self, edit: impl FnOnce(&mut EngineStatus)) {
        let mut state = self.lock();
        let before = state.status.clone();
        edit(&mut state.status);
        // The user may have moved on to services that do not need the internet.
        let is_needed = network::is_needed(&state.status);
        state.status.offline &= is_needed;
        if state.status != before {
            // Sent under the lock, so that the last event always shows the last state.
            self.events.event(AppEvent::Status { status: state.status.clone() });
        }
    }

    pub fn activity(&self, edit: impl FnOnce(&mut PipelineActivity)) {
        let mut state = self.lock();
        let before = state.activity;
        edit(&mut state.activity);
        if state.activity != before {
            self.events.event(AppEvent::Activity { activity: state.activity });
        }
    }

    /// Counts a piece of work until the returned guard is dropped.
    pub fn busy(self: &Arc<Self>, work: Work) -> Busy {
        self.activity(|a| *counter(a, work) += 1);
        Busy { board: self.clone(), work }
    }

    pub fn notice(&self, level: NoticeLevel, title: &str, message: impl Into<String>) {
        let notice = Notice { message: Some(message.into()), ..Notice::new(level, title) };
        self.events.event(AppEvent::Notice { notice });
    }

    /// Reports an error, but not once per line while the problem lasts.
    pub fn problem(&self, title: &str, error: &AppError) {
        self.report(title, error, REPEAT_NOTICE);
    }

    /// Reports an error only once per session, because LINGUA goes on and the user has heard the advice.
    pub fn problem_once(&self, title: &str, error: &AppError) {
        self.report(title, error, Duration::MAX);
    }

    /// `pause` is the time in which the same problem is not reported again.
    fn report(&self, title: &str, error: &AppError, pause: Duration) {
        if error.is_cancelled() {
            return;
        }
        let key = (title.to_owned(), error.code);
        let repeated = self.lock().noticed.insert(key, Instant::now()).is_some_and(|last| last.elapsed() < pause);
        if !repeated {
            self.events.event(AppEvent::Notice { notice: Notice::from_error(title, error) });
        }
    }

    /// Shows what the next session will produce.
    pub fn preset(&self, features: OutputFeatures) {
        self.update(|s| s.features = features);
    }

    /// Nothing runs. `error` tells why the last session ended, if it did not end by itself.
    pub fn rest(&self, features: OutputFeatures, error: Option<AppError>) {
        self.activity(|a| *a = PipelineActivity::default());
        let state = if error.is_some() { EngineState::Failed } else { EngineState::Idle };
        self.update(|s| *s = EngineStatus { state, error, features, ..Default::default() });
    }

    /// Starts from a clean slate, for example with a new session.
    pub fn reset(&self) {
        self.activity(|a| *a = PipelineActivity::default());
        self.lock().noticed.clear();
    }
}

fn counter(activity: &mut PipelineActivity, work: Work) -> &mut u32 {
    match work {
        Work::Transcribing => &mut activity.transcribing,
        Work::Translating => &mut activity.translating,
        Work::GeneratingVoice => &mut activity.generating_voice,
    }
}

pub(crate) struct Busy {
    board: Arc<Board>,
    work: Work,
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.board.activity(|a| {
            let count = counter(a, self.work);
            *count = count.saturating_sub(1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Recorder;
    use lingua_types::ActiveService;

    #[test]
    fn only_changes_are_sent() {
        let events = Arc::new(Recorder::default());
        let board = Arc::new(Board::new(events.clone()));
        board.update(|s| s.detail = None);
        assert_eq!(events.count(), 0);
        board.update(|s| s.detail = Some("Getting everything ready".into()));
        {
            let _one = board.busy(Work::Translating);
            let _two = board.busy(Work::Translating);
            assert_eq!(events.activity().translating, 2);
        }
        assert_eq!(events.activity().translating, 0);
        assert_eq!(events.count(), 5);
    }

    #[test]
    fn only_an_online_service_can_be_offline() {
        let board = Board::new(Arc::new(Recorder::default()));
        let offline = |is_local| {
            let service = ActiveService { connection_id: "a".into(), name: "A".into(), model: None, is_local };
            board.update(|s| s.translation = Some(service));
            board.status().offline
        };
        board.update(|s| s.offline = true);
        assert!(!offline(false));
        board.update(|s| s.offline = true);
        assert!(offline(false));
        assert!(!offline(true));
    }

    #[test]
    fn a_lasting_problem_is_reported_once() {
        let events = Arc::new(Recorder::default());
        let board = Board::new(events.clone());
        let limited = AppError::new(ErrorCode::RateLimited, "Too many requests.");
        (0..10).for_each(|_| board.problem("Translation failed", &limited));
        board.problem("Translation failed", &AppError::new(ErrorCode::Timeout, "No answer."));
        board.problem("Translation failed", &AppError::cancelled());
        assert_eq!(events.notices().len(), 2);
    }

    #[test]
    fn some_problems_are_reported_once_per_session() {
        let events = Arc::new(Recorder::default());
        let board = Board::new(events.clone());
        let busy = AppError::new(ErrorCode::Timeout, "The computer was too busy.");
        let count = |title| events.notices().iter().filter(|notice| notice.title == title).count();
        let twice = || {
            for _ in 0..2 {
                board.problem("A line is late", &busy);
                board.problem_once("Words are missing", &busy);
                // The next time is much later.
                board.lock().noticed.values_mut().for_each(|last| *last -= REPEAT_NOTICE);
            }
            [count("A line is late"), count("Words are missing")]
        };
        assert_eq!(twice(), [2, 1]);
        board.reset();
        assert_eq!(twice(), [4, 2]);
    }
}
