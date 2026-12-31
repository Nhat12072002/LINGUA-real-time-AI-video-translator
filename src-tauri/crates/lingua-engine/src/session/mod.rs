//! One run from START to STOP.
//!
//! ```text
//! listen (thread) ─ HeardQueue ─ recognize ─ translate ─ voice
//!             └ write (thread) ┘         └ sketch
//! ```
//!
//! The stages share a [`Session`]. Every change of a line goes through
//! [`Session::change`], which reports and stores the changes in their order.

mod correct;
mod listen;
mod monitor;
mod recognize;
mod reconfigure;
mod sketch;
mod translate;
mod voice;
mod write;

use crate::board::Board;
use crate::clock::Clock;
use crate::context::Conversation;
use crate::language::LanguageTracker;
use crate::metrics::Stage;
use crate::ports::{Ports, Service};
use crate::queue::{Heard, HeardQueue};
use crate::recordings::Recordings;
use crate::speakers::SpeakerTracker;
use async_trait::async_trait;
use lingua_audio::capture::{CaptureControl, CaptureStream};
use lingua_providers::{Listening, Live, RecognitionRequest, SoundJudge, SpeakerIdentifier, SpeechRecognizer};
use lingua_types::{
    AppError, AppEvent, AppResult, Capabilities, CaptureInfo, CaptureSource, EngineState, ErrorCode, GlossaryEntry,
    OperatingMode, PreviewState, SegmentLatency, Settings, SpeakerProfile, TranscriptSegment, TranscriptionStatus,
    TranslationStatus, VoiceStatus,
};
pub use reconfigure::Renewal;
use sketch::Sketch;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
pub(crate) use translate::Translation;
pub(crate) use voice::Voice;

/// A provider that cannot be reached is tried again for this long after a line
/// ended. A later result would be of no use.
const PATIENCE_MS: i64 = 20_000;
const RETRY: Duration = Duration::from_millis(1_500);
/// After an error that needs the user, for example a wrong key, the provider is
/// left alone for this long.
const PAUSE_AFTER_REFUSAL: Duration = Duration::from_secs(30);
/// Subtitles that are about to start wait this long for an online voice.
const VOICE_LIMIT: Duration = Duration::from_millis(if cfg!(test) { 500 } else { 10_000 });
/// Older lines are forgotten. They are still in the database.
const MAX_LINES: usize = 5_000;
/// What LINGUA plays echoes in the room for a moment.
const ECHO_MS: i64 = 300;
/// What the user can do when the computer has too much work.
const LESS_WORK: &str = "Choose a faster recognition model, or close other programs that keep the computer busy.";

pub(crate) struct Session {
    pub id: String,
    pub ports: Ports,
    pub board: Arc<Board>,
    pub recordings: Arc<Recordings>,
    pub clock: Clock,
    pub heard: HeardQueue,
    /// Ends every kind of work that belongs to the session.
    pub cancel: CancellationToken,
    /// Ends only the listening, so that the last lines can still be finished.
    pub hush: CancellationToken,
    pub stats: Mutex<Stats>,
    /// A line has words that nobody has translated yet.
    new_words: Notify,
    tasks: TaskTracker,
    /// Where the async tasks run. A thread of the session can wait for one of them there.
    runtime: tokio::runtime::Handle,
    record: Mutex<lingua_types::Session>,
    settings: watch::Sender<Arc<Settings>>,
    /// What has changed besides the settings and has not reached the services yet.
    renewals: watch::Sender<Vec<Renewal>>,
    book: Mutex<Book>,
    stages: RwLock<Stages>,
    /// The error that ended the session.
    failure: watch::Sender<Option<AppError>>,
    capture: Mutex<monitor::Capture>,
    ears: Mutex<Option<std::sync::mpsc::Sender<listen::Command>>>,
    /// Session time until which the voice of LINGUA is in the air.
    speaking_until_ms: AtomicI64,
    /// The same for a voice sample.
    sample_until_ms: AtomicI64,
    /// A voice sample plays, or it is being generated.
    has_sample: AtomicBool,
}

