//! The whole application without a window: real database, real pipeline, a server that
//! answers like the ones with the OpenAI interface, and a sound card that only exists here.

use lingua_app::{App, Paths, Surroundings, Windows};
use lingua_audio::capture::{CaptureControl, CaptureStream};
use lingua_audio::dsp::{SPEECH_RATE, resample::resample, wav};
use lingua_audio::playback::{PlayerEvent, VoiceLine};
use lingua_audio::volume::VolumeTarget;
use lingua_engine::ports::{OriginalSound, Sound, VoiceOutput};
use lingua_store::{KeyStore, MemoryKeyStore, Store};
use lingua_types::{
    AppError, AppEvent, AppResult, AudioLevels, CaptureInfo, CaptureSource, Connection, ConnectionInput,
    ConnectionStatus, EngineState, ErrorCode, ExportContent, ExportFormat, ExportOptions, LOCAL_CONNECTION_ID,
    OutputFeatures, PreviewState, ProviderKind, SegmentPatch, ServiceChoice, ServiceModels, Session, SessionQuery,
    SpeakerPatch, TranscriptSegment, TranscriptionStatus, TranslationStatus, VoiceRef, VoiceStatus,
};
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk-only-for-this-test-1234567890";

#[derive(Default)]
struct Screen(Mutex<Vec<AppEvent>>);

impl Windows for Screen {
    fn event(&self, event: AppEvent) {
        self.0.lock().unwrap().push(event);
    }
    fn levels(&self, _: AudioLevels) {}
}

/// Hears a recording, and then silence.
#[derive(Default)]
struct SoundCard {
    recording: Arc<[f32]>,
    played: Arc<AtomicUsize>,
    /// The chosen device for the voice is not there, so another one plays.
    no_headset: AtomicBool,
    /// The device for the voice disappears while it plays.
    breaks: AtomicBool,
}

impl Sound for SoundCard {
    fn capture(&self, source: &CaptureSource) -> AppResult<CaptureStream> {
        let info =
            CaptureInfo { source: source.clone(), label: "Test".into(), excludes_own_voice: true, warning: None };
        let recording = self.recording.clone();
        CaptureStream::spawn(move |mut out, control, ready| {
            ready.send(Ok(info));
            // What is heard before the session has started does not count.
            std::thread::sleep(Duration::from_millis(500));
            let mut packets = recording.chunks(160);
            while !control.is_stopped() {
                out.audio(packets.next().unwrap_or(&[0.0; 160]).to_vec());
                std::thread::sleep(Duration::from_millis(5));
            }
        })
    }

    fn default_playback(&self) -> Option<String> {
        None
    }

    fn is_connected(&self, _: &str) -> bool {
        false
    }

    fn open_voice(
        &self,
        _: Option<String>,
        mut on_event: Box<dyn FnMut(PlayerEvent) + Send>,
    ) -> AppResult<Box<dyn VoiceOutput>> {
        if self.no_headset.load(Ordering::Relaxed) {
            on_event(PlayerEvent::DeviceProblem(AppError::new(ErrorCode::NoAudioDevice, "No headset.")));
        }
        let breaks = self.breaks.load(Ordering::Relaxed);
        Ok(Box::new(Loudspeaker { on_event: Arc::new(Mutex::new(on_event)), played: self.played.clone(), breaks }))
    }

    fn original(&self, _: VolumeTarget, _: Arc<CaptureControl>) -> Box<dyn OriginalSound> {
        Box::new(NoVolume)
    }
}

type OnEvent = Arc<Mutex<Box<dyn FnMut(PlayerEvent) + Send>>>;

struct Loudspeaker {
    on_event: OnEvent,
    played: Arc<AtomicUsize>,
    breaks: bool,
}

