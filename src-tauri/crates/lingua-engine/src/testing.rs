//! Fakes for everything around the engine.

use crate::ports::{Events, Journal, OriginalSound, Ports, Service, Services, Sound, VoiceOutput};
use async_trait::async_trait;
use lingua_audio::capture::{CaptureControl, CaptureEvent, CaptureStream};
use lingua_audio::dsp::rms;
use lingua_audio::playback::{PlayerEvent, VoiceLine};
use lingua_audio::volume::VolumeTarget;
use lingua_providers::{
    Impression, Listening, Live, LiveRecognizer, Recognition, RecognitionRequest, ShowDraft, SoundJudge,
    SpeakerIdentifier, SpeechRecognizer, SpeechRequest, SpeechStream, SpeechSynthesizer, Token, TranslationRequest,
    Translator, VoiceDetector,
};
use lingua_types::{
    ActiveService, AppError, AppEvent, AppResult, AudioLevels, Capabilities, CaptureInfo, CaptureSource, EngineMetrics,
    EngineStatus, Gender, LanguageGuess, Notice, PipelineActivity, Session, Settings, SpeakerProfile,
    TranscriptSegment, Voice, Word,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Remembers all events and everything that was stored.
#[derive(Default)]
pub struct Recorder {
    events: Mutex<Vec<AppEvent>>,
    pub levels: AtomicUsize,
    pub stored: Mutex<Vec<TranscriptSegment>>,
    pub sessions: Mutex<Vec<Session>>,
    /// True between the start and the end of a session.
    live: Arc<AtomicBool>,
    pub removed_speakers: Mutex<Vec<String>>,
}

impl Events for Recorder {
    fn event(&self, event: AppEvent) {
        lock(&self.events).push(event);
    }
    fn levels(&self, _: AudioLevels) {
        self.levels.fetch_add(1, Ordering::Relaxed);
    }
}

impl Journal for Recorder {
    fn started(&self, session: &Session) {
        self.live.store(true, Ordering::Relaxed);
        lock(&self.sessions).push(session.clone());
    }
    fn segment(&self, segment: &TranscriptSegment) {
        lock(&self.stored).push(segment.clone());
    }
    fn speaker(&self, _: &SpeakerProfile) {}
    fn speaker_removed(&self, id: &str) {
        lock(&self.removed_speakers).push(id.into());
    }
    fn finished(&self, session: &Session) {
        self.live.store(false, Ordering::Relaxed);
        lock(&self.sessions).push(session.clone());
    }
}

impl Recorder {
    fn pick<T>(&self, pick: impl Fn(&AppEvent) -> Option<T>) -> Vec<T> {
        lock(&self.events).iter().filter_map(pick).collect()
    }
    pub fn count(&self) -> usize {
        lock(&self.events).len()
    }
    pub fn activity(&self) -> PipelineActivity {
        let all = self.pick(|e| if let AppEvent::Activity { activity } = e { Some(*activity) } else { None });
        all.last().copied().unwrap_or_default()
    }
    pub fn notices(&self) -> Vec<Notice> {
        self.pick(|e| if let AppEvent::Notice { notice } = e { Some(notice.clone()) } else { None })
    }
    pub fn statuses(&self) -> Vec<EngineStatus> {
        self.pick(|e| if let AppEvent::Status { status } = e { Some(status.clone()) } else { None })
    }
    pub fn segments(&self) -> Vec<TranscriptSegment> {
        self.pick(|e| if let AppEvent::Segment { segment } = e { Some(segment.clone()) } else { None })
    }
    pub fn removed(&self) -> Vec<String> {
        self.pick(|e| if let AppEvent::SegmentRemoved { segment_id } = e { Some(segment_id.clone()) } else { None })
    }
    pub fn metrics(&self) -> Vec<EngineMetrics> {
        self.pick(|e| if let AppEvent::Metrics { metrics } = e { Some(metrics.clone()) } else { None })
    }
}

/// What the fake sound card "hears".
#[derive(Clone, Copy)]
pub enum Take {
    /// Somebody speaks for so many milliseconds.
    Speech(u32),
    /// The same, with the ups and downs of a real voice.
    Lively(u32),
    /// A little quieter, but no gap between two words.
    Murmur(u32),
    Silence(u32),
    /// Nothing is heard until the test calls [`FakeSound::go_on`].
    Gate,
    Interrupted,
    Recovered,
    /// The device did not come back. All applications are heard instead.
    Replaced,
    /// The computer slept.
    Slept,
    /// The thread of the capture ends, which must not happen.
    Crash,
}

pub fn problem(code: lingua_types::ErrorCode) -> AppError {
    AppError::new(code, format!("{code:?} happened."))
}

/// A line that came out of the fake loudspeaker.
#[derive(Debug, Clone, Copy)]
pub struct Played {
    pub sequence: i64,
    pub speed: f32,
    pub pitch: f32,
    pub samples: usize,
}

#[derive(Default)]
pub struct FakeSound {
    pub takes: Mutex<Vec<Take>>,
    /// Playback devices that are connected. The first one is the default.
    pub devices: Mutex<Vec<&'static str>>,
    /// How often somebody has looked for a device.
    pub looks: AtomicUsize,
    /// Every fourth look does not find the device.
    pub is_flaky: AtomicBool,
    /// Receives what happens to the player.
    on_event: Mutex<Option<OnEvent>>,
    /// Error for the next attempt to capture.
    pub refuse: Mutex<Option<AppError>>,
    /// So many blocks are heard before the engine knows that the source is open.
    pub early_blocks: AtomicUsize,
    pub opened: Mutex<Vec<CaptureSource>>,
    pub played: Arc<Mutex<Vec<Played>>>,
    /// The speeds that lines got while they were spoken.
    pub speeds: Arc<Mutex<Vec<f32>>>,
    /// No line comes to its end as long as this is set.
    pub goes_on: Arc<AtomicBool>,
    pub volumes: Arc<Mutex<Vec<f32>>>,
    /// Whose volume is controlled.
    pub target: Mutex<Option<VolumeTarget>>,
    pub silenced: Arc<AtomicUsize>,
    pub running: Arc<AtomicUsize>,
    gate: Arc<AtomicUsize>,
    /// True while a [`Take::Gate`] is closed.
    pub at_gate: Arc<AtomicBool>,
    live: Arc<AtomicBool>,
}

impl FakeSound {
    /// Opens the next [`Take::Gate`].
    pub fn go_on(&self) {
        self.gate.fetch_add(1, Ordering::Relaxed);
    }

    pub fn connect(&self, devices: &[&'static str]) {
        *lock(&self.devices) = devices.to_vec();
    }

    /// Something happens to the device for the voice.
    pub fn tell(&self, event: PlayerEvent) {
        if let Some(on_event) = &*lock(&self.on_event) {
            lock(on_event)(event);
        }
    }
}

impl Sound for FakeSound {
    fn capture(&self, source: &CaptureSource) -> AppResult<CaptureStream> {
        if let Some(error) = lock(&self.refuse).take() {
            return Err(error);
        }
        if let CaptureSource::Device { device_id } = source
            && !lock(&self.devices).contains(&device_id.as_str())
        {
            return Err(problem(lingua_types::ErrorCode::NoAudioDevice));
        }
        lock(&self.opened).push(source.clone());
        let info = CaptureInfo {
            source: source.clone(),
            label: "Test sound".into(),
            excludes_own_voice: matches!(source, CaptureSource::System | CaptureSource::Application { .. }),
            warning: None,
        };
        let takes = std::mem::take(&mut *lock(&self.takes));
        let (running, gate, live) = (self.running.clone(), self.gate.clone(), self.live.clone());
        let at_gate = self.at_gate.clone();
        let early_blocks = self.early_blocks.load(Ordering::Relaxed);
        CaptureStream::spawn(move |mut out, control, ready| {
            (0..early_blocks).for_each(|_| out.audio(vec![0.1; 512]));
            ready.send(Ok(info.clone()));
            running.fetch_add(1, Ordering::Relaxed);
            // The engine ignores what it hears before the session starts.
            while !live.load(Ordering::Relaxed) && !control.is_stopped() {
                std::thread::sleep(Duration::from_millis(1));
            }
            for take in takes {
                let (ms, level) = match take {
                    Take::Speech(ms) | Take::Lively(ms) => (ms, 0.1),
                    Take::Murmur(ms) => (ms, 0.08),
                    Take::Silence(ms) => (ms, 0.0),
                    Take::Gate => {
                        at_gate.store(true, Ordering::Relaxed);
                        let one_less = |n: usize| n.checked_sub(1);
                        while gate.try_update(Ordering::Relaxed, Ordering::Relaxed, one_less).is_err()
                            && !control.is_stopped()
                        {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        at_gate.store(false, Ordering::Relaxed);
                        continue;
                    }
                    Take::Interrupted => {
                        out.event(CaptureEvent::Interrupted(problem(lingua_types::ErrorCode::AudioDeviceLost)));
                        continue;
                    }
                    Take::Recovered => {
                        out.event(CaptureEvent::Recovered(info.clone()));
                        continue;
                    }
                    Take::Replaced => {
                        let info = CaptureInfo { source: CaptureSource::System, ..info.clone() };
                        out.event(CaptureEvent::Recovered(info));
                        continue;
                    }
                    Take::Slept => {
                        out.event(CaptureEvent::Gap);
                        continue;
                    }
                    Take::Crash => {
                        running.fetch_sub(1, Ordering::Relaxed);
                        return;
                    }
                };
                for i in 0..ms / 32 {
                    if control.is_stopped() {
                        break;
                    }
                    let level = if matches!(take, Take::Lively(_)) && i % 8 == 7 { 0.02 } else { level };
                    // A square wave keeps the loudness of every frame equal.
                    let wave = (0..512).map(|i| if i / 40 % 2 == 0 { level } else { -level });
                    out.audio(wave.collect());
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
            while !control.is_stopped() {
                std::thread::sleep(Duration::from_millis(2));
            }
            running.fetch_sub(1, Ordering::Relaxed);
        })
    }

    fn default_playback(&self) -> Option<String> {
        lock(&self.devices).first().map(|name| (*name).into())
    }

    fn is_connected(&self, device_id: &str) -> bool {
        let look = self.looks.fetch_add(1, Ordering::Relaxed);
        let is_hidden = self.is_flaky.load(Ordering::Relaxed) && look.is_multiple_of(4);
        !is_hidden && lock(&self.devices).contains(&device_id)
    }

    fn open_voice(
        &self,
        device_id: Option<String>,
        on_event: Box<dyn FnMut(PlayerEvent) + Send>,
    ) -> AppResult<Box<dyn VoiceOutput>> {
        if lock(&self.devices).is_empty() {
            return Err(problem(lingua_types::ErrorCode::NoAudioDevice).retryable(true));
        }
        let on_event = Arc::new(Mutex::new(on_event));
        *lock(&self.on_event) = Some(on_event.clone());
        if device_id.is_some_and(|id| !lock(&self.devices).contains(&id.as_str())) {
            self.tell(PlayerEvent::DeviceProblem(problem(lingua_types::ErrorCode::NoAudioDevice)));
        }
        Ok(Box::new(FakePlayer {
            on_event,
            played: self.played.clone(),
            speeds: self.speeds.clone(),
            goes_on: self.goes_on.clone(),
            stops: self.silenced.clone(),
        }))
    }

    fn original(&self, target: VolumeTarget, _: Arc<CaptureControl>) -> Box<dyn OriginalSound> {
        *lock(&self.target) = Some(target);
        Box::new(FakeVolume(self.volumes.clone()))
    }
}

type OnEvent = Arc<Mutex<Box<dyn FnMut(PlayerEvent) + Send>>>;

struct FakePlayer {
    on_event: OnEvent,
    played: Arc<Mutex<Vec<Played>>>,
    speeds: Arc<Mutex<Vec<f32>>>,
    goes_on: Arc<AtomicBool>,
    stops: Arc<AtomicUsize>,
}

impl VoiceOutput for FakePlayer {
    /// "Plays" for a tenth of the real time, whatever the speed is.
    fn play(&self, line: VoiceLine) {
        let (on_event, played, stops) = (self.on_event.clone(), self.played.clone(), self.stops.clone());
        let goes_on = self.goes_on.clone();
        let before = stops.load(Ordering::Relaxed);
        std::thread::spawn(move || {
            lock(&on_event)(PlayerEvent::Started { id: line.id });
            let samples: usize = line.audio.iter().map(|c| c.len()).sum();
            let end = Instant::now() + Duration::from_millis(samples as u64 * 100 / line.rate as u64);
            let is_on = || Instant::now() < end || goes_on.load(Ordering::Relaxed);
            while is_on() && stops.load(Ordering::Relaxed) == before {
                std::thread::sleep(Duration::from_millis(1));
            }
            let completed = stops.load(Ordering::Relaxed) == before;
            lock(&played).push(Played { sequence: line.id as i64, speed: line.speed, pitch: line.pitch, samples });
            lock(&on_event)(PlayerEvent::Finished { id: line.id, completed });
        });
    }
    fn set_speed(&self, speed: f32) {
        lock(&self.speeds).push(speed);
    }
    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::Relaxed);
    }
    fn set_device(&self, _: Option<String>) {}
}

struct FakeVolume(Arc<Mutex<Vec<f32>>>);

impl OriginalSound for FakeVolume {
    fn set_level(&self, level: f32) {
        lock(&self.0).push(level);
    }
}

impl Drop for FakeVolume {
    fn drop(&mut self) {
        lock(&self.0).push(1.0);
    }
}

struct LoudnessDetector(Arc<Script>);

impl VoiceDetector for LoudnessDetector {
    fn is_speech(&mut self, frame: &[f32]) -> bool {
        while self.0.hold_listening.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
        }
        rms(frame) > 0.01
    }
    fn certainty(&self) -> f32 {
        0.9
    }
    fn reset(&mut self) {}
}

/// Providers that answer from a script.
#[derive(Default)]
pub struct Script {
    /// The analysis of the sound stands still as long as this is set.
    pub hold_listening: AtomicBool,
    /// Answers for finished lines. When it is empty, lines are numbered.
    pub texts: Mutex<VecDeque<AppResult<String>>>,
    /// What the recogniser says about the language of the finished lines. When it is empty, nothing.
    pub guesses: Mutex<VecDeque<LanguageGuess>>,
    /// Finished lines come with their word times, although nobody asks for them.
    pub has_word_times: AtomicBool,
    pub recognised: AtomicUsize,
    /// How often somebody has asked for a finished line, also when nobody waited for the answer.
    pub asked: AtomicUsize,
    pub previews: AtomicUsize,
    pub hints: Mutex<Vec<RecognitionRequest>>,
    /// With this the recogniser writes along.
    pub dialogue: Mutex<Option<Dialogue>>,
    /// `transcribe` writes the finished lines, although somebody writes along.
    pub is_draft: AtomicBool,
    /// As long as this is set, nobody can write a draft.
    pub no_draft: Mutex<Option<AppError>>,
    /// The next recogniser that should write along is of no use at all.
    pub refuse_listening: Mutex<Option<AppError>>,
    /// Lines wait to be recognised as long as this is set.
    pub hold_recognition: AtomicBool,
    /// Errors for translations. When it is empty, translation works.
    pub translations: Mutex<VecDeque<AppError>>,
    /// Answers for translations. When it is empty, the original is repeated.
    pub answers: Mutex<VecDeque<String>>,
    pub translated: Mutex<Vec<TranslationRequest>>,
    pub voices: Mutex<VecDeque<AppError>>,
    /// Voices that were loaded, in this order.
    pub prepared: Mutex<Vec<String>>,
    /// The next voice breaks off in the middle.
    pub broken_voice: Mutex<Option<AppError>>,
    /// Voices wait in the middle as long as this is set.
    pub hold_voice: AtomicBool,
    pub spoken: Mutex<Vec<SpeechRequest>>,
    pub recognition_ms: AtomicU32,
    pub translation_ms: AtomicU32,
    /// Extra time for the first translation.
    pub first_translation_ms: AtomicU32,
    pub loading_ms: AtomicU32,
    pub no_voices: AtomicBool,
    /// One more voice was installed, "dora".
    pub has_new_voice: AtomicBool,
    /// This voice can also be downloaded, so it is in the list before.
    pub offers_new_voice: AtomicBool,
    /// The list of voices arrives only when this is not set any more.
    pub hold_voices: AtomicBool,
    /// As long as this is set, there is no list of voices.
    pub refuse_voices: Mutex<Option<AppError>>,
    /// How often somebody asked for the list of voices.
    pub listed: AtomicUsize,
    /// Every service is online. Without it only those are that do not belong to the connection "local".
    pub is_cloud: AtomicBool,
    /// Translations wait as long as this is set.
    pub hold_translation: AtomicBool,
    /// The translator shows a remark and then half a translation before the whole one.
    pub drafts: AtomicBool,
    /// Name of a quick translator. It is the chosen one when they have the same name.
    pub quick: Mutex<Option<String>>,
    /// What the quick translator was asked for.
    pub sketched: Mutex<Vec<String>>,
    /// The quick translator does not know the language.
    pub cannot_sketch: AtomicBool,
    pub prints: AtomicUsize,
    /// How much the next lines sound like speech, in log odds. When it is empty, they clearly do.
    pub speech: Mutex<VecDeque<f32>>,
    /// The same for the voice of a man. When it is empty, nobody can say whose voice it is.
    pub man: Mutex<VecDeque<f32>>,
    /// Nobody can judge the sound of a line.
    pub no_judge: AtomicBool,
    /// Whoever writes along never clearly hears somebody speak. The others answer as the script says.
    pub writer_in_doubt: AtomicBool,
    pub refuse_recognizer: Mutex<Option<AppError>>,
    pub refuse_translator: Mutex<Option<AppError>>,
    pub refuse_identifier: Mutex<Option<AppError>>,
    /// How often the memory was to be freed.
    pub released: AtomicUsize,
    /// What the recognisers did with the memory, in this order.
    pub memory: Mutex<Vec<String>>,
    /// The recogniser before is busy with its last line as long as this is set.
    pub hold_memory: AtomicBool,
    /// It takes as long as this is set, because a model is still loading.
    pub hold_release: AtomicBool,
}

/// Words with the moment they are said, one list for the time between two pauses.
pub type Dialogue = Vec<Vec<(i64, &'static str)>>;

/// Writes a [`Dialogue`] along.
pub struct FakeWriter {
    dialogue: VecDeque<Vec<(i64, &'static str)>>,
    words: Vec<(i64, &'static str)>,
    samples: usize,
    written: Vec<Token>,
    /// What `begin` was told.
    pub silences: Arc<Mutex<Vec<Option<Duration>>>>,
    /// Refuses the sound after so many calls.
    pub fails_after: usize,
}

impl FakeWriter {
    /// A word is written so long after it was said.
    pub const DELAY_MS: i64 = 300;

    pub fn new(dialogue: Dialogue) -> Self {
        let dialogue = dialogue.into();
        Self { dialogue, words: vec![], samples: 0, written: vec![], silences: Arc::default(), fails_after: usize::MAX }
    }

    fn write(&mut self, until_ms: i64) {
        let said = self.words.iter().filter(|(at_ms, _)| *at_ms <= until_ms);
        self.written = said.map(|(at_ms, text)| Token { text: (*text).into(), at_ms: *at_ms }).collect();
    }
}

impl LiveRecognizer for FakeWriter {
    fn begin(&mut self, _: Option<&str>, silence: Option<Duration>) {
        lock(&self.silences).push(silence);
        self.words = self.dialogue.pop_front().unwrap_or_default();
        (self.samples, self.written) = (0, vec![]);
    }
    fn hear(&mut self, samples: &[f32]) -> AppResult<()> {
        self.fails_after = self.fails_after.checked_sub(1).ok_or_else(|| AppError::internal("No more."))?;
        self.samples += samples.len();
        self.write((self.samples / 16) as i64 - Self::DELAY_MS);
        Ok(())
    }
    fn finish(&mut self) -> AppResult<()> {
        self.write((self.samples / 16) as i64);
        Ok(())
    }
    fn written(&self) -> &[Token] {
        &self.written
    }
}

pub struct Fakes {
    pub recorder: Arc<Recorder>,
    pub sound: Arc<FakeSound>,
    pub script: Arc<Script>,
}

impl Fakes {
    pub fn new(takes: &[Take]) -> (Self, Ports) {
        let recorder = Arc::new(Recorder::default());
        let sound = FakeSound {
            takes: Mutex::new(takes.to_vec()),
            devices: Mutex::new(vec!["speakers", "headphones"]),
            live: recorder.live.clone(),
            ..Default::default()
        };
        let fakes = Self { recorder, sound: Arc::new(sound), script: Arc::default() };
        let ports = Ports {
            services: Arc::new(FakeServices(fakes.script.clone())),
            events: fakes.recorder.clone(),
            journal: fakes.recorder.clone(),
            sound: fakes.sound.clone(),
        };
        (fakes, ports)
    }

    pub fn say(&self, texts: &[&str]) {
        *lock(&self.script.texts) = texts.iter().map(|t| Ok((*t).to_owned())).collect();
    }
}

struct FakeServices(Arc<Script>);

struct Worker(Arc<Script>, String);

struct QuickWorker(Arc<Script>);

impl FakeServices {
    /// Refuses online services like the application, when the user does not want them.
    fn service<T: ?Sized>(&self, worker: Arc<T>, name: &str, id: &str, settings: &Settings) -> AppResult<Service<T>> {
        let is_local = id == "local" && !self.0.is_cloud.load(Ordering::Relaxed);
        if settings.privacy.local_only && !is_local {
            return Err(problem(lingua_types::ErrorCode::ProviderNotConfigured));
        }
        let info = ActiveService { connection_id: id.into(), name: name.into(), model: None, is_local };
        Ok(Service { worker, info })
    }
}

#[async_trait]
impl Services for FakeServices {
    fn recognizer(&self, settings: &Settings) -> AppResult<Service<dyn SpeechRecognizer>> {
        if let Some(error) = lock(&self.0.refuse_recognizer).take() {
            return Err(error);
        }
        let choice = &settings.recognition.service;
        let name = choice.model.clone().unwrap_or("Ears".into());
        let worker = Arc::new(Worker(self.0.clone(), name.clone())) as Arc<dyn SpeechRecognizer>;
        self.service(worker, &name, &choice.connection_id, settings)
    }
    fn translator(&self, settings: &Settings) -> AppResult<Service<dyn Translator>> {
        if let Some(error) = lock(&self.0.refuse_translator).take() {
            return Err(error);
        }
        let choice = &settings.translation.service;
        let name = choice.model.clone().unwrap_or("Tongue".into());
        let worker = Arc::new(Worker(self.0.clone(), name.clone())) as Arc<dyn Translator>;
        self.service(worker, &name, &choice.connection_id, settings)
    }
    fn quick_translator(&self, settings: &Settings) -> Option<Service<dyn Translator>> {
        let name = lock(&self.0.quick).clone()?;
        self.service(Arc::new(QuickWorker(self.0.clone())) as Arc<dyn Translator>, &name, "local", settings).ok()
    }
    fn synthesizer(&self, settings: &Settings) -> AppResult<Service<dyn SpeechSynthesizer>> {
        let worker = Arc::new(Worker(self.0.clone(), "Voice".into())) as Arc<dyn SpeechSynthesizer>;
        // The provider of a chosen voice speaks, unless it is forbidden.
        let chosen = settings.dubbing.voices.get(&settings.translation.target_language);
        let own = chosen.and_then(|v| self.service(worker.clone(), "Voice", &v.connection_id, settings).ok());
        own.map_or_else(|| self.service(worker, "Voice", &settings.dubbing.service.connection_id, settings), Ok)
    }
    fn voice_detector(&self, _: &Settings) -> AppResult<Box<dyn VoiceDetector>> {
        Ok(Box::new(LoudnessDetector(self.0.clone())))
    }
    fn speaker_identifier(&self, _: &Settings) -> Option<Arc<dyn SpeakerIdentifier>> {
        Some(Arc::new(Worker(self.0.clone(), "Memory".into())))
    }
    fn sound_judge(&self) -> Arc<dyn SoundJudge> {
        Arc::new(Worker(self.0.clone(), "Judge".into()))
    }
    async fn release(&self) {
        self.0.released.fetch_add(1, Ordering::Relaxed);
        while self.0.hold_release.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
}

/// Somebody says a word every 300 ms. The first one comes after 100 ms.
fn timed(text: &str) -> Vec<Word> {
    let word = |(i, text): (usize, &str)| {
        let start_ms = 100 + i as i64 * 300;
        Word { text: text.into(), start_ms, end_ms: start_ms + 200 }
    };
    text.split(' ').enumerate().map(word).collect()
}

async fn pause(ms: &AtomicU32) {
    tokio::time::sleep(Duration::from_millis(ms.load(Ordering::Relaxed) as u64)).await;
}

#[async_trait]
impl SpeechRecognizer for Worker {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    async fn prepare(&self) -> AppResult<()> {
        lock(&self.0.memory).push(format!("load {}", self.1));
        pause(&self.0.loading_ms).await;
        Ok(())
    }
    async fn free_others(&self) {
        lock(&self.0.memory).push(format!("only {}", self.1));
        while self.0.hold_memory.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
    async fn transcribe(&self, request: RecognitionRequest, _: &CancellationToken) -> AppResult<Recognition> {
        if request.preview {
            self.0.previews.fetch_add(1, Ordering::Relaxed);
            return Ok(Recognition { text: "so far".into(), ..Default::default() });
        }
        self.0.asked.fetch_add(1, Ordering::Relaxed);
        while self.0.hold_recognition.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        pause(&self.0.recognition_ms).await;
        lock(&self.0.hints).push(request);
        let number = self.0.recognised.fetch_add(1, Ordering::Relaxed) + 1;
        let text = lock(&self.0.texts).pop_front().unwrap_or_else(|| Ok(format!("This is line {number}.")))?;
        let words = if self.0.has_word_times.load(Ordering::Relaxed) { timed(&text) } else { vec![] };
        Ok(Recognition { text, language: lock(&self.0.guesses).pop_front(), words })
    }
    async fn listen(&self) -> AppResult<Listening> {
        if let Some(error) = lock(&self.0.refuse_listening).take() {
            return Err(error);
        }
        if let Some(error) = &*lock(&self.0.no_draft) {
            return Ok(Listening::WithoutDraft(error.clone()));
        }
        let Some(dialogue) = lock(&self.0.dialogue).take() else { return Ok(Listening::WholeLines) };
        let is_draft = self.0.is_draft.load(Ordering::Relaxed);
        Ok(Listening::Live(Live { writer: Box::new(FakeWriter::new(dialogue)), is_draft }))
    }
}

#[async_trait]
impl SpeakerIdentifier for Worker {
    async fn prepare(&self) -> AppResult<()> {
        lock(&self.0.refuse_identifier).take().map_or(Ok(()), Err)
    }
    /// Two people who take turns.
    async fn voice_print(&self, _: Arc<[f32]>) -> AppResult<Option<Vec<f32>>> {
        if let Some(error) = lock(&self.0.refuse_identifier).take() {
            return Err(error);
        }
        let speaker = self.0.prints.fetch_add(1, Ordering::Relaxed) % 2;
        Ok(Some((0..4).map(|i| if i == speaker { 1.0 } else { 0.0 }).collect()))
    }
}

#[async_trait]
impl SoundJudge for Worker {
    async fn judge(&self, _: Arc<[f32]>) -> AppResult<Impression> {
        if self.0.no_judge.load(Ordering::Relaxed) {
            return Err(problem(lingua_types::ErrorCode::ModelLoadFailed));
        }
        // The one who writes along asks from a thread of its own.
        if self.0.writer_in_doubt.load(Ordering::Relaxed) && std::thread::current().name() == Some("lingua-write") {
            return Ok(Impression { speech: -2.0, man: 0.0 });
        }
        let next = |script: &Mutex<VecDeque<f32>>| lock(script).pop_front();
        Ok(Impression { speech: next(&self.0.speech).unwrap_or(5.0), man: next(&self.0.man).unwrap_or(0.0) })
    }
}

#[async_trait]
impl Translator for Worker {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    async fn translate(&self, request: &TranslationRequest, _: &CancellationToken) -> AppResult<String> {
        lock(&self.0.translated).push(request.clone());
        while self.0.hold_translation.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        pause(&self.0.translation_ms).await;
        tokio::time::sleep(Duration::from_millis(self.0.first_translation_ms.swap(0, Ordering::Relaxed) as u64)).await;
        match lock(&self.0.translations).pop_front() {
            Some(error) => Err(error),
            None => Ok(lock(&self.0.answers)
                .pop_front()
                .unwrap_or_else(|| format!("{}:{}: {}", self.1, request.target_language, request.text))),
        }
    }
    /// When the quick translator has the same name, it is the same one.
    fn accepts_drafts(&self, _: &TranslationRequest) -> bool {
        lock(&self.0.quick).as_ref() == Some(&self.1)
    }
    async fn translate_live(
        &self,
        request: &TranslationRequest,
        cancel: &CancellationToken,
        show: ShowDraft,
    ) -> AppResult<String> {
        if self.0.drafts.load(Ordering::Relaxed) {
            for text in ["Here is the translation", "half a"] {
                tokio::time::sleep(Duration::from_millis(150)).await;
                show(text);
            }
        }
        self.translate(request, cancel).await
    }
}

#[async_trait]
impl Translator for QuickWorker {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    /// Takes everything for a whole sentence, like small models do.
    async fn translate(&self, request: &TranslationRequest, _: &CancellationToken) -> AppResult<String> {
        lock(&self.0.sketched).push(request.text.clone());
        if self.0.cannot_sketch.load(Ordering::Relaxed) {
            return Err(problem(lingua_types::ErrorCode::UnsupportedLanguage));
        }
        Ok(format!("quick: {}.", request.text.trim_end_matches(['.', '?'])))
    }
}

#[async_trait]
impl SpeechSynthesizer for Worker {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    async fn voices(&self) -> AppResult<Vec<Voice>> {
        let voice = |id: &str, gender| Voice {
            connection_id: "local".into(),
            voice_id: id.into(),
            name: id.into(),
            provider_name: "Voice".into(),
            languages: vec!["vi".into(), "ja".into()],
            accent: None,
            gender,
            age: None,
            description: None,
            tags: vec![],
            styles: vec![],
            installed: true,
            model_id: None,
            license: None,
            favorite: false,
        };
        self.0.listed.fetch_add(1, Ordering::Relaxed);
        while self.0.hold_voices.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        if let Some(error) = &*lock(&self.0.refuse_voices) {
            return Err(error.clone());
        }
        if self.0.no_voices.load(Ordering::Relaxed) {
            return Ok(vec![]);
        }
        let mut voices = vec![voice("anna", Gender::Female), voice("ben", Gender::Male), voice("cleo", Gender::Female)];
        let installed = self.0.has_new_voice.load(Ordering::Relaxed);
        if installed || self.0.offers_new_voice.load(Ordering::Relaxed) {
            voices.push(Voice { installed, ..voice("dora", Gender::Female) });
        }
        Ok(voices)
    }
    async fn prepare(&self, voice_id: &str) -> AppResult<()> {
        lock(&self.0.prepared).push(voice_id.to_owned());
        Ok(())
    }
    async fn synthesize(&self, request: &SpeechRequest, _: &CancellationToken) -> AppResult<SpeechStream> {
        if let Some(error) = lock(&self.0.voices).pop_front() {
            return Err(error);
        }
        lock(&self.0.spoken).push(request.clone());
        let (sender, chunks) = tokio::sync::mpsc::channel(SpeechStream::CAPACITY);
        let (script, mut error) = (self.0.clone(), lock(&self.0.broken_voice).take());
        tokio::spawn(async move {
            for chunk in 0..5 {
                while chunk == 2 && script.hold_voice.load(Ordering::Relaxed) {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                if let Some(error) = error.take_if(|_| chunk == 2) {
                    let _ = sender.send(Err(error)).await;
                    return;
                }
                let _ = sender.send(Ok(vec![0.1; 2_400])).await;
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });
        Ok(SpeechStream { rate: 24_000, chunks })
    }
}

/// Waits for something that happens in the background.
#[track_caller]
pub fn eventually(what: &str, mut happened: impl FnMut() -> bool) -> impl Future<Output = ()> {
    let caller = std::panic::Location::caller();
    async move {
        // Long, because the computer may be busy with other work.
        let end = Instant::now() + Duration::from_secs(40);
        while Instant::now() < end {
            if happened() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{caller}: never happened: {what}");
    }
}