/// The services in use. Each one can be exchanged while the session runs.
struct Stages {
    recognition: Arc<Recognition>,
    identifier: Option<Arc<dyn SpeakerIdentifier>>,
    judge: Option<Arc<dyn SoundJudge>>,
    translation: Slot<Translation>,
    sketch: Option<Arc<Sketch>>,
    voice: Slot<Voice>,
}

pub(crate) struct Recognition {
    pub service: Service<dyn SpeechRecognizer>,
    pub breaker: Breaker,
    /// The spoken language that the user has chosen for it. The settings may name another one already
    /// that this recogniser does not know.
    pub language: Option<String>,
}

/// Stands in for the recogniser when the session is over.
struct Nobody;

#[async_trait]
impl SpeechRecognizer for Nobody {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    async fn transcribe(
        &self,
        _: RecognitionRequest,
        _: &CancellationToken,
    ) -> AppResult<lingua_providers::Recognition> {
        Err(AppError::cancelled())
    }
}

/// An optional stage.
pub(crate) enum Slot<T> {
    Off,
    On(Arc<T>),
    /// It is wanted, but it cannot work.
    Broken(AppError),
}

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Off => Self::Off,
            Self::On(stage) => Self::On(stage.clone()),
            Self::Broken(error) => Self::Broken(error.clone()),
        }
    }
}

impl<T> Slot<T> {
    fn on(&self) -> Option<&Arc<T>> {
        match self {
            Self::On(stage) => Some(stage),
            _ => None,
        }
    }
}

/// Lines and what was learned from them.
#[derive(Default)]
pub(crate) struct Book {
    /// In the order of the dialogue.
    lines: BTreeMap<i64, TranscriptSegment>,
    /// For lines that nobody has finished: the words that their visible translation belongs to. Half a
    /// translation belongs to none.
    drafts: BTreeMap<i64, String>,
    pub conversation: Conversation,
    pub speakers: SpeakerTracker,
    pub language: LanguageTracker,
    pub glossary: Arc<[GlossaryEntry]>,
}

impl Book {
    pub fn line(&self, sequence: i64) -> Option<&TranscriptSegment> {
        self.lines.get(&sequence)
    }

    pub fn find(&self, id: &str) -> Option<&TranscriptSegment> {
        self.lines.values().rev().find(|l| l.id == id)
    }

    pub fn all(&self) -> Vec<TranscriptSegment> {
        self.lines.values().cloned().collect()
    }

    /// Name for the translator.
    pub fn speaker_name(&self, id: Option<&str>) -> Option<String> {
        let speaker = self.speakers.get(id?)?;
        Some(speaker.name.clone().unwrap_or_else(|| format!("Speaker {}", speaker.number)))
    }
}

/// Measured times and losses.
#[derive(Default)]
pub(crate) struct Stats {
    pub recognition: Stage,
    pub translation: Stage,
    pub voice: Stage,
    pub live_text: Stage,
    pub subtitle_delay: Stage,
    pub voice_delay: Stage,
    pub dropped_lines: u32,
    pub dropped_voices: u32,
}

/// Stops asking a provider that has refused.
#[derive(Default)]
pub(crate) struct Breaker(Mutex<Option<(Instant, AppError)>>);

impl Breaker {
    fn check(&self) -> AppResult<()> {
        let mut refusal = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match &*refusal {
            Some((at, error)) if at.elapsed() < PAUSE_AFTER_REFUSAL => Err(error.clone()),
            _ => {
                *refusal = None;
                Ok(())
            }
        }
    }

    fn observe(&self, error: &AppError) {
        if needs_user(error.code) {
            *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), error.clone()));
        }
    }
}

/// Errors that stay until the user does something.
fn needs_user(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::ProviderNotConfigured
            | ErrorCode::MissingApiKey
            | ErrorCode::InvalidApiKey
            | ErrorCode::QuotaExceeded
            | ErrorCode::UnsupportedFeature
            | ErrorCode::NotFound
            | ErrorCode::ModelNotInstalled
            | ErrorCode::ModelLoadFailed
    )
}

