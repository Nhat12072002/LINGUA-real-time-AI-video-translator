//! Application services of LINGUA, independent of the window toolkit.
//!
//! [`App`] has one method for each command of the windows. It connects the engine with the
//! database, the keys, the providers and the models on this computer. Its surroundings are
//! handed in, so everything here is tested without a window, a sound card or a network.

mod connections;
mod desk;
mod history;
mod journal;
pub mod logging;
mod models;
mod outbox;
mod preview;
mod settings;
#[cfg(test)]
mod testing;
mod voices;

use desk::Desk;
use journal::Journal;
use lingua_audio::{devices, sessions};
use lingua_engine::Engine;
use lingua_engine::ports::{Events, Ports, Services, Sound, WindowsSound};
use lingua_engine::speakers::first_voices;
use lingua_local::catalog::CATALOG;
use lingua_local::download::{ModelStore, download_client};
use lingua_local::runtime::LocalRuntime;
use lingua_providers::http::shared_client;
use lingua_store::{KeyStore, Opened, Store, WindowsKeyStore};
use lingua_types::{
    ActiveService, AppError, AppEvent, AppResult, AudioApp, AudioDevice, Bootstrap, EngineState, EngineStatus,
    LANGUAGES, LOCAL_CONNECTION_ID, Notice, NoticeLevel, Settings,
};
use outbox::Outbox;
pub use outbox::Windows;
use preview::Stage;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// The folders of LINGUA.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Settings and history.
    pub data: PathBuf,
    /// Models and log files, which can be large and belong to this computer only.
    pub local: PathBuf,
}

impl Paths {
    pub fn database(&self) -> PathBuf {
        self.data.join("lingua.db")
    }

    pub fn models(&self) -> PathBuf {
        self.local.join("models")
    }

    pub fn logs(&self) -> PathBuf {
        self.local.join("logs")
    }

    /// Remembers changed volumes until they are restored, see [`lingua_audio::volume`].
    fn volumes(&self) -> PathBuf {
        self.local.join("volumes.json")
    }
}

/// Everything outside of LINGUA that it touches.
pub struct Surroundings {
    pub paths: Paths,
    pub keys: Arc<dyn KeyStore>,
    pub sound: Arc<dyn Sound>,
    pub windows: Arc<dyn Windows>,
}

impl Surroundings {
    pub fn of_this_computer(paths: Paths, windows: Arc<dyn Windows>) -> Self {
        // Before anything else: a crash may have left other applications silent, and this repairs it.
        let sound = Arc::new(WindowsSound::new(paths.volumes()));
        Self { paths, keys: Arc::new(WindowsKeyStore), sound, windows }
    }
}

/// All methods need a Tokio runtime, except [`App::open`].
#[derive(Clone)]
pub struct App(Arc<Inner>);

struct Inner {
    paths: Paths,
    store: Arc<Store>,
    keys: Arc<dyn KeyStore>,
    sound: Arc<dyn Sound>,
    outbox: Arc<Outbox>,
    journal: Arc<Journal>,
    desk: Arc<Desk>,
    engine: Engine,
    settings: Mutex<Settings>,
    /// Held while settings or connections change, so that two changes never mix.
    changes: tokio::sync::Mutex<()>,
    stage: Stage,
    /// Ends when the user forbids online services. A session has its own.
    online: Mutex<CancellationToken>,
    /// What happened before a window could show it.
    news: Mutex<Vec<Notice>>,
}

impl App {
    /// Opens the database and gets everything ready. Works on the disk, but not on the network.
    pub fn open(around: Surroundings) -> AppResult<Self> {
        let Surroundings { paths, keys, sound, windows } = around;
        let mut news = vec![];
        let Opened { store, moved_aside } = Store::open(&paths.database())?;
        if let Some(file) = moved_aside {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let message = format!(
                "The old one was damaged. It is still in the data folder, as {name}. Add your online providers again. \
                 Their old keys stay in the Credential Manager of Windows, as LINGUA/connection/…, until you delete \
                 them there."
            );
            news.push(Notice {
                message: Some(message),
                ..Notice::new(NoticeLevel::Warning, "LINGUA started with a new database")
            });
        }
        // LINGUA can work without them.
        if let Err(error) = journal::complete_crashed(&store) {
            tracing::warn!(code = ?error.code, "the sessions that a crash left open could not be completed");
        }
        let (accounts, problem) = connections::load(&store, keys.as_ref())?;
        news.extend(problem.map(|error| Notice::from_error("A stored key could not be read", &error)));

        let mut settings = store.settings()?;
        connections::release_unknown(&mut settings, &accounts);
        let known = accounts.iter().map(|a| a.connection.id.clone()).collect();
        if let Err(error) = settings::tidy(&mut settings, &known) {
            tracing::warn!(code = ?error.code, "the stored settings make no sense and start again");
            // Nobody may be recorded, or send something to the internet, only because of a reset.
            settings = Settings { general: settings.general, privacy: settings.privacy, ..Default::default() };
            // The first try may have ended before these two were repaired. Nothing is left to refuse.
            settings::tidy(&mut settings, &known)?;
            let message = "They were not valid any more. Your privacy settings, history, glossary and providers are \
                still there.";
            news.push(Notice {
                message: Some(message.into()),
                ..Notice::new(NoticeLevel::Warning, "The settings were reset")
            });
        }

        let store = Arc::new(store);
        let outbox = Arc::new(Outbox::new(windows)?);
        let journal = Arc::new(Journal::new(store.clone(), outbox.clone(), settings.privacy.clone())?);
        let runtime = LocalRuntime::new(ModelStore::new(paths.models(), download_client()?));
        let desk = Arc::new(Desk::new(accounts, shared_client()?, runtime, store.clone()));
        let ports =
            Ports { services: desk.clone(), events: outbox.clone(), journal: journal.clone(), sound: sound.clone() };
        let engine = Engine::new(ports, settings.clone(), store.glossary()?);
        let app = Self(Arc::new(Inner {
            paths,
            store,
            keys,
            sound,
            outbox,
            journal,
            desk,
            engine,
            settings: Mutex::new(settings.clone()),
            changes: tokio::sync::Mutex::default(),
            stage: Stage::default(),
            online: Mutex::default(),
            news: Mutex::new(news),
        }));
        app.configure_models(&settings);
        Ok(app)
    }

