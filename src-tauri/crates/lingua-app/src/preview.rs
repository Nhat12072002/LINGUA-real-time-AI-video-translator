//! Plays voice samples and speaks single lines again, beside the running translation.

use crate::desk::{no_voice, permit};
use crate::{App, blocking};
use lingua_audio::playback::{PlayerEvent, VoiceLine};
use lingua_engine::Recording;
use lingua_engine::ports::{Events, VoiceOutput};
use lingua_engine::speakers::pick_voice;
use lingua_providers::{SpeechRequest, SpeechStream, SpeechSynthesizer};
use lingua_types::{
    AppError, AppEvent, AppResult, ErrorCode, Gender, LOCAL_CONNECTION_ID, PreviewState, Settings, TranscriptSegment,
    VoiceRef, WINDOWS_CONNECTION_ID, find_language,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

const LONGEST_SAMPLE: usize = 400;

/// The sample that is loading or playing. There is only one at a time.
#[derive(Default)]
pub(crate) struct Stage(Mutex<Program>);

#[derive(Default)]
struct Program {
    last: u64,
    current: Option<Turn>,
}

struct Turn {
    number: u64,
    cancel: CancellationToken,
    voice: VoiceRef,
    segment_id: Option<String>,
}

impl Turn {
    fn event(&self, state: PreviewState) -> AppEvent {
        AppEvent::VoicePreview { voice: self.voice.clone(), segment_id: self.segment_id.clone(), state }
    }
}

/// Where the sound comes from.
enum Material {
    Recording(Recording),
    Generate(Arc<dyn SpeechSynthesizer>, SpeechRequest),
}

struct Part {
    voice: VoiceRef,
    segment_id: Option<String>,
    material: Material,
}

type Started = oneshot::Sender<AppResult<()>>;

impl App {
    /// Speaks a sample with the voice controls of the settings. Returns when the sound begins.
    pub async fn preview_voice(&self, voice: VoiceRef, language: String, text: Option<String>) -> AppResult<()> {
        let settings = self.settings();
        let worker = self.speaker(&settings, &voice)?;
        let text = text.map(|t| t.trim().chars().take(LONGEST_SAMPLE).collect::<String>());
        let text = text.filter(|t| !t.is_empty()).unwrap_or_else(|| sample_text(&language));
        let request = request(&settings, worker.as_ref(), text, language, &voice);
        self.perform(Part { voice, segment_id: None, material: Material::Generate(worker, request) }).await
    }

    /// Speaks a translated line. What was heard before is played again, unless `regenerate` asks for new audio.
    pub async fn speak_segment(&self, id: String, regenerate: bool) -> AppResult<()> {
        let part = self.spoken_line(id, regenerate).await?;
        self.perform(part).await
    }

    async fn spoken_line(&self, id: String, regenerate: bool) -> AppResult<Part> {
        let settings = self.settings();
        let line = self.line(&id).await?;
        let Some(text) = line.translated_text.clone().filter(|t| !t.trim().is_empty()) else {
            return Err(AppError::new(ErrorCode::InvalidInput, "This line has no translation that could be spoken."));
        };
        // Playing a recording sends nothing, so it does not matter whether its provider may still be used.
        if let Some(recording) = self.0.engine.recordings().get(&id).filter(|_| !regenerate) {
            let voice = recording.voice.clone();
            return Ok(Part { voice, segment_id: Some(id), material: Material::Recording(recording) });
        }
        let voice = self.voice_for(&settings, &line).await?;
        let worker = self.speaker(&settings, &voice)?;
        let request = request(&settings, worker.as_ref(), text, line.target_language, &voice);
        Ok(Part { voice, segment_id: Some(id), material: Material::Generate(worker, request) })
    }

    pub fn stop_preview(&self) {
        let mut program = self.program();
        if let Some(turn) = program.current.take() {
            turn.cancel.cancel();
            self.announce(&turn, PreviewState::Stopped);
        }
    }

    fn speaker(&self, settings: &Settings, voice: &VoiceRef) -> AppResult<Arc<dyn SpeechSynthesizer>> {
        let account = self.0.desk.account(&voice.connection_id).ok_or_else(|| {
            AppError::new(ErrorCode::NotFound, "The provider of this voice no longer exists.")
                .with_hint("Choose another voice.")
        })?;
        permit(settings, &account.connection)?;
        let (listed, _) = self.0.desk.voices(settings, &account)?;
        Ok(Arc::new(listed))
    }

    /// Whether a voice can say something in this language now. Its provider may be deleted or not allowed, and its
    /// model may be gone. A server may know more voices than it lists, but the lists of this computer are complete.
    async fn can_say(&self, settings: &Settings, voice: &VoiceRef, language: &str) -> bool {
        let desk = &self.0.desk;
        let account = desk.account(&voice.connection_id).filter(|a| permit(settings, &a.connection).is_ok());
        let Some(Ok((listed, _))) = account.map(|account| desk.voices(settings, &account)) else { return false };
        let known = listed.known().await.ok().flatten().unwrap_or_default();
        match known.iter().find(|v| v.voice_id == voice.voice_id) {
            Some(voice) => voice.installed && voice.speaks(language),
            None => ![LOCAL_CONNECTION_ID, WINDOWS_CONNECTION_ID].contains(&voice.connection_id.as_str()),
        }
    }

    /// Keeps what was spoken for a line, unless the user has changed the line or its voice meanwhile. A change
    /// forgets only what is there already, so the line has to be looked at once more afterwards.
    async fn keep(self, id: String, words: String, recording: Recording) {
        let voice = recording.voice.clone();
        if self.is_current(&id, &words, &voice).await {
            self.0.engine.recordings().put(&id, recording);
            if !self.is_current(&id, &words, &voice).await {
                self.0.engine.recordings().forget(&id);
            }
        }
    }

    /// Whether a line still says these words, with this voice.
    async fn is_current(&self, id: &str, words: &str, voice: &VoiceRef) -> bool {
        let Ok(line) = self.line(id).await else { return false };
        line.translated_text.as_deref() == Some(words)
            && self.voice_for(&self.settings(), &line).await.is_ok_and(|now| now == *voice)
    }

    /// The voice of the speaker, else the one the user has chosen for the language, else a fitting one.
    async fn voice_for(&self, settings: &Settings, line: &TranscriptSegment) -> AppResult<VoiceRef> {
        let language = &line.target_language;
        let speaker = match &line.speaker_id {
            Some(id) => self.speaker_profile(id).await.ok(),
            None => None,
        };
        let own = speaker.as_ref().and_then(|s| s.voice.as_ref());
        for voice in own.into_iter().chain(settings.dubbing.voices.get(language)) {
            if self.can_say(settings, voice, language).await {
                return Ok(voice.clone());
            }
        }
        let mut settings = settings.clone();
        settings.translation.target_language.clone_from(language);
        let service = lingua_engine::ports::Services::synthesizer(&*self.0.desk, &settings)?;
        let mut voices = service.worker.voices().await?;
        voices.retain(|v| v.installed && v.speaks(language));
        let gender = speaker.map_or(Gender::Unknown, |s| s.voice_type);
        let mode = settings.recognition.latency_mode;
        pick_voice(&voices.iter().collect::<Vec<_>>(), gender, None, &HashMap::new(), mode)
            .ok_or_else(|| no_voice(&service.info, language))
    }

    fn program(&self) -> MutexGuard<'_, Program> {
        self.0.stage.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Tells the windows and the engine how far a sample is.
    fn announce(&self, turn: &Turn, state: PreviewState) {
        self.0.engine.sample(state);
        self.0.outbox.event(turn.event(state));
    }

    /// Ends the sample before this one. All events are sent under the lock, so that they arrive in order.
    fn begin(&self, part: &Part) -> (u64, CancellationToken) {
        let mut program = self.program();
        if let Some(before) = program.current.take() {
            before.cancel.cancel();
            self.0.outbox.event(before.event(PreviewState::Stopped));
        }
        program.last += 1;
        let turn = Turn {
            number: program.last,
            cancel: CancellationToken::new(),
            voice: part.voice.clone(),
            segment_id: part.segment_id.clone(),
        };
        self.announce(&turn, PreviewState::Loading);
        let ticket = (turn.number, turn.cancel.clone());
        program.current = Some(turn);
        ticket
    }

    fn is_playing(&self, number: u64) {
        if let Some(turn) = self.program().current.as_ref().filter(|t| t.number == number) {
            self.announce(turn, PreviewState::Playing);
        }
    }

    fn end(&self, number: u64) {
        let mut program = self.program();
        if let Some(turn) = program.current.take_if(|t| t.number == number) {
            self.announce(&turn, PreviewState::Stopped);
        }
    }

    async fn perform(&self, part: Part) -> AppResult<()> {
        let (number, cancel) = self.begin(&part);
        let (started, heard) = oneshot::channel();
        let app = self.clone();
        tokio::spawn(async move {
            let mut started = Some(started);
            let outcome = tokio::select! {
                biased;
                _ = cancel.cancelled() => Ok(()),
                outcome = app.play(number, part, &cancel, &mut started) => outcome,
            };
            app.end(number);
            match (outcome, started) {
                (outcome, Some(started)) => drop(started.send(outcome)),
                (Err(error), None) => app.0.outbox.problem("The voice stopped early", &error),
                (Ok(()), None) => {}
            }
        });
        heard.await.unwrap_or(Ok(()))
    }

    async fn play(
        &self,
        number: u64,
        part: Part,
        cancel: &CancellationToken,
        started: &mut Option<Started>,
    ) -> AppResult<()> {
        let settings = self.settings();
        let tuning = &settings.dubbing.tuning;
        let (mut new_words, has_speed, mut stream) = match part.material {
            Material::Recording(r) => (None, r.has_speed, SpeechStream::complete(r.samples.to_vec(), r.rate)),
            Material::Generate(worker, request) => {
                // Asked again, because the user may have forbidden online services since the voice was chosen.
                self.speaker(&settings, &part.voice)?;
                let stream = worker.synthesize(&request, cancel).await?;
                (Some(request.text), worker.capabilities().speed, stream)
            }
        };

        let (events, mut heard) = mpsc::unbounded_channel();
        let (sound, device) = (self.0.sound.clone(), settings.audio.output_device_id.clone());
        let player =
            blocking(move || sound.open_voice(device, Box::new(move |event| drop(events.send(event))))).await?;
        let player = Closing(Some(player));
        let (sender, audio) = std::sync::mpsc::channel();
        player.play(VoiceLine {
            id: number,
            rate: stream.rate,
            audio,
            // Where the provider cannot change the speed, the player does.
            speed: if has_speed { 1.0 } else { tuning.speed },
            pitch: tuning.pitch,
            gain: tuning.volume,
        });

        let mut sender = Some(sender);
        let mut all: Vec<f32> = vec![];
        let mut problem = None;
        // The sample may still be heard on another device, so this matters only when it stops early.
        let mut device_problem = None;
        loop {
            tokio::select! {
                chunk = stream.chunks.recv(), if sender.is_some() => match chunk {
                    Some(Ok(samples)) => {
                        all.extend_from_slice(&samples);
                        if let Some(sender) = &sender {
                            let _ = sender.send(samples);
                        }
                    }
                    Some(Err(error)) if all.is_empty() => return Err(error),
                    // Half a line is better than none.
                    Some(Err(error)) => (problem, sender) = (Some(error), None),
                    None if all.is_empty() => {
                        return Err(AppError::new(ErrorCode::InvalidResponse, "The provider returned no audio."));
                    }
                    None => {
                        sender = None;
                        if let (Some(id), Some(words)) = (&part.segment_id, new_words.take()) {
                            let (samples, voice) = (std::mem::take(&mut all).into(), part.voice.clone());
                            let recording = Recording { samples, rate: stream.rate, voice, has_speed };
                            // In a task of its own, because "Stop" ends this one at any moment.
                            let _ = tokio::spawn(self.clone().keep(id.clone(), words, recording)).await;
                        }
                    }
                },
                event = heard.recv() => match event {
                    Some(PlayerEvent::Started { .. }) => {
                        self.is_playing(number);
                        if let Some(started) = started.take() {
                            let _ = started.send(Ok(()));
                        }
                    }
                    Some(PlayerEvent::DeviceProblem(error)) => device_problem = Some(error),
                    Some(PlayerEvent::DeviceReady) => {}
                    Some(PlayerEvent::Finished { completed: false, .. }) => {
                        return problem.or(device_problem).map_or(Ok(()), Err);
                    }
                    Some(PlayerEvent::Finished { completed: true, .. }) | None => {
                        return problem.map_or(Ok(()), Err);
                    }
                },
            }
        }
    }
}

/// Closes the device away from the async threads, because that takes a moment.
struct Closing(Option<Box<dyn VoiceOutput>>);

impl std::ops::Deref for Closing {
    type Target = dyn VoiceOutput;
    fn deref(&self) -> &Self::Target {
        self.0.as_deref().expect("the player lives as long as its owner")
    }
}

impl Drop for Closing {
    fn drop(&mut self) {
        if let Some(player) = self.0.take() {
            player.stop();
            tokio::task::spawn_blocking(move || drop(player));
        }
    }
}

fn request(
    settings: &Settings,
    worker: &dyn SpeechSynthesizer,
    text: String,
    language: String,
    voice: &VoiceRef,
) -> SpeechRequest {
    let mut tuning = settings.dubbing.tuning.clone();
    if !worker.capabilities().speed {
        tuning.speed = 1.0;
    }
    SpeechRequest { text, language, voice_id: voice.voice_id.clone(), tuning }
}

/// Something friendly in the language of the voice. Other languages say their name and count.
fn sample_text(language: &str) -> String {
    let text = match language {
        "vi" => "Xin chào! Đây là giọng nói sẽ đọc bản dịch cho bạn.",
        "en" => "Hello! This is the voice that will read the translation to you.",
        "zh-Hans" => "你好！这就是为你朗读译文的声音。",
        "zh-Hant" => "你好！這就是為你朗讀譯文的聲音。",
        "ja" => "こんにちは。この声で翻訳を読み上げます。",
        "ko" => "안녕하세요! 이 목소리로 번역을 읽어 드립니다.",
        "th" => "สวัสดี นี่คือเสียงที่จะอ่านคำแปลให้คุณฟัง",
        "fr" => "Bonjour ! Voici la voix qui vous lira la traduction.",
        "de" => "Hallo! Das ist die Stimme, die Ihnen die Übersetzung vorliest.",
        "es" => "¡Hola! Esta es la voz que te leerá la traducción.",
        "pt" => "Olá! Esta é a voz que vai ler a tradução para você.",
        "it" => "Ciao! Questa è la voce che ti leggerà la traduzione.",
        "ru" => "Здравствуйте! Этот голос будет читать вам перевод.",
        "ar" => "مرحبًا! هذا هو الصوت الذي سيقرأ لك الترجمة.",
        "hi" => "नमस्ते! यह आवाज़ आपको अनुवाद पढ़कर सुनाएगी।",
        "id" => "Halo! Inilah suara yang akan membacakan terjemahan untuk Anda.",
        "ms" => "Helo! Inilah suara yang akan membacakan terjemahan untuk anda.",
        other => return format!("{}. 1, 2, 3, 4, 5.", find_language(other).map_or(other, |l| l.native_name)),
    };
    text.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestApp, account, line, session, speaker};
    use async_trait::async_trait;
    use lingua_types::{Capabilities, ProviderKind, SpeakerProfile, Voice};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn voice_of(connection_id: &str) -> VoiceRef {
        VoiceRef { connection_id: connection_id.into(), voice_id: "anna".into() }
    }

    /// A provider that never answers. Counts how often it was asked.
    #[derive(Default)]
    struct Silent(AtomicUsize);

    #[async_trait]
    impl SpeechSynthesizer for Silent {
        fn capabilities(&self) -> Capabilities {
            Capabilities::default()
        }
        async fn voices(&self) -> AppResult<Vec<Voice>> {
            Ok(vec![])
        }
        async fn synthesize(&self, _: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream> {
            self.0.fetch_add(1, Ordering::Relaxed);
            cancel.cancelled().await;
            Err(AppError::cancelled())
        }
    }

    #[tokio::test]
    async fn an_online_voice_falls_silent_as_soon_as_those_are_forbidden() {
        let test = TestApp::open();
        let app = &test.app;
        app.0.desk.put(account("cloud", ProviderKind::ElevenLabs));
        let provider = Arc::new(Silent::default());
        let part = || {
            let tuning = Settings::default().dubbing.tuning;
            let request =
                SpeechRequest { text: "Xin chào".into(), language: "vi".into(), voice_id: "anna".into(), tuning };
            Part { voice: voice_of("cloud"), segment_id: None, material: Material::Generate(provider.clone(), request) }
        };
        let (listener, first) = (app.clone(), part());
        let sample = tokio::spawn(async move { listener.perform(first).await });
        while provider.0.load(Ordering::Relaxed) == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        app.change_settings(|s| s.privacy.local_only = true).await.unwrap();
        sample.await.unwrap().unwrap();

        // This one was chosen before the change, but nobody had asked for its sound yet.
        let refused = app.perform(part()).await.unwrap_err();
        assert_eq!((refused.code, provider.0.load(Ordering::Relaxed)), (ErrorCode::ProviderNotConfigured, 1));
    }

    #[tokio::test]
    async fn a_voice_that_cannot_be_used_gives_way_to_the_one_of_the_language() {
        let test = TestApp::open();
        let (app, store) = (&test.app, &test.app.0.store);
        let mut server = account("server", ProviderKind::OpenAiCompatible);
        server.connection.endpoint = Some("http://127.0.0.1:8000/v1".into());
        server.connection.models.speech = Some("tts-1".into());
        app.0.desk.put(server);
        let mut lan = SpeakerProfile { voice: Some(voice_of("cloud")), ..speaker("s", "Lan") };
        store.save_session(&session("s")).unwrap();
        store.save_speaker(&lan).unwrap();
        let line = TranscriptSegment { speaker_id: Some(lan.id.clone()), ..line("s", 1, "Hello") };
        let mut settings = Settings::default();
        let of_language = voice_of("server");
        settings.dubbing.voices.insert(line.target_language.clone(), of_language.clone());

        assert_eq!(app.voice_for(&settings, &line).await.unwrap(), of_language, "her provider was deleted");
        app.0.desk.put(account("cloud", ProviderKind::ElevenLabs));
        assert_eq!(app.voice_for(&settings, &line).await.unwrap(), voice_of("cloud"));
        settings.privacy.local_only = true;
        assert_eq!(app.voice_for(&settings, &line).await.unwrap(), of_language, "nothing may leave the computer");
        // Windows lists every voice that it has.
        lan.voice = Some(voice_of(WINDOWS_CONNECTION_ID));
        store.save_speaker(&lan).unwrap();
        assert_eq!(app.voice_for(&settings, &line).await.unwrap(), of_language, "her voice was removed");
    }

    #[tokio::test]
    async fn a_line_can_be_heard_again_without_its_provider() {
        let test = TestApp::open();
        let (app, store) = (&test.app, &test.app.0.store);
        let line = TranscriptSegment { translated_text: Some("Xin chào".into()), ..line("s", 1, "Hello") };
        store.save_session(&session("s")).unwrap();
        store.save_segment(&line).unwrap();
        let recording =
            Recording { samples: [0.5; 10].into(), rate: 24_000, voice: voice_of("deleted"), has_speed: true };
        app.0.engine.recordings().put(&line.id, recording);

        let part = app.spoken_line(line.id.clone(), false).await.unwrap();
        assert!(matches!(part.material, Material::Recording(_)) && part.voice == voice_of("deleted"));
        assert!(app.spoken_line(line.id, true).await.is_err(), "no other voice is installed");
    }
}