pub(crate) fn unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Opening a device blocks, so it happens away from the async threads.
async fn blocking<T: Send + 'static>(job: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(job).await.unwrap_or_else(|_| Err(AppError::internal("LINGUA ran into a problem.")))
}

/// Lets go of a service. Freeing a large model takes a moment, so it does not happen on an async task.
fn retire<T: Send + 'static>(service: T) -> JoinHandle<()> {
    tokio::task::spawn_blocking(move || drop(service))
}

/// The source to open. A device that also plays LINGUA's voice cannot be used, because LINGUA would
/// translate itself. The voice goes back to its chosen device as soon as it can, so this one counts too.
fn listening_source(settings: &Settings, own_device: Option<&String>) -> (CaptureSource, Option<String>) {
    let wanted = &settings.audio.source;
    if let CaptureSource::Device { device_id } = wanted
        && settings.features.voice
        && [own_device, settings.audio.output_device_id.as_ref()].contains(&Some(device_id))
    {
        let warning = "LINGUA speaks on this device. To avoid hearing itself, it listens to all applications instead.";
        return (CaptureSource::System, Some(warning.into()));
    }
    (wanted.clone(), None)
}

async fn optional<S, T, F: Future<Output = AppResult<T>>>(
    service: Option<S>,
    open: impl FnOnce(S) -> F,
) -> AppResult<Option<T>> {
    match service {
        Some(service) => open(service).await.map(Some),
        None => Ok(None),
    }
}

fn wants_translation(settings: &Settings) -> bool {
    settings.features.translated_subtitles || settings.features.voice
}

