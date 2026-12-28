use crate::board::Board;
use crate::ports::Ports;
use crate::priority::Priority;
use crate::recordings::Recordings;
use crate::session::{Renewal, Session};
use lingua_types::{
    AppError, AppResult, EngineState, EngineStatus, GlossaryEntry, PreviewState, SegmentPatch, Settings, SpeakerPatch,
    SpeakerProfile, TranscriptSegment,
};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// Time to finish the text of lines that were heard before STOP.
const PATIENCE: Duration = Duration::from_secs(4);

/// Starts and stops sessions. There is one engine, and it runs one session at a time.
///
/// All methods need a Tokio runtime.
#[derive(Clone)]
pub struct Engine(Arc<Inner>);

struct Inner {
    ports: Ports,
    board: Arc<Board>,
    recordings: Arc<Recordings>,
    /// Held while a session starts or stops, so the two never overlap.
    gate: tokio::sync::Mutex<()>,
    state: Mutex<State>,
}

struct State {
    settings: Settings,
    glossary: Arc<[GlossaryEntry]>,
    /// The running session, or the last one.
    session: Option<Arc<Session>>,
    /// Present while the session runs.
    running: Option<Priority>,
    /// Present while a session is being opened.
    starting: Option<Start>,
    /// The voice sample that plays beside the session.
    sample: PreviewState,
    /// Ends the freeing of memory, when a session needs the models again.
    freeing: CancellationToken,
}

struct Start {
    /// Gives it up while it is still loading.
    cancel: CancellationToken,
    /// Those of the new session. What the user forbids holds at once.
    settings: watch::Sender<Arc<Settings>>,
    /// What else has changed meanwhile. The session may have looked for its services before that.
    renewals: Vec<Renewal>,
}