impl VoiceOutput for Loudspeaker {
    fn play(&self, line: VoiceLine) {
        let (on_event, played, breaks) = (self.on_event.clone(), self.played.clone(), self.breaks);
        std::thread::spawn(move || {
            let tell = |event| on_event.lock().unwrap()(event);
            tell(PlayerEvent::Started { id: line.id });
            played.fetch_add(line.audio.iter().map(|chunk| chunk.len()).sum(), Ordering::Relaxed);
            if breaks {
                tell(PlayerEvent::DeviceProblem(AppError::new(ErrorCode::AudioDeviceLost, "It is gone.")));
            }
            tell(PlayerEvent::Finished { id: line.id, completed: !breaks });
        });
    }
    fn set_speed(&self, _: f32) {}
    fn stop(&self) {}
    fn set_device(&self, _: Option<String>) {}
}

struct NoVolume;

impl OriginalSound for NoVolume {
    fn set_level(&self, _: f32) {}
}

/// A computer on which LINGUA can be opened again and again.
struct Computer {
    folder: PathBuf,
    keys: Arc<MemoryKeyStore>,
    screen: Arc<Screen>,
    sound: Arc<SoundCard>,
}

impl Computer {
    fn new(recording: Vec<f32>) -> Self {
        Self {
            folder: std::env::temp_dir().join(format!("lingua-test-{}", uuid::Uuid::now_v7())),
            keys: Arc::default(),
            screen: Arc::default(),
            sound: Arc::new(SoundCard { recording: recording.into(), ..Default::default() }),
        }
    }

    fn open(&self) -> App {
        App::open(Surroundings {
            paths: Paths { data: self.folder.join("data"), local: self.folder.join("local") },
            keys: self.keys.clone(),
            sound: self.sound.clone(),
            windows: self.screen.clone(),
        })
        .unwrap()
    }

    /// True when a file of LINGUA contains the text.
    fn stores(&self, text: &str) -> bool {
        // SQLite removes its journal when the database is closed. A file that disappears meanwhile
        // may have moved into one that was read before, so everything is read again.
        (0..50).find_map(|_| self.search(text).ok()).expect("the files never came to rest")
    }