impl Session {
    /// Loads everything, opens the devices and starts to listen. The services are those of the first
    /// settings. Changes that arrive meanwhile are carried out as soon as the session runs.
    pub async fn open(
        ports: Ports,
        board: Arc<Board>,
        recordings: Arc<Recordings>,
        changes: watch::Sender<Arc<Settings>>,
        glossary: Arc<[GlossaryEntry]>,
    ) -> AppResult<Arc<Self>> {
        let settings = changes.borrow().clone();
        let services = &ports.services;
        let recognizer = services.recognizer(&settings)?;
        let detector = services.voice_detector(&settings)?;
        let judge = services.sound_judge();
        let translator = wants_translation(&settings).then(|| services.translator(&settings)).transpose()?;
        let synthesizer = settings.features.voice.then(|| services.synthesizer(&settings));
        let speech = synthesizer.as_ref().and_then(|s| s.as_ref().ok()).map(|s| s.info.clone());
        let needs_voice = settings.features.mode() == OperatingMode::VoiceDubbing;
        let identifier =
            settings.recognition.identify_speakers.then(|| services.speaker_identifier(&settings)).flatten();
        board.update(|s| {
            s.recognition = Some(recognizer.info.clone());
            s.translation = translator.as_ref().map(|t| t.info.clone());
            s.speech = speech.clone();
        });

        let name = |info: Option<&lingua_types::ActiveService>| info.map(|i| i.name.clone());
        let id = new_id();
        let record = lingua_types::Session {
            id: id.clone(),
            title: String::new(),
            source_language: settings.recognition.source_language.clone(),
            target_language: settings.translation.target_language.clone(),
            capture_label: String::new(),
            features: settings.features,
            recognition_name: name(Some(&recognizer.info)),
            translation_name: name(translator.as_ref().map(|t| &t.info)),
            speech_name: name(speech.as_ref()),
            started_at: unix_ms(),
            ended_at: None,
            duration_ms: 0,
            segment_count: 0,
            word_count: 0,
        };
        let book = Book { speakers: SpeakerTracker::new(id.clone()), glossary, ..Default::default() };
        let language = settings.recognition.source_language.clone();
        let session = Arc::new(Self {
            id,
            ports,
            board,
            recordings,
            clock: Clock::default(),
            heard: HeardQueue::default(),
            cancel: CancellationToken::new(),
            hush: CancellationToken::new(),
            stats: Mutex::default(),
            new_words: Notify::new(),
            tasks: TaskTracker::new(),
            runtime: tokio::runtime::Handle::current(),
            record: Mutex::new(record),
            settings: changes,
            renewals: watch::Sender::default(),
            book: Mutex::new(book),
            stages: RwLock::new(Stages {
                recognition: Arc::new(Recognition {
                    service: recognizer.clone(),
                    breaker: Breaker::default(),
                    language,
                }),
                identifier: identifier.clone(),
                judge: Some(judge.clone()),
                translation: Slot::Off,
                sketch: None,
                voice: Slot::Off,
            }),
            failure: watch::Sender::new(None),
            capture: Mutex::default(),
            ears: Mutex::new(None),
            speaking_until_ms: AtomicI64::new(0),
            sample_until_ms: AtomicI64::new(0),
            has_sample: AtomicBool::new(false),
        });
        // From here on, every early return has to end what was started.
        let guard = session.cancel.clone().drop_guard();

        let quick = sketch::wanted(&session, &settings);
        let (stream, (), (), (), translation, sketch, voice) = tokio::try_join!(
            session.open_capture(),
            async {
                recognizer.worker.free_others().await;
                recognizer.worker.prepare().await
            },
            async {
                if let Err(error) = judge.prepare().await {
                    tracing::error!(%error, "nobody can say whether a line is speech");
                }
                Ok(())
            },
            async {
                if let Some(identifier) = identifier
                    && let Err(error) = identifier.prepare().await
                {
                    session.board.problem("Speakers cannot be told apart", &error);
                }
                Ok(())
            },
            optional(translator, Translation::open),
            async { Ok(Sketch::open(quick).await) },
            async {
                let Some(service) = synthesizer else { return Ok(None) };
                if needs_voice {
                    return match Voice::open(&session, service?).await {
                        Err(error) if !error.is_cancelled() => Err(error),
                        // Also when the user does not want this voice any more.
                        opened => Ok(Some(opened)),
                    };
                }
                // The subtitles do not depend on it.
                let opened = async { Voice::open_in_time(&session, service?).await };
                Ok(Some(opened.await))
            },
        )?;
        {
            let mut stages = session.stages_mut();
            stages.translation = translation.map_or(Slot::Off, Slot::On);
            stages.sketch = sketch;
        }
        if let Some(voice) = voice {
            session.put_voice(voice);
        }
        let live = session.writer(recognizer.worker.listen().await?);
        guard.disarm();
        session.run(stream, detector, live, settings);
        Ok(session)
    }

    fn run(
        self: &Arc<Self>,
        stream: CaptureStream,
        detector: Box<dyn lingua_providers::VoiceDetector>,
        live: Option<Live>,
        opened_with: Arc<Settings>,
    ) {
        // Sound from before the models were ready is not part of the session.
        stream.begin();
        let info = stream.info.clone();
        let record = {
            let mut record = self.record();
            record.capture_label = info.label.clone();
            record.title = info.label.clone();
            record.started_at = unix_ms();
            record.clone()
        };
        self.ports.journal.started(&record);
        self.board.update(|s| {
            s.state = EngineState::Listening;
            s.session_id = Some(self.id.clone());
            s.started_at = Some(record.started_at);
            s.detail = None;
            s.features = record.features;
        });
        self.capture_changed(info, stream.control.clone());
        listen::spawn(self.clone(), stream, detector, live);
        self.tasks.spawn(recognize::run(self.clone()));
        self.tasks.spawn(sketch::run(self.clone()));
        self.tasks.spawn(monitor::run(self.clone()));
        self.tasks.spawn(reconfigure::run(self.clone(), opened_with));
    }