    /// Everything a window needs to draw its first frame.
    pub fn bootstrap(&self) -> Bootstrap {
        Bootstrap {
            version: env!("CARGO_PKG_VERSION").into(),
            settings: self.settings(),
            languages: LANGUAGES.to_vec(),
            providers: desk::descriptors(),
            connections: self.0.desk.connections(),
            status: self.0.engine.status(),
            segments: self.0.engine.segments(),
            speakers: self.0.engine.speakers(),
        }
    }

    /// Tells the main window what happened before it was there: messages from the start, and downloads that run or
    /// were interrupted.
    pub fn catch_up(&self) {
        let news = std::mem::take(&mut *self.0.news.lock().unwrap_or_else(|e| e.into_inner()));
        news.into_iter().for_each(|notice| self.0.outbox.event(AppEvent::Notice { notice }));
        let models = self.0.desk.runtime.models();
        for progress in models.active().into_iter().chain(models.interrupted()) {
            self.0.outbox.event(AppEvent::Download { progress });
        }
    }

    /// Adds a message that is shown as soon as there is a window for it.
    pub fn tell_later(&self, notice: Notice) {
        self.0.news.lock().unwrap_or_else(|e| e.into_inner()).push(notice);
    }

    pub fn status(&self) -> EngineStatus {
        self.0.engine.status()
    }

    pub async fn start_session(&self) -> AppResult<EngineStatus> {
        self.stop_preview();
        self.0.engine.start().await
    }

    /// Loads the models of this computer before they are needed, so that the first start is quick too.
    /// Only for users who want to keep them in memory, and only with enough of it.
    pub async fn warm_up(&self) {
        let settings = self.settings();
        let wanted = settings.general.setup_done && settings.performance.keep_models_loaded;
        if !wanted || self.status().state != EngineState::Idle || memory_bytes() < ENOUGH_MEMORY {
            return;
        }
        let is_here = |info: &ActiveService| info.connection_id == LOCAL_CONNECTION_ID;
        let recognizer = self.0.desk.recognizer(&settings).ok().filter(|s| is_here(&s.info));
        let translator = self.0.desk.translator(&settings).ok().filter(|s| is_here(&s.info));
        let quick = self.0.desk.quick_translator(&settings);
        // One after the other, because the user may be doing something else. A session that starts
        // meanwhile waits for the same models, and tells the user when one is broken.
        if let Some(service) = recognizer {
            let _ = service.worker.prepare().await;
        }
        for service in quick.into_iter().chain(translator) {
            let _ = service.worker.prepare().await;
        }
        // These two are small, and every line needs them.
        let _ = self.0.desk.sound_judge().prepare().await;
        let tells_apart = settings.recognition.identify_speakers;
        if let Some(identifier) = tells_apart.then(|| self.0.desk.speaker_identifier(&settings)).flatten() {
            let _ = identifier.prepare().await;
        }
        let _ = self.warm_up_voices(&settings).await;
        // The user may not want to keep them any more.
        self.0.engine.free_memory();
    }

    /// Loads the voices that the first lines can need: the one for everybody and, when LINGUA tells speakers apart,
    /// those of the first man and the first woman.
    async fn warm_up_voices(&self, settings: &Settings) -> AppResult<()> {
        if !settings.features.voice {
            return Ok(());
        }
        let service = self.0.desk.synthesizer(settings)?;
        if service.info.connection_id != LOCAL_CONNECTION_ID {
            return Ok(());
        }
        let tells_apart = settings.recognition.identify_speakers && self.0.desk.speaker_identifier(settings).is_some();
        for voice in first_voices(&service.worker.voices().await?, settings, tells_apart) {
            service.worker.prepare(&voice.voice_id).await?;
        }
        Ok(())
    }

    pub async fn stop_session(&self) -> EngineStatus {
        self.0.engine.stop().await
    }

