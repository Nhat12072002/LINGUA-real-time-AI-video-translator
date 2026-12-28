//! Plays voice samples and speaks single lines again, beside the running translation.

use crate::desk::{no_voice, permit};
use crate::{App, blocking};
use lingua_audio::playback::{PlayerEvent, VoiceLine};
use lingua_engine::Recording;
use lingua_engine::ports::{Events, VoiceOutput};
use lingua_engine::speakers::pick_voice;
use lingua_providers::{SpeechRequest, SpeechStream, SpeechSynthesizer};
use lingua_types::{
    AppError, AppEvent, AppResult, ErrorCode, Gender, PreviewState, Settings, TranscriptSegment, VoiceRef,
    find_language,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

const LONGEST_SAMPLE: usize = 400;
/// The device still plays its buffer when the last sound was handed over.
const FADE_OUT: Duration = Duration::from_millis(150);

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
    Generate(SpeechRequest),
}

struct Part {
    worker: Arc<dyn SpeechSynthesizer>,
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
        self.perform(Part { worker, voice, segment_id: None, material: Material::Generate(request) }).await
    }

    /// Speaks a translated line. What was heard before is played again, unless `regenerate` asks for new audio.
    pub async fn speak_segment(&self, id: String, regenerate: bool) -> AppResult<()> {
        let settings = self.settings();
        let line = self.line(&id).await?;
        let Some(text) = line.translated_text.clone().filter(|t| !t.trim().is_empty()) else {
            return Err(AppError::new(ErrorCode::InvalidInput, "This line has no translation that could be spoken."));
        };
        let voice = self.voice_for(&settings, &line).await?;
        let worker = self.speaker(&settings, &voice)?;
        let recording = self.0.engine.recordings().get(&id).filter(|_| !regenerate);
        let material = match recording {
            Some(recording) => Material::Recording(recording),
            None => Material::Generate(request(&settings, worker.as_ref(), text, line.target_language.clone(), &voice)),
        };
        self.perform(Part { worker, voice, segment_id: Some(id), material }).await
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

    /// The voice of the speaker, else the one the user has chosen for the language, else a fitting one.
    async fn voice_for(&self, settings: &Settings, line: &TranscriptSegment) -> AppResult<VoiceRef> {
        let language = &line.target_language;
        let speaker = match &line.speaker_id {
            Some(id) => self.speaker_profile(id).await.ok(),
            None => None,
        };
        let own = speaker.as_ref().and_then(|s| s.voice.clone());
        let preferred = settings.dubbing.voices.get(language).cloned();
        if let Some(voice) = own.or(preferred).filter(|v| self.0.desk.account(&v.connection_id).is_some()) {
            return Ok(voice);
        }
        let mut settings = settings.clone();
        settings.translation.target_language.clone_from(language);
        let service = lingua_engine::ports::Services::synthesizer(&*self.0.desk, &settings)?;
        let mut voices = service.worker.voices().await?;
        voices.retain(|v| v.installed && v.speaks(language));
        let gender = speaker.map_or(Gender::Unknown, |s| s.voice_type);
        pick_voice(&voices.iter().collect::<Vec<_>>(), gender, None, &HashMap::new())
            .ok_or_else(|| no_voice(&service.info.name, language))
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
        let (is_new, mut stream) = match part.material {
            Material::Recording(r) => (false, SpeechStream::complete(r.samples.to_vec(), r.rate)),
            Material::Generate(request) => (true, part.worker.synthesize(&request, cancel).await?),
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
            speed: if part.worker.capabilities().speed { 1.0 } else { tuning.speed },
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
                        if let Some(id) = part.segment_id.as_ref().filter(|_| is_new) {
                            let recording = Recording { samples: std::mem::take(&mut all).into(), rate: stream.rate };
                            self.0.engine.recordings().put(id, recording);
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
                        tokio::time::sleep(FADE_OUT).await;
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