    async fn open_capture(self: &Arc<Self>) -> AppResult<CaptureStream> {
        let session = self.clone();
        blocking(move || {
            let settings = session.settings();
            let own_device = session.own_device(&settings);
            let (source, warning) = listening_source(&settings, own_device.as_ref());
            let mut stream = session.ports.sound.capture(&source)?;
            stream.info.warning = warning.or(stream.info.warning.take());
            if let CaptureSource::Device { device_id } = &source {
                stream.info.excludes_own_voice = own_device.as_ref() != Some(device_id);
            }
            Ok(stream)
        })
        .await
    }

    /// The playback device on which LINGUA is heard. The Windows default stands in for a chosen one
    /// that cannot be used. Asking Windows blocks for a moment.
    fn own_device(&self, settings: &Settings) -> Option<String> {
        let sound = &self.ports.sound;
        let is_replaced = self.voice().on().is_some_and(|voice| voice.is_replaced());
        let chosen = settings.audio.output_device_id.clone();
        chosen.filter(|id| !is_replaced && sound.is_connected(id)).or_else(|| sound.default_playback())
    }

    /// A new capture was opened, or the open one hears something else.
    fn capture_changed(&self, info: CaptureInfo, control: Arc<CaptureControl>) {
        self.capture().follow(control);
        self.board.update(|s| s.capture = Some(info));
        if let Slot::On(voice) = self.voice() {
            voice.capture_changed();
        }
    }

    pub fn capture_control(&self) -> Option<Arc<CaptureControl>> {
        self.capture().control.clone()
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.settings.borrow().clone()
    }

    /// Takes effect right away, or as soon as new services are ready. A voice that the user does not want
    /// any more never waits for that.
    pub fn apply(&self, settings: Settings) {
        self.settings.send_if_modified(|current| {
            let changed = **current != settings;
            if changed {
                *current = Arc::new(settings);
            }
            changed
        });
        let settings = self.settings();
        self.board.update(|s| s.features = settings.features);
        let mut stages = self.stages_mut();
        if let Slot::On(voice) = &stages.voice
            && !voice::is_wanted(&voice.service.info, &settings)
        {
            voice.silence();
            stages.voice = Slot::Off;
            self.board.update(|s| s.speech = None);
        }
    }

    /// Lets the voice speak that was opened. When there is none, the user learns why.
    fn put_voice(&self, opened: AppResult<Arc<Voice>>) {
        let mut stages = self.stages_mut();
        // Not before the lock, or a change in between would find no voice to silence.
        let settings = self.settings();
        match opened {
            Ok(voice) if voice::is_wanted(&voice.service.info, &settings) => {
                stages.voice = Slot::On(voice.clone());
                self.board.update(|s| s.speech = Some(voice.service.info.clone()));
                drop(stages);
                let mut book = self.book();
                if voice.cast(&mut book.speakers, &settings) {
                    self.publish_speakers(&book);
                }
            }
            // The user has changed their mind while it was loading.
            Ok(voice) => {
                voice.silence();
                self.board.update(|s| s.speech = None);
            }
            Err(error) => {
                self.board.update(|s| s.speech = None);
                // The settings for which it was given up also say who speaks instead.
                if settings.features.voice && !error.is_cancelled() {
                    self.board.problem("The voice is not available", &error);
                    stages.voice = Slot::Broken(error);
                }
            }
        }
    }

    /// Who writes along. The lines do not need a draft, so when there is none, the user only learns why.
    fn writer(&self, listening: Listening) -> Option<Live> {
        match listening {
            Listening::WholeLines => None,
            Listening::Live(live) => Some(live),
            Listening::WithoutDraft(error) => {
                self.board.problem_once("Live text comes later than usual", &error);
                None
            }
        }
    }

    /// Completes when the user has forbidden online services.
    async fn forbidden(&self) {
        let _ = self.settings.subscribe().wait_for(|s| s.privacy.local_only).await;
    }

    pub fn renew(&self, renewal: Renewal) {
        self.renewals.send_modify(|all| all.push(renewal));
    }