    pub async fn toggle_session(&self) -> AppResult<EngineStatus> {
        match self.status().state {
            EngineState::Idle | EngineState::Failed => self.start_session().await,
            EngineState::Starting | EngineState::Listening | EngineState::Stopping => Ok(self.stop_session().await),
        }
    }

    /// Stops everything and stores what is left, because LINGUA is being closed.
    pub async fn close(&self) {
        self.stop_preview();
        self.0.engine.shut_down().await;
        self.0.journal.flush().await;
    }

    pub async fn list_audio_devices(&self) -> AppResult<Vec<AudioDevice>> {
        blocking(devices::list).await
    }

    pub async fn list_audio_apps(&self) -> AppResult<Vec<AudioApp>> {
        blocking(sessions::list_apps).await
    }

    pub fn paths(&self) -> &Paths {
        &self.0.paths
    }

    /// Shows a problem in the main window.
    pub fn report(&self, title: &str, error: &AppError) {
        self.0.outbox.problem(title, error);
    }

    /// Only pages that LINGUA itself links to may be opened, whatever a window asks for.
    pub fn is_known_page(&self, url: &str) -> bool {
        let providers = desk::descriptors();
        url == WINDOWS_SPEECH_SETTINGS
            || providers.iter().any(|p| p.key_url.as_deref() == Some(url))
            || CATALOG.iter().any(|m| m.license_url == url || m.source_url == url)
    }

    /// Ends as soon as the user forbids online services. Whoever takes it before reading the settings also learns
    /// of a change that comes right afterwards.
    fn online(&self) -> CancellationToken {
        self.0.online.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Ends what runs outside of a session and sends something to the internet.
    fn stop_online(&self) {
        std::mem::take(&mut *self.0.online.lock().unwrap_or_else(|e| e.into_inner())).cancel();
        self.stop_preview();
    }

    async fn with_store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Store) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let store = self.0.store.clone();
        blocking(move || work(&store)).await
    }
}

/// Here the user adds more voices to Windows.
const WINDOWS_SPEECH_SETTINGS: &str = "ms-settings:speech";
/// The models take up to 4.5 GB, and the video needs room as well.
const ENOUGH_MEMORY: u64 = 12_000_000_000;
/// Computers with 16 GB. They report a little less, because some of it belongs to the devices.
const ENOUGH_FOR_INSTANT_TEXT: u64 = 14_000_000_000;

fn memory_bytes() -> u64 {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: the structure knows its size, and Windows only writes into it.
    match unsafe { GlobalMemoryStatusEx(&mut status) } {
        Ok(()) => status.ullTotalPhys,
        Err(_) => 0,
    }
}

/// For everything that waits for the disk, Windows or a device.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err(AppError::internal("LINGUA ran into a problem. The log file says more about it.")))
}

#[cfg(test)]
mod tests {
    use crate::testing::{TestApp, line, session};
    use lingua_types::{
        PrivacySettings, SessionQuery, Settings, SubtitleSettings, TranscriptSegment, TranslationStatus,
    };

    #[tokio::test]
    async fn what_uses_the_internet_ends_when_the_user_forbids_that() {
        let test = TestApp::open();
        let running = test.app.online();
        test.app.change_settings(|s| s.privacy.save_history = false).await.unwrap();
        assert!(!running.is_cancelled());
        test.app.change_settings(|s| s.privacy.local_only = true).await.unwrap();
        assert!(running.is_cancelled() && !test.app.online().is_cancelled());
    }

    #[tokio::test]
    async fn a_session_that_a_crash_left_open_looks_like_any_other_after_the_start() {
        let test = TestApp::open_with(|store| {
            store.save_session(&session("nobody spoke")).unwrap();
            store.save_session(&session("a")).unwrap();
            let line = line("a", 1, "The ship is late.");
            store.save_segment(&TranscriptSegment { translation_status: TranslationStatus::Pending, ..line }).unwrap();
        });
        let page = test.app.list_sessions(SessionQuery::default()).await.unwrap();
        let sessions: Vec<_> = page.sessions.iter().map(|s| (s.title.as_str(), s.ended_at.is_some())).collect();
        assert_eq!(sessions, [("The ship is late.", true)]);
        let detail = test.app.get_session("a".into()).await.unwrap();
        assert_eq!(detail.segments[0].translation_status, TranslationStatus::Failed);
    }

    #[tokio::test]
    async fn settings_that_make_no_sense_are_reset_but_not_those_about_privacy() {
        let privacy = PrivacySettings { save_history: false, history_days: Some(0), local_only: true };
        let test = TestApp::open_with(|store| {
            let mut settings = Settings { privacy: privacy.clone(), ..Default::default() };
            settings.translation.target_language = "from a newer version".into();
            settings.subtitles.font_size = 77;
            store.save_settings(&settings).unwrap();
        });
        let settings = test.app.settings();
        assert_eq!(settings.subtitles, SubtitleSettings::default());
        // No days at all would delete everything.
        assert_eq!(settings.privacy, PrivacySettings { history_days: None, ..privacy });
    }
}