    fn search(&self, text: &str) -> std::io::Result<bool> {
        fn read(folder: &Path, contents: &mut Vec<(PathBuf, Vec<u8>)>) -> std::io::Result<()> {
            for entry in std::fs::read_dir(folder)? {
                let path = entry?.path();
                if path.is_dir() {
                    read(&path, contents)?;
                } else {
                    let content = std::fs::read(&path)?;
                    contents.push((path, content));
                }
            }
            Ok(())
        }
        let mut contents = vec![];
        read(&self.folder, &mut contents)?;
        assert!(contents.iter().any(|(path, _)| path.ends_with("lingua.db")), "the database is somewhere else");
        Ok(contents.iter().any(|(_, bytes)| bytes.windows(text.len()).any(|w| w == text.as_bytes())))
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn eventually(what: &str, is_true: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_true() {
        assert!(started.elapsed() < Duration::from_secs(40), "still waiting for: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn server_at(address: &str, key: Option<&str>) -> ConnectionInput {
    ConnectionInput {
        id: None,
        kind: ProviderKind::OpenAiCompatible,
        name: "My server".into(),
        endpoint: Some(format!("{address}/v1")),
        region: None,
        timeout_ms: 5_000,
        max_retries: 0,
        models: ServiceModels {
            recognition: Some("whisper".into()),
            translation: Some("llama".into()),
            speech: Some("kokoro".into()),
        },
        api_key: key.map(Into::into),
    }
}

async fn answer(server: &MockServer, verb: &str, at: &str, response: ResponseTemplate) {
    Mock::given(method(verb)).and(path(at)).respond_with(response).mount(server).await;
}

async fn a_server() -> MockServer {
    let server = MockServer::start().await;
    let json = |text: &str| ResponseTemplate::new(200).set_body_raw(text.as_bytes().to_vec(), "application/json");
    answer(&server, "GET", "/v1/models", json(r#"{"object":"list","data":[{"id":"llama"}]}"#)).await;
    answer(&server, "POST", "/v1/audio/transcriptions", json(r#"{"text":"The ship is late.","language":"english"}"#))
        .await;
    let translation =
        r#"{"choices":[{"message":{"role":"assistant","content":"Tàu đến muộn."},"finish_reason":"stop"}]}"#;
    answer(&server, "POST", "/v1/chat/completions", json(translation)).await;
    let sound = ResponseTemplate::new(200).set_body_raw([0u8, 64].repeat(12_000), "audio/pcm");
    answer(&server, "POST", "/v1/audio/speech", sound).await;
    server
}

/// Waits until the server has been asked for something.
async fn was_asked(server: &MockServer, at: &str) {
    while !server.received_requests().await.unwrap().iter().any(|r| r.url.path() == at) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_and_accounts_are_there_again_after_a_restart() {
    let (computer, server) = (Computer::new(vec![]), a_server().await);
    let app = computer.open();
    let first = app.bootstrap();
    assert_eq!(first.status.state, EngineState::Idle);
    assert!(first.connections.iter().any(|c| c.id == LOCAL_CONNECTION_ID));

    let connection = app.save_connection(server_at(&server.uri(), Some(KEY))).await.unwrap();
    app.change_settings(|s| {
        s.translation.target_language = "ja".into();
        s.translation.service.connection_id = connection.id.clone();
        s.subtitles.font_size = 41;
    })
    .await
    .unwrap();
    app.close().await;
    drop(app);

    let app = computer.open();
    let again = app.bootstrap();
    assert_eq!((again.settings.translation.target_language.as_str(), again.settings.subtitles.font_size), ("ja", 41));
    let stored: &Connection = again.connections.iter().find(|c| c.id == connection.id).unwrap();
    assert!(stored.has_key);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_reaches_the_key_store_and_nothing_else() {
    let (computer, server) = (Computer::new(vec![]), a_server().await);
    let app = computer.open();
    let connection = app.save_connection(server_at(&server.uri(), Some(KEY))).await.unwrap();
    assert_eq!(computer.keys.get(&connection.id).unwrap().unwrap().expose(), KEY);

    // The windows show the result of the test that runs in the background.
    let status = |app: &App| app.bootstrap().connections.into_iter().find(|c| c.id == connection.id).unwrap().status;
    eventually("the connection is tested", || status(&app) == ConnectionStatus::Ready).await;
    let requests = server.received_requests().await.unwrap();
    let sent = requests[0].headers.get("authorization").unwrap().to_str().unwrap();
    assert_eq!(sent, format!("Bearer {KEY}"));

    app.close().await;
    assert!(!format!("{:?}", app.bootstrap()).contains(KEY));
    assert!(!format!("{:?}", computer.screen.0.lock().unwrap()).contains(KEY));
    assert!(!computer.stores(KEY));

    app.delete_connection(connection.id.clone()).await.unwrap();
    assert!(computer.keys.get(&connection.id).unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_reason_of_a_refusal_is_there_again_after_a_restart() {
    let (computer, server) = (Computer::new(vec![]), MockServer::start().await);
    // Some providers repeat the key.
    let abroad = format!(r#"{{"error":{{"message":"Country not supported. Your key: {KEY}"}}}}"#);
    answer(&server, "GET", "/v1/models", ResponseTemplate::new(403).set_body_string(abroad)).await;
    let app = computer.open();
    let id = app.save_connection(server_at(&server.uri(), Some(KEY))).await.unwrap().id;
    let state = |app: &App| app.bootstrap().connections.into_iter().find(|c| c.id == id).unwrap();
    eventually("the connection is tested", || state(&app).status == ConnectionStatus::Failed).await;
    app.close().await;
    drop(app);

    let app = computer.open();
    let said = state(&app).status_message.unwrap();
    assert!(said.starts_with("My server refused access. Country not supported."), "{said}");
    app.close().await;
    assert!(!computer.stores(KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_test_says_what_is_wrong_with_a_connection() {
    let (computer, server) = (Computer::new(vec![]), MockServer::start().await);
    let app = computer.open();
    answer(&server, "GET", "/v1/models", ResponseTemplate::new(401).set_body_string("{}")).await;
    let test = app.test_connection(server_at(&server.uri(), Some(KEY))).await.unwrap();
    assert!(!test.ok);
    assert_eq!(test.error.unwrap().code, ErrorCode::InvalidApiKey);
    // Ollama answers other computers like this. A key would not help.
    let ollama = MockServer::start().await;
    answer(&ollama, "GET", "/v1/models", ResponseTemplate::new(403)).await;
    let error = app.test_connection(server_at(&ollama.uri(), None)).await.unwrap().error.unwrap();
    assert_eq!(error.message, "My server refused access.");
    // Nothing was saved, because this was only a test.
    assert!(app.bootstrap().connections.iter().all(|c| c.kind != ProviderKind::OpenAiCompatible));
    app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stored_key_never_goes_to_another_address() {
    let (computer, first, second) = (Computer::new(vec![]), a_server().await, MockServer::start().await);
    answer(&second, "GET", "/v1/models", ResponseTemplate::new(401)).await;
    let app = computer.open();
    let saved = app.save_connection(server_at(&first.uri(), Some(KEY))).await.unwrap();
    let moved = || ConnectionInput { id: Some(saved.id.clone()), ..server_at(&second.uri(), None) };

    let error = app.test_connection(moved()).await.unwrap().error.unwrap();
    assert_eq!(error.code, ErrorCode::MissingApiKey, "the user learns that this address needs a key");
    assert!(computer.keys.get(&saved.id).unwrap().is_some(), "a test changes nothing");

    let now = app.save_connection(moved()).await.unwrap();
    assert!(!now.has_key && now.status_message.unwrap().contains("The stored key was removed"));
    assert!(computer.keys.get(&saved.id).unwrap().is_none());
    let status = || app.bootstrap().connections.into_iter().find(|c| c.id == saved.id).unwrap().status;
    eventually("the new address is tested", || status() == ConnectionStatus::NeedsSetup).await;
    app.close().await;
    let requests = second.received_requests().await.unwrap();
    assert!(requests.len() >= 2 && requests.iter().all(|r| !r.headers.contains_key("authorization")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_stays_until_the_user_takes_it_away() {
    let (computer, server) = (Computer::new(vec![]), a_server().await);
    let app = computer.open();
    let saved = app.save_connection(server_at(&server.uri(), Some(KEY))).await.unwrap();
    let change = |key: Option<&str>| ConnectionInput { id: Some(saved.id.clone()), ..server_at(&server.uri(), key) };

    let renamed = ConnectionInput { name: "My other server".into(), ..change(None) };
    assert!(app.save_connection(renamed).await.unwrap().has_key);
    assert_eq!(computer.keys.get(&saved.id).unwrap().unwrap().expose(), KEY);
    assert!(!app.save_connection(change(Some(""))).await.unwrap().has_key);
    assert!(computer.keys.get(&saved.id).unwrap().is_none());
    app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_without_models_says_what_is_missing() {
    let computer = Computer::new(vec![]);
    let app = computer.open();
    let setup = app.setup_status().await;
    assert!(!setup.recognition.ready && !setup.recognition.missing_models.is_empty());
    let error = app.start_session().await.unwrap_err();
    assert_eq!(error.code, ErrorCode::ModelNotInstalled);
    assert_eq!(app.status().state, EngineState::Failed);
    app.close().await;
}

/// Puts a translated line of an earlier session into the history.
fn remember_a_line(computer: &Computer) {
    let store = Store::open(&computer.folder.join("data").join("lingua.db")).unwrap().store;
    let session = Session {
        id: "session".into(),
        title: "Film".into(),
        source_language: None,
        target_language: "vi".into(),
        capture_label: "Film".into(),
        features: OutputFeatures::default(),
        recognition_name: None,
        translation_name: None,
        speech_name: None,
        started_at: 1,
        ended_at: Some(2),
        duration_ms: 1_000,
        segment_count: 1,
        word_count: 4,
    };
    store.save_session(&session).unwrap();
    let line = TranscriptSegment {
        id: "line".into(),
        session_id: "session".into(),
        sequence: 1,
        revision: 1,
        start_ms: 0,
        end_ms: 1_000,
        original_text: "The ship is late.".into(),
        translated_text: Some("Tàu đến muộn.".into()),
        source_language: Some("en".into()),
        target_language: "vi".into(),
        speaker_id: None,
        transcription_status: TranscriptionStatus::Final,
        translation_status: TranslationStatus::Done,
        voice_status: VoiceStatus::Off,
        words: vec![],
        error: None,
        latency: Default::default(),
        created_at: 1,
        updated_at: 1,
    };
    store.save_segment(&line).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_is_given_to_somebody_else_is_heard_with_another_voice() {
    let (computer, server) = (Computer::new(vec![]), a_server().await);
    remember_a_line(&computer);
    let app = computer.open();
    use_server(&app, &server, true).await;
    let play = async |times: usize| {
        app.speak_segment("line".into(), false).await.unwrap();
        let is_end = |e: &&AppEvent| matches!(e, AppEvent::VoicePreview { state: PreviewState::Stopped, .. });
        eventually("the voice ends", || computer.screen.0.lock().unwrap().iter().filter(is_end).count() == times).await;
        let requests = server.received_requests().await.unwrap();
        let ordered = |voice: &str| {
            let has_voice = |r: &&wiremock::Request| String::from_utf8_lossy(&r.body).contains(voice);
            requests.iter().filter(|r| r.url.path() == "/v1/audio/speech").filter(has_voice).count()
        };
        (ordered("af_heart"), ordered("am_adam"))
    };
    assert_eq!(play(1).await, (1, 0));
    assert_eq!(play(2).await, (1, 0), "what was heard before is played again");

    let voice =
        VoiceRef { connection_id: app.bootstrap().settings.dubbing.service.connection_id, voice_id: "am_adam".into() };
    let speaker_id = app.add_speaker("session".into(), "Tom".into()).await.unwrap().id;
    let patch = SpeakerPatch { voice: Some(voice), ..Default::default() };
    app.update_speaker(speaker_id.clone(), patch).await.unwrap();
    let patch = SegmentPatch { speaker_id: Some(speaker_id), ..Default::default() };
    app.update_segment("line".into(), patch).await.unwrap();
    assert_eq!(play(3).await, (1, 1));

    // The model of this voice was deleted.
    let gone = VoiceRef { connection_id: LOCAL_CONNECTION_ID.into(), voice_id: "piper-vi-vais1000/vais1000".into() };
    let speaker_id = app.get_session("session".into()).await.unwrap().speakers[0].id.clone();
    app.update_speaker(speaker_id, SpeakerPatch { voice: Some(gone), ..Default::default() }).await.unwrap();
    assert_eq!(play(4).await, (2, 1), "the voice that the user has chosen for the language steps in");
    app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_is_corrected_while_its_voice_is_made_does_not_keep_the_old_words() {
    let (computer, server) = (Computer::new(vec![]), MockServer::start().await);
    let sound = ResponseTemplate::new(200).set_body_raw([0u8, 64].repeat(12_000), "audio/pcm");
    answer(&server, "POST", "/v1/audio/speech", sound.set_delay(Duration::from_millis(500))).await;
    remember_a_line(&computer);
    let app = computer.open();
    use_server(&app, &server, true).await;
    let ordered = async |words: &str| {
        let requests = server.received_requests().await.unwrap();
        let of_line = requests.iter().filter(|r| r.url.path() == "/v1/audio/speech");
        of_line.filter(|r| String::from_utf8_lossy(&r.body).contains(words)).count()
    };
    let play = |app: App| tokio::spawn(async move { app.speak_segment("line".into(), false).await });

    let first = play(app.clone());
    while ordered("Tàu đến muộn.").await == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let patch = SegmentPatch { translated_text: Some("Con tàu đến trễ.".into()), ..Default::default() };
    app.update_segment("line".into(), patch).await.unwrap();
    first.await.unwrap().unwrap();
    let is_end = |e: &AppEvent| matches!(e, AppEvent::VoicePreview { state: PreviewState::Stopped, .. });
    eventually("the voice ends", || computer.screen.0.lock().unwrap().iter().any(is_end)).await;

    play(app.clone()).await.unwrap().unwrap();
    assert_eq!((ordered("Tàu đến muộn.").await, ordered("Con tàu đến trễ.").await), (1, 1));
    app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_on_this_computer_goes_on_when_online_services_are_forbidden() {
    let (computer, server) = (Computer::new(vec![]), MockServer::start().await);
    let json = r#"{"choices":[{"message":{"role":"assistant","content":"Con tàu đến trễ."},"finish_reason":"stop"}]}"#;
    let translation = ResponseTemplate::new(200).set_body_raw(json.as_bytes().to_vec(), "application/json");
    answer(&server, "POST", "/v1/chat/completions", translation.set_delay(Duration::from_millis(500))).await;
    remember_a_line(&computer);
    let app = computer.open();
    use_server(&app, &server, true).await;
    let asker = app.clone();
    let line = tokio::spawn(async move { asker.retranslate_segment("line".into()).await });
    was_asked(&server, "/v1/chat/completions").await;
    app.change_settings(|s| s.privacy.local_only = true).await.unwrap();
    assert_eq!(line.await.unwrap().unwrap().translated_text.as_deref(), Some("Con tàu đến trễ."));
    app.close().await;
}

/// Somebody who really speaks, because the voice detector is the real one.
fn speech() -> Option<Vec<f32>> {
    let models = PathBuf::from(std::env::var_os("LINGUA_TEST_MODELS")?);
    let file = models.join("cohere-transcribe-2-nano/test_wavs/en_us-1671__row_000110.wav");
    let (samples, rate) = wav::decode(&std::fs::read(file).unwrap()).unwrap();
    Some(resample(&samples, rate, SPEECH_RATE))
}

async fn use_server(app: &App, server: &MockServer, history: bool) {
    let connection = app.save_connection(server_at(&server.uri(), None)).await.unwrap();
    let service = |model: &str| ServiceChoice { connection_id: connection.id.clone(), model: Some(model.into()) };
    app.change_settings(|s| {
        s.recognition.service = service("whisper");
        s.translation.service = service("llama");
        s.dubbing.service = service("kokoro");
        let voice = VoiceRef { connection_id: connection.id.clone(), voice_id: "af_heart".into() };
        s.dubbing.voices.insert("vi".into(), voice);
        s.translation.target_language = "vi".into();
        s.recognition.identify_speakers = false;
        s.features.voice = true;
        s.privacy.save_history = history;
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sample_only_complains_about_the_device_when_it_was_cut_off() {
    let (computer, server) = (Computer::new(vec![]), a_server().await);
    let app = computer.open();
    use_server(&app, &server, false).await;
    let voice = app.bootstrap().settings.dubbing.voices["vi"].clone();
    computer.sound.no_headset.store(true, Ordering::Relaxed);
    for (breaks, expected) in [(false, None), (true, Some("It is gone."))] {
        computer.sound.breaks.store(breaks, Ordering::Relaxed);
        computer.screen.0.lock().unwrap().clear();
        app.preview_voice(voice.clone(), "vi".into(), None).await.unwrap();
        let is_over = |e: &AppEvent| matches!(e, AppEvent::VoicePreview { state: PreviewState::Stopped, .. });
        eventually("the sample is over", || computer.screen.0.lock().unwrap().iter().any(is_over)).await;
        // A complaint would come right after that.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let events = computer.screen.0.lock().unwrap();
        let complaint = events.iter().find_map(|e| match e {
            AppEvent::Notice { notice } => notice.message.as_deref(),
            _ => None,
        });
        assert_eq!(complaint, expected);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_cannot_be_deleted_while_a_session_works_with_it() {
    let (computer, server) = (Computer::new(vec![]), a_server().await);
    let app = computer.open();
    use_server(&app, &server, false).await;
    let before = app.settings();
    let id = before.recognition.service.connection_id.clone();
    app.start_session().await.unwrap();
    assert_eq!(app.delete_connection(id.clone()).await.unwrap_err().message, "My server is in use.");
    assert_eq!(app.settings(), before);

    app.stop_session().await;
    app.delete_connection(id).await.unwrap();
    assert_eq!(app.settings().recognition.service.connection_id, LOCAL_CONNECTION_ID);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_model_is_chosen_nowhere() {
    let computer = Computer::new(vec![]);
    let app = computer.open();
    let local = |app: &App| app.bootstrap().connections.into_iter().find(|c| c.id == LOCAL_CONNECTION_ID).unwrap();
    let before = local(&app);
    let (whisper, hunyuan) = (Some("whisper-small".to_owned()), Some("hy-mt3-1.8b".to_owned()));
    app.save_connection(ConnectionInput {
        id: Some(before.id),
        kind: before.kind,
        name: before.name,
        endpoint: None,
        region: None,
        timeout_ms: before.timeout_ms,
        max_retries: before.max_retries,
        models: ServiceModels { recognition: whisper.clone(), translation: hunyuan.clone(), speech: None },
        api_key: None,
    })
    .await
    .unwrap();
    app.change_settings(|s| {
        for (language, voice_id) in [("vi", "piper-vi-vais1000/vais1000"), ("en", "supertonic-3/F1")] {
            let voice = VoiceRef { connection_id: LOCAL_CONNECTION_ID.into(), voice_id: voice_id.into() };
            s.dubbing.voices.insert(language.into(), voice);
        }
    })
    .await
    .unwrap();

    // It stays the choice as long as its files are in use.
    let folder = app.paths().models().join("whisper-small.partial");
    std::fs::create_dir_all(&folder).unwrap();
    let file = File::options().create_new(true).write(true).share_mode(1).open(folder.join("model")).unwrap();
    assert!(app.delete_model("whisper-small".into()).await.unwrap_err().message.contains("in use"));
    assert_eq!(local(&app).models.recognition, whisper);
    drop(file);

    app.delete_model("whisper-small".into()).await.unwrap();
    app.delete_model("piper-vi-vais1000".into()).await.unwrap();
    let models = local(&app).models;
    assert_eq!((models.recognition, models.translation), (None, hunyuan));
    assert_eq!(app.settings().dubbing.voices.into_keys().collect::<Vec<_>>(), ["en"]);
    app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rest_of_a_download_can_be_removed_during_a_session() {
    let (computer, server) = (Computer::new(vec![]), a_server().await);
    let app = computer.open();
    use_server(&app, &server, false).await;
    let rest = app.paths().models().join("campplus.partial");
    std::fs::create_dir_all(&rest).unwrap();
    app.start_session().await.unwrap();
    // Nobody works with it, so whatever is being spoken goes on.
    let sound = ResponseTemplate::new(200).set_body_raw([0u8, 64].repeat(12_000), "audio/pcm");
    let sound = Mock::given(method("POST")).respond_with(sound.set_delay(Duration::from_millis(500)));
    sound.with_priority(1).mount(&server).await;
    let (listener, voice) = (app.clone(), app.settings().dubbing.voices["vi"].clone());
    let sample = tokio::spawn(async move { listener.preview_voice(voice, "vi".into(), None).await });
    was_asked(&server, "/v1/audio/speech").await;
    app.delete_model("campplus".into()).await.unwrap();
    assert!(!rest.exists());
    sample.await.unwrap().unwrap();
    eventually("the sample is heard", || computer.sound.played.load(Ordering::Relaxed) > 0).await;
    app.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_spoken_line_is_recognised_translated_spoken_and_stored() {
    let Some(speech) = speech() else { return };
    let (computer, server) = (Computer::new(speech), a_server().await);
    let app = computer.open();
    use_server(&app, &server, true).await;
    app.start_session().await.unwrap();
    let is_done = || app.bootstrap().segments.iter().any(|l| l.voice_status == VoiceStatus::Played);
    eventually("a line has been spoken", is_done).await;
    let ended = app.stop_session().await;
    assert_eq!((ended.state, ended.error), (EngineState::Idle, None));
    assert!(computer.sound.played.load(Ordering::Relaxed) >= 12_000);
    app.close().await;
    drop(app);

    let app = computer.open();
    let page = app.list_sessions(SessionQuery::default()).await.unwrap();
    assert_eq!(page.sessions.len(), 1);
    let detail = app.get_session(page.sessions[0].id.clone()).await.unwrap();
    let line = &detail.segments[0];
    assert_eq!(line.original_text, "The ship is late.");
    assert_eq!(
        (line.translated_text.as_deref(), line.translation_status),
        (Some("Tàu đến muộn."), TranslationStatus::Done)
    );
    let options = ExportOptions {
        format: ExportFormat::Srt,
        content: ExportContent::Translated,
        include_speakers: false,
        include_timestamps: true,
        offset_ms: 0,
        unnamed_speaker: "Speaker {number}".into(),
    };
    let file = app.render_export(page.sessions[0].id.clone(), options).await.unwrap();
    assert!(file.contains("-->") && file.contains("Tàu đến muộn."), "{file}");

    app.delete_all_sessions().await.unwrap();
    app.close().await;
    drop(app);
    assert!(!computer.stores("Tàu đến muộn."), "deleted text is still on the disk");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_history_nothing_of_the_dialogue_is_stored() {
    let Some(speech) = speech() else { return };
    let (computer, server) = (Computer::new(speech), a_server().await);
    let app = computer.open();
    use_server(&app, &server, false).await;
    app.start_session().await.unwrap();
    eventually("a translation", || app.bootstrap().segments.iter().any(|l| l.translated_text.is_some())).await;
    app.stop_session().await;
    app.close().await;
    assert!(app.list_sessions(SessionQuery::default()).await.unwrap().sessions.is_empty());
    assert!(!computer.stores("The ship is late.") && !computer.stores("Tàu đến muộn."));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_fails_does_not_end_the_session() {
    let Some(speech) = speech() else { return };
    let (computer, server) = (Computer::new(speech), a_server().await);
    let app = computer.open();
    use_server(&app, &server, false).await;
    // The first answer that fits counts, so the good one has to go.
    server.reset().await;
    let json = r#"{"text":"The ship is late.","language":"english"}"#;
    let text = ResponseTemplate::new(200).set_body_raw(json.as_bytes().to_vec(), "application/json");
    answer(&server, "POST", "/v1/audio/transcriptions", text).await;
    answer(&server, "POST", "/v1/chat/completions", ResponseTemplate::new(500)).await;
    app.start_session().await.unwrap();
    let has_failed = || app.bootstrap().segments.iter().any(|l| l.translation_status == TranslationStatus::Failed);
    eventually("the translation has failed", has_failed).await;
    assert_eq!(app.status().state, EngineState::Listening);
    let line = app.bootstrap().segments.into_iter().find(|l| l.error.is_some()).unwrap();
    assert_eq!(line.original_text, "The ship is late.");
    app.stop_session().await;
    app.close().await;
}