    pub fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn stats(&self) -> MutexGuard<'_, Stats> {
        self.stats.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn capture(&self) -> MutexGuard<'_, monitor::Capture> {
        self.capture.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn record(&self) -> MutexGuard<'_, lingua_types::Session> {
        self.record.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stages_mut(&self) -> std::sync::RwLockWriteGuard<'_, Stages> {
        self.stages.write().unwrap_or_else(|e| e.into_inner())
    }

    fn stages(&self) -> std::sync::RwLockReadGuard<'_, Stages> {
        self.stages.read().unwrap_or_else(|e| e.into_inner())
    }

    fn recognition(&self) -> Arc<Recognition> {
        self.stages().recognition.clone()
    }

    fn identifier(&self) -> Option<Arc<dyn SpeakerIdentifier>> {
        self.stages().identifier.clone()
    }

    fn judge(&self) -> Option<Arc<dyn SoundJudge>> {
        self.stages().judge.clone()
    }

    pub fn translation(&self) -> Slot<Translation> {
        self.stages().translation.clone()
    }

    fn sketch(&self) -> Option<Arc<Sketch>> {
        self.stages().sketch.clone()
    }

    pub fn voice(&self) -> Slot<Voice> {
        self.stages().voice.clone()
    }

    /// Adds a line with a new number.
    fn add(&self, book: &mut Book, sequence: i64, fill: impl FnOnce(&mut TranscriptSegment)) -> TranscriptSegment {
        let now = unix_ms();
        let mut line = TranscriptSegment {
            id: new_id(),
            session_id: self.id.clone(),
            sequence,
            revision: 0,
            start_ms: 0,
            end_ms: 0,
            original_text: String::new(),
            translated_text: None,
            source_language: None,
            target_language: self.settings().translation.target_language.clone(),
            speaker_id: None,
            transcription_status: TranscriptionStatus::Partial,
            translation_status: TranslationStatus::Pending,
            voice_status: VoiceStatus::Off,
            words: vec![],
            error: None,
            latency: SegmentLatency::default(),
            created_at: now,
            updated_at: now,
        };
        fill(&mut line);
        self.publish(&line);
        book.lines.insert(sequence, line.clone());
        if book.lines.len() > MAX_LINES {
            book.lines.pop_first();
        }
        line
    }

    /// Changes a line. `None` when the line does not exist any more.
    pub fn change(&self, sequence: i64, edit: impl FnOnce(&mut TranscriptSegment)) -> Option<TranscriptSegment> {
        let mut book = self.book();
        self.change_in(&mut book, sequence, edit)
    }

    fn change_in(
        &self,
        book: &mut Book,
        sequence: i64,
        edit: impl FnOnce(&mut TranscriptSegment),
    ) -> Option<TranscriptSegment> {
        let line = book.lines.get_mut(&sequence)?;
        let before = line.clone();
        edit(line);
        if *line != before {
            self.recordings.line_changed(&before, line);
            line.revision += 1;
            line.updated_at = unix_ms();
            self.publish(line);
        }
        Some(line.clone())
    }

    /// Gives a line other words. A translation that is visible belongs to the words before.
    fn reword(
        &self,
        book: &mut Book,
        sequence: i64,
        edit: impl FnOnce(&mut TranscriptSegment),
    ) -> Option<TranscriptSegment> {
        let before = book.line(sequence)?;
        let words = before.translated_text.is_some().then(|| before.original_text.clone());
        let line = self.change_in(book, sequence, edit)?;
        if let Some(words) = words.filter(|words| *words != line.original_text) {
            book.drafts.entry(sequence).or_insert(words);
        }
        if !line.translation_status.is_open() {
            book.drafts.remove(&sequence);
        }
        Some(line)
    }

    /// Always called with the book locked, so receivers see the changes in order.
    fn publish(&self, line: &TranscriptSegment) {
        if line.transcription_status != TranscriptionStatus::Partial {
            self.ports.journal.segment(line);
        }
        self.ports.events.event(AppEvent::Segment { segment: line.clone() });
        self.new_words.notify_one();
    }

    /// Removes a line that turned out to be nothing. Finished lines stay.
    fn remove_partial(&self, sequence: i64) {
        let mut book = self.book();
        if book.line(sequence).is_some_and(|l| l.transcription_status == TranscriptionStatus::Partial)
            && let Some(line) = book.lines.remove(&sequence)
        {
            book.drafts.remove(&sequence);
            self.ports.events.event(AppEvent::SegmentRemoved { segment_id: line.id });
        }
    }

    /// Reports and stores the speakers after a change.
    pub fn publish_speakers(&self, book: &Book) -> Vec<SpeakerProfile> {
        let speakers = book.speakers.profiles();
        speakers.iter().for_each(|s| self.ports.journal.speaker(s));
        self.ports.events.event(AppEvent::Speakers { speakers: speakers.clone() });
        if let Slot::On(voice) = self.voice() {
            voice.voices_changed();
        }
        speakers
    }

    fn tell_ears(&self, command: listen::Command) {
        if let Some(ears) = &*self.ears.lock().unwrap_or_else(|e| e.into_inner()) {
            let _ = ears.send(command);
        }
    }

    /// Ends the session with an error. The engine cleans up.
    pub fn fail(&self, error: AppError) {
        self.failure.send_if_modified(|failure| {
            let first = failure.is_none();
            if first {
                *failure = Some(error);
            }
            first
        });
    }

    /// Waits until the session cannot go on.
    pub async fn failed(&self) -> AppError {
        let mut failure = self.failure.subscribe();
        match failure.wait_for(Option::is_some).await {
            Ok(error) => error.clone().unwrap_or_else(AppError::cancelled),
            Err(_) => AppError::cancelled(),
        }
    }

    /// Passes something that was heard on to the recognition.
    fn hand_over(&self, heard: Heard) {
        let lost = self.heard.push(heard);
        self.overloaded(lost.len());
    }

    /// Lines were given up, because the computer or the provider was too slow.
    fn overloaded(&self, lost: usize) {
        if lost == 0 {
            return;
        }
        self.stats().dropped_lines += lost as u32;
        let error = AppError::new(ErrorCode::Timeout, "Some lines were skipped.").with_hint(LESS_WORK);
        self.board.problem("LINGUA cannot keep up", &error);
    }

    /// Runs a request. While the provider cannot be reached it is repeated for as
    /// long as the result would still be useful. An online service gets nothing any more from the moment on
    /// in which the user forbids it, and what is on its way is given up.
    async fn patiently<T, F>(
        &self,
        breaker: &Breaker,
        is_local: bool,
        line_end_ms: i64,
        mut request: impl FnMut() -> F,
    ) -> AppResult<T>
    where
        F: Future<Output = AppResult<T>>,
    {
        breaker.check()?;
        let work = async {
            loop {
                match request().await {
                    Err(error)
                        if error.code == ErrorCode::Offline && self.clock.now_ms() - line_end_ms < PATIENCE_MS =>
                    {
                        // A server on this computer that does not answer says nothing about the internet.
                        if !is_local {
                            self.board.update(|s| s.offline = true);
                        }
                        tokio::select! {
                            _ = self.cancel.cancelled() => return Err(AppError::cancelled()),
                            _ = tokio::time::sleep(RETRY) => {}
                        }
                    }
                    Err(error) => {
                        breaker.observe(&error);
                        return Err(error);
                    }
                    Ok(value) => {
                        if !is_local {
                            self.board.update(|s| s.offline = false);
                        }
                        return Ok(value);
                    }
                }
            }
        };
        tokio::select! {
            biased;
            // This must not end the session like a wrong key does. A service on this computer may be loading.
            () = self.forbidden(), if !is_local => {
                Err(AppError::new(ErrorCode::ProviderFailed, "Online services are switched off.")
                    .with_hint("Choose a service on this computer, or allow online services in Settings, under Privacy."))
            }
            result = work => result,
        }
    }

    /// The voice of LINGUA begins to sound, or it ends.
    fn speaking(&self, on: bool) {
        self.sounds(&self.speaking_until_ms, on);
    }

    /// How far the voice sample is that the user listens to.
    pub fn sample(&self, state: PreviewState) {
        self.has_sample.store(state != PreviewState::Stopped, Ordering::Relaxed);
        self.sounds(&self.sample_until_ms, state == PreviewState::Playing);
    }

    /// True as long as the live voice has to wait for a voice sample.
    fn has_sample(&self) -> bool {
        self.has_sample.load(Ordering::Relaxed)
    }

    fn sounds(&self, until_ms: &AtomicI64, on: bool) {
        if on {
            until_ms.store(i64::MAX, Ordering::Relaxed);
        } else {
            until_ms.fetch_min(self.clock.now_ms() + ECHO_MS, Ordering::Relaxed);
        }
    }

    /// True while LINGUA hears what it plays, for example because a microphone hears the
    /// loudspeakers. That is not dialogue.
    fn hears_itself(&self) -> bool {
        let [voice, sample] = [&self.speaking_until_ms, &self.sample_until_ms].map(|ms| ms.load(Ordering::Relaxed));
        self.clock.now_ms() < voice.max(sample)
            && self.board.status().capture.is_some_and(|capture| !capture.excludes_own_voice)
    }

    /// Ends the session. The voice stops at once. Lines that were already heard
    /// get `patience` to be finished as text.
    pub async fn close(&self, patience: Duration) -> lingua_types::Session {
        self.hush.cancel();
        if let Some(control) = self.capture_control() {
            control.stop();
        }
        if let Some(voice) = self.voice().on() {
            voice.silence();
        }
        self.tasks.close();
        if tokio::time::timeout(patience, self.tasks.wait()).await.is_err() {
            self.cancel.cancel();
            // Everything reacts to the token. The limit is for a provider that does not.
            let _ = tokio::time::timeout(Duration::from_secs(3), self.tasks.wait()).await;
        }
        self.cancel.cancel();
        self.settle();
        self.let_go();
        let record = {
            let book = self.book();
            let spoken = |l: &&TranscriptSegment| !l.original_text.is_empty();
            let words = |t: &str| t.split_whitespace().count() as u32;
            let settings = self.settings();
            let mut record = self.record();
            record.source_language = settings.recognition.source_language.clone();
            record.target_language = settings.translation.target_language.clone();
            record.features = settings.features;
            record.ended_at = Some(unix_ms());
            record.duration_ms = self.clock.now_ms();
            record.segment_count = book.lines.values().filter(spoken).count() as u32;
            record.word_count = book.lines.values().map(|l| words(&l.original_text)).sum();
            record.clone()
        };
        self.ports.journal.finished(&record);
        record
    }

    /// No line may look as if somebody still worked on it.
    fn settle(&self) {
        let open: Vec<i64> = self.book().lines.keys().copied().collect();
        for sequence in open {
            self.remove_partial(sequence);
            translate::give_up(self, sequence, "LINGUA was stopped before this line was translated.");
            self.change(sequence, |l| {
                if matches!(
                    l.voice_status,
                    VoiceStatus::Pending | VoiceStatus::Generating | VoiceStatus::Ready | VoiceStatus::Playing
                ) {
                    l.voice_status = VoiceStatus::Skipped;
                }
            });
        }
    }

    /// The lines stay after the end, but the services that have worked on them must not stay in memory for that.
    fn let_go(&self) {
        let mut stages = self.stages_mut();
        let service = Service { worker: Arc::new(Nobody) as _, info: stages.recognition.service.info.clone() };
        let nobody = Stages {
            recognition: Arc::new(Recognition { service, breaker: Breaker::default(), language: None }),
            identifier: None,
            judge: None,
            translation: Slot::Off,
            sketch: None,
            voice: Slot::Off,
        };
        retire(std::mem::replace(&mut *stages, nobody));
    }
}