impl Engine {
    pub fn new(ports: Ports, settings: Settings, glossary: Vec<GlossaryEntry>) -> Self {
        let board = Arc::new(Board::new(ports.events.clone()));
        board.preset(settings.features);
        let state = State {
            settings,
            glossary: glossary.into(),
            session: None,
            running: None,
            starting: None,
            sample: PreviewState::Stopped,
            freeing: CancellationToken::new(),
        };
        Self(Arc::new(Inner {
            ports,
            board,
            recordings: Arc::default(),
            gate: tokio::sync::Mutex::new(()),
            state: Mutex::new(state),
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn session(&self) -> Option<Arc<Session>> {
        self.state().session.clone()
    }

    pub fn status(&self) -> EngineStatus {
        self.0.board.status()
    }

    /// Loads everything and starts to listen. Does nothing when LINGUA already listens.
    pub async fn start(&self) -> AppResult<EngineStatus> {
        std::mem::take(&mut self.state().freeing).cancel();
        let _gate = self.0.gate.lock().await;
        let cancel = CancellationToken::new();
        let (settings, glossary) = {
            let mut state = self.state();
            if state.running.is_some() {
                return Ok(self.status());
            }
            let settings = watch::Sender::new(Arc::new(state.settings.clone()));
            state.starting = Some(Start { cancel: cancel.clone(), settings: settings.clone(), renewals: vec![] });
            (settings, state.glossary.clone())
        };
        self.0.board.reset();
        self.0.board.update(|s| {
            *s = EngineStatus {
                state: EngineState::Starting,
                detail: Some("Getting everything ready".into()),
                features: settings.borrow().features,
                ..Default::default()
            }
        });

        let priority = Priority::raise();
        let (ports, board) = (self.0.ports.clone(), self.0.board.clone());
        let opened = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(AppError::cancelled()),
            opened = Session::open(ports, board, self.0.recordings.clone(), settings, glossary) => opened,
        };
        let mut state = self.state();
        let renewals = state.starting.take().map(|start| start.renewals).unwrap_or_default();
        match opened {
            Ok(session) => {
                // The lines of the last session make room for the new ones. Until here the user still sees them.
                self.0.recordings.clear();
                state.session = Some(session.clone());
                state.running = Some(priority);
                // Changes that were made while the models loaded.
                session.apply(state.settings.clone());
                renewals.into_iter().for_each(|renewal| session.renew(renewal));
                session.sample(state.sample);
                session.book().glossary = state.glossary.clone();
                self.supervise(session);
                Ok(self.status())
            }
            Err(error) => {
                let error = (!error.is_cancelled()).then_some(error);
                self.0.board.rest(state.settings.features, error.clone());
                drop(state);
                self.free_memory();
                error.map_or_else(|| Ok(self.status()), Err)
            }
        }
    }

    /// Ends the session when it cannot go on.
    fn supervise(&self, session: Arc<Session>) {
        let engine = self.clone();
        tokio::spawn(async move {
            let error = tokio::select! {
                _ = session.cancel.cancelled() => return,
                error = session.failed() => error,
            };
            engine.end(PATIENCE, Some((session, error))).await;
            engine.free_memory();
        });
    }

    /// Stops listening and speaking at once. Returns when the last lines are finished.
    pub async fn stop(&self) -> EngineStatus {
        self.end(PATIENCE, None).await;
        self.free_memory();
        self.status()
    }

    /// Stops without finishing anything, because LINGUA is being closed.
    pub async fn shut_down(&self) {
        self.end(Duration::ZERO, None).await;
    }

    async fn end(&self, patience: Duration, failure: Option<(Arc<Session>, AppError)>) {
        {
            let mut state = self.state();
            std::mem::take(&mut state.freeing).cancel();
            if let Some(start) = &state.starting {
                start.cancel.cancel();
            }
        }
        // First come, first served: a start that was asked for later is not affected.
        let _gate = self.0.gate.lock().await;
        let running = self.state().running.is_some();
        let Some(session) = self.session().filter(|_| running) else { return };
        let (failed, error) = failure.map_or((None, None), |(session, error)| (Some(session), Some(error)));
        if failed.is_some_and(|failed| !Arc::ptr_eq(&failed, &session)) {
            return;
        }
        self.0.board.update(|s| {
            s.state = EngineState::Stopping;
            s.detail = Some("Finishing the last lines".into());
        });
        session.close(patience).await;
        let mut state = self.state();
        state.running = None;
        self.0.board.rest(state.settings.features, error);
    }

    /// Frees the memory of the models on this computer, unless the user wants to keep them there or
    /// something works with them. Returns at once, and nothing has to wait for it: a model that is
    /// loading can be freed only when it is ready.
    pub fn free_memory(&self) {
        let (engine, needed) = (self.clone(), self.state().freeing.clone());
        tokio::spawn(needed.run_until_cancelled_owned(async move {
            let _gate = engine.0.gate.lock().await;
            let can_go = {
                let state = engine.state();
                let is_idle = state.running.is_none() && state.sample == PreviewState::Stopped;
                is_idle && !state.settings.performance.keep_models_loaded
            };
            if can_go {
                engine.0.ports.services.release().await;
            }
        }));
    }

    /// Changed settings take effect at once, also in a running session.
    pub fn apply(&self, settings: &Settings) {
        let mut state = self.state();
        let before = std::mem::replace(&mut state.settings, settings.clone());
        match (&state.starting, &state.session) {
            (Some(start), _) => drop(start.settings.send_replace(Arc::new(settings.clone()))),
            (None, Some(session)) if state.running.is_some() => session.apply(settings.clone()),
            (None, _) => self.0.board.preset(settings.features),
        }
        drop(state);
        if before.performance.keep_models_loaded && !settings.performance.keep_models_loaded {
            self.free_memory();
        }
        let (old, new) = (&before.dubbing, &settings.dubbing);
        if (&old.service, old.auto_assign, &old.voices) != (&new.service, new.auto_assign, &new.voices) {
            // The lines have other voices now.
            self.0.recordings.clear();
        }
    }

    /// Something changed that the settings do not show. The running session creates the services again
    /// that it concerns.
    pub fn renew(&self, renewal: Renewal) {
        let mut state = self.state();
        if let Some(start) = &mut state.starting {
            start.renewals.push(renewal);
        } else if let Some(session) = &state.session {
            session.renew(renewal);
        }
    }

    pub fn set_glossary(&self, entries: Vec<GlossaryEntry>) {
        let mut state = self.state();
        state.glossary = entries.into();
        if let Some(session) = &state.session {
            session.book().glossary = state.glossary.clone();
        }
    }

    /// Lines of the running session, or of the last one since LINGUA started.
    pub fn segments(&self) -> Vec<TranscriptSegment> {
        self.session().map(|s| s.book().all()).unwrap_or_default()
    }

    pub fn segment(&self, id: &str) -> Option<TranscriptSegment> {
        self.session()?.book().find(id).cloned()
    }

    pub fn speakers(&self) -> Vec<SpeakerProfile> {
        self.session().map(|s| s.book().speakers.profiles()).unwrap_or_default()
    }

    /// The generated voices of the last lines.
    pub fn recordings(&self) -> &Recordings {
        &self.0.recordings
    }

    /// The user listens to a voice sample. The live voice waits until it is over, and what LINGUA
    /// hears of it is not dialogue.
    pub fn sample(&self, sample: PreviewState) {
        let mut state = self.state();
        state.sample = sample;
        if let Some(session) = &state.session {
            session.sample(sample);
        }
        drop(state);
        if sample == PreviewState::Stopped {
            self.free_memory();
        }
    }

    /// Corrects a line of the current session. `None` when it belongs to another one.
    pub fn edit(&self, segment_id: &str, patch: &SegmentPatch) -> Option<TranscriptSegment> {
        self.session()?.edit(segment_id, patch)
    }

    /// Translates a line of the running session again. The result arrives as an event.
    pub fn retranslate(&self, segment_id: &str) -> Option<TranscriptSegment> {
        self.session()?.retranslate(segment_id)
    }

    /// Stores a new translation of a line of the last session, which does not run any more.
    /// `asked` is the line as it was when the translator got it.
    pub fn set_translation(&self, asked: &TranscriptSegment, translation: &str) -> Option<TranscriptSegment> {
        self.session()?.set_translation(asked, translation)
    }

    pub fn edit_speaker(&self, speaker_id: &str, patch: &SpeakerPatch) -> Option<SpeakerProfile> {
        self.session()?.edit_speaker(speaker_id, patch)
    }

    /// Adds a speaker to the current session. `None` when it is another session.
    pub fn add_speaker(&self, session_id: &str, name: String) -> Option<SpeakerProfile> {
        self.session().filter(|s| s.id == session_id).map(|s| s.add_speaker(name))
    }

    /// Forgets the lines of the last session, because the user deleted it.
    pub fn forget(&self, session_id: Option<&str>) {
        let mut state = self.state();
        if state.running.is_none() && session_id.is_none_or(|id| state.session.as_ref().is_some_and(|s| s.id == id)) {
            state.session = None;
            self.0.recordings.clear();
        }
    }
}

#[cfg(test)]
mod tests;
