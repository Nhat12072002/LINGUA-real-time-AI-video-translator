//! Measures how far LINGUA is behind a speaker.
//!
//! ```text
//! cargo run --release -p lingua-app --example latency -- <speech.wav> --to en [--from vi]
//!     [--voice] [--mode low_latency|balanced|accuracy] [--local <folder that contains "models">]
//!     [--threads 4] [--repeat 20] [--texts]
//! ```
//!
//! The recording goes through the real engine and the real models at the speed of
//! real time. Nothing is played and nothing is recorded. All times are counted from
//! the moment the words were said, so they are what a viewer notices. With `--repeat`
//! the session lasts as long as a film, which shows whether it needs more and more memory.

use lingua_app::{App, Paths, Surroundings, Windows};
use lingua_audio::capture::{CaptureControl, CaptureStream};
use lingua_audio::dsp::{SPEECH_RATE, resample::resample, wav};
use lingua_audio::playback::{PlayerEvent, VoiceLine};
use lingua_audio::volume::VolumeTarget;
use lingua_engine::ports::{OriginalSound, Sound, VoiceOutput};
use lingua_store::MemoryKeyStore;
use lingua_types::{
    AppEvent, AppResult, AudioLevels, CaptureInfo, CaptureSource, EngineMetrics, EngineState, LatencyMode,
    TranscriptSegment, TranscriptionStatus, TranslationStatus, VoiceStatus,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Audio in one packet, like Windows delivers it.
const PACKET: usize = SPEECH_RATE as usize / 100;
/// The slowest computer gets this long for the last lines.
const PATIENCE: Duration = Duration::from_secs(60);

struct Options {
    file: PathBuf,
    from: Option<String>,
    to: String,
    voice: bool,
    mode: LatencyMode,
    local: PathBuf,
    threads: Option<u8>,
    repeat: usize,
    texts: bool,
}

fn options() -> Result<Options, String> {
    let mut o = Options {
        file: PathBuf::new(),
        from: None,
        to: "en".into(),
        voice: false,
        mode: LatencyMode::default(),
        local: std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("app.lingua.desktop"),
        threads: None,
        repeat: 1,
        texts: false,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(name) = arguments.next() {
        let mut value = || arguments.next().ok_or(format!("{name} needs a value"));
        match name.as_str() {
            "--from" => o.from = Some(value()?),
            "--to" => o.to = value()?,
            "--voice" => o.voice = true,
            "--local" => o.local = value()?.into(),
            "--threads" => o.threads = Some(value()?.parse().map_err(|_| "--threads needs a number")?),
            "--repeat" => o.repeat = value()?.parse().map_err(|_| "--repeat needs a number")?,
            "--texts" => o.texts = true,
            "--mode" => {
                o.mode = match value()?.as_str() {
                    "low_latency" => LatencyMode::LowLatency,
                    "balanced" => LatencyMode::Balanced,
                    "accuracy" => LatencyMode::Accuracy,
                    other => return Err(format!("{other} is not a mode")),
                }
            }
            file if !file.starts_with('-') => o.file = file.into(),
            other => return Err(format!("{other} is not known")),
        }
    }
    if o.file.as_os_str().is_empty() { Err("which recording?".into()) } else { Ok(o) }
}

/// Everything the windows were told, and when.
#[derive(Default)]
struct Diary {
    /// Moment in which the first sound was heard.
    zero: OnceLock<Instant>,
    listening: AtomicBool,
    file_is_over: AtomicBool,
    lines: Mutex<BTreeMap<i64, Vec<(i64, TranscriptSegment)>>>,
    /// One for every second.
    metrics: Mutex<Vec<EngineMetrics>>,
}

impl Diary {
    fn now_ms(&self) -> i64 {
        self.zero.get().map_or(0, |zero| zero.elapsed().as_millis() as i64)
    }

    fn lines(&self) -> std::sync::MutexGuard<'_, BTreeMap<i64, Vec<(i64, TranscriptSegment)>>> {
        self.lines.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn metrics(&self) -> std::sync::MutexGuard<'_, Vec<EngineMetrics>> {
        self.metrics.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_settled(&self) -> bool {
        use VoiceStatus::{Generating, Pending, Playing, Ready};
        self.file_is_over.load(Ordering::Relaxed)
            && self.lines().values().filter_map(|states| states.last()).all(|(_, l)| {
                l.transcription_status != TranscriptionStatus::Partial
                    && !matches!(l.translation_status, TranslationStatus::Pending | TranslationStatus::Translating)
                    && !matches!(l.voice_status, Pending | Generating | Ready | Playing)
            })
    }
}

impl Windows for Diary {
    fn event(&self, event: AppEvent) {
        match event {
            AppEvent::Segment { segment } => {
                self.lines().entry(segment.sequence).or_default().push((self.now_ms(), segment));
            }
            AppEvent::SegmentRemoved { segment_id } => {
                self.lines().retain(|_, states| states.iter().all(|(_, l)| l.id != segment_id));
            }
            AppEvent::Status { status } if status.state == EngineState::Listening => {
                self.listening.store(true, Ordering::Relaxed);
            }
            AppEvent::Metrics { metrics } => self.metrics().push(metrics),
            AppEvent::Notice { notice } => {
                eprintln!("! {} {}", notice.title, notice.message.unwrap_or_default());
            }
            _ => {}
        }
    }

    fn levels(&self, _: AudioLevels) {}
}

/// A sound card that hears the recording and plays into nothing.
struct Recording {
    samples: Arc<[f32]>,
    diary: Arc<Diary>,
}

impl Sound for Recording {
    fn capture(&self, source: &CaptureSource) -> AppResult<CaptureStream> {
        let (samples, diary) = (self.samples.clone(), self.diary.clone());
        let info =
            CaptureInfo { source: source.clone(), label: "Recording".into(), excludes_own_voice: true, warning: None };
        CaptureStream::spawn(move |mut out, control, ready| {
            ready.send(Ok(info));
            while !diary.listening.load(Ordering::Relaxed) && !control.is_stopped() {
                std::thread::sleep(Duration::from_millis(2));
            }
            let zero = *diary.zero.get_or_init(Instant::now);
            let silence = [0.0; PACKET];
            let mut packets = samples.chunks(PACKET);
            for number in 1u32.. {
                // A packet is there when its last sample was heard.
                let due = zero + Duration::from_millis(10) * number;
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                if control.is_stopped() {
                    break;
                }
                let packet = packets.next().unwrap_or_else(|| {
                    diary.file_is_over.store(true, Ordering::Relaxed);
                    &silence
                });
                out.audio(packet.to_vec());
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
        let (lines, waiting) = channel::<VoiceLine>();
        let speed = Arc::new(Mutex::new(1.0));
        let of_the_line = speed.clone();
        std::thread::spawn(move || {
            for line in waiting {
                let Ok(first) = line.audio.recv() else { continue };
                on_event(PlayerEvent::Started { id: line.id });
                let mut before = Instant::now();
                let samples = first.len() + line.audio.iter().map(|chunk| chunk.len()).sum::<usize>();
                let mut left = samples as f32 / line.rate as f32;
                while left > 0.0 {
                    std::thread::sleep(Duration::from_millis(10));
                    let now = Instant::now();
                    left -= (now - before).as_secs_f32() * *of_the_line.lock().unwrap();
                    before = now;
                }
                on_event(PlayerEvent::Finished { id: line.id, completed: true });
            }
        });
        Ok(Box::new(Nowhere { lines, speed }))
    }

    fn original(&self, _: VolumeTarget, _: Arc<CaptureControl>) -> Box<dyn OriginalSound> {
        Box::new(NoVolume)
    }
}

struct Nowhere {
    lines: Sender<VoiceLine>,
    /// Of the current line. The next one comes only after its end.
    speed: Arc<Mutex<f32>>,
}

impl VoiceOutput for Nowhere {
    fn play(&self, line: VoiceLine) {
        self.set_speed(line.speed);
        let _ = self.lines.send(line);
    }
    fn set_speed(&self, speed: f32) {
        *self.speed.lock().unwrap() = speed;
    }
    fn stop(&self) {}
    fn set_device(&self, _: Option<String>) {}
}

struct NoVolume;

impl OriginalSound for NoVolume {
    fn set_level(&self, _: f32) {}
}

fn main() -> Result<(), String> {
    let o = options()?;
    let (samples, rate) = wav::decode(&std::fs::read(&o.file).map_err(|e| e.to_string())?).map_err(|e| e.message)?;
    let samples: Arc<[f32]> = resample(&samples, rate, SPEECH_RATE).repeat(o.repeat).into();
    let seconds = samples.len() as f32 / SPEECH_RATE as f32;
    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let data = std::env::temp_dir().join(format!("lingua-latency-{}", std::process::id()));
    let diary = Arc::new(Diary::default());
    let result = runtime.block_on(listen(&o, samples, &data, &diary));
    // Only this run has used the folder.
    let _ = std::fs::remove_dir_all(&data);
    result.map_err(|e| format!("{} {}", e.message, e.hint.unwrap_or_default()))?;
    report(&diary, seconds, o.texts);
    Ok(())
}

async fn listen(o: &Options, samples: Arc<[f32]>, data: &std::path::Path, diary: &Arc<Diary>) -> AppResult<()> {
    let app = App::open(Surroundings {
        paths: Paths { data: data.into(), local: o.local.clone() },
        keys: Arc::new(MemoryKeyStore::default()),
        sound: Arc::new(Recording { samples, diary: diary.clone() }),
        windows: diary.clone(),
    })?;
    app.change_settings(|s| {
        s.features.voice = o.voice;
        s.recognition.source_language = o.from.clone();
        s.recognition.latency_mode = o.mode;
        s.translation.target_language = o.to.clone();
        s.performance.threads = o.threads;
        s.privacy.save_history = false;
    })
    .await?;
    let loading = Instant::now();
    app.start_session().await?;
    println!("loaded the models in {:.1} s", loading.elapsed().as_secs_f32());
    while !diary.file_is_over.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let over = Instant::now();
    // The last line ends with a pause that belongs to it.
    while over.elapsed() < Duration::from_secs(1) || !diary.is_settled() && over.elapsed() < PATIENCE {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    app.close().await;
    Ok(())
}

/// Delays in seconds. The smallest, the middle and the largest say more than an average.
#[derive(Default)]
struct Delays(Vec<f32>);

impl Delays {
    fn add(&mut self, ms: Option<i64>) -> String {
        let Some(ms) = ms else { return "-".into() };
        self.0.push(ms as f32 / 1000.0);
        format!("{:.2}", ms as f32 / 1000.0)
    }

    fn summary(&mut self) -> String {
        self.0.sort_by(f32::total_cmp);
        match self.0.as_slice() {
            [] => "-".into(),
            all => format!(
                "{:.2} s in the middle, {:.2} to {:.2} s ({})",
                all[all.len() / 2],
                all[0],
                all[all.len() - 1],
                all.len()
            ),
        }
    }
}

fn report(diary: &Diary, seconds: f32, texts: bool) {
    let (mut live, mut live_translation) = (Delays::default(), Delays::default());
    let (mut original, mut first, mut whole) = (Delays::default(), Delays::default(), Delays::default());
    let (mut order, mut ready, mut voice) = (Delays::default(), Delays::default(), Delays::default());
    println!("\n                             translation        voice                 (seconds after the end");
    println!("  said (s)        original   begins  complete   ordered  ready  heard  of the line)");
    for states in diary.lines().values() {
        let Some((_, last)) = states.last() else { continue };
        let when =
            |wanted: &dyn Fn(&TranscriptSegment) -> bool| states.iter().find(|(_, l)| wanted(l)).map(|(at, _)| *at);
        // A line can be complete for a moment, and then the speaker goes on.
        let for_good = |wanted: &dyn Fn(&TranscriptSegment) -> bool| {
            states.iter().rev().take_while(|(_, l)| wanted(l)).last().map(|(at, _)| *at)
        };
        let after = |at: Option<i64>| at.map(|at| at - last.end_ms);
        let final_text = |l: &TranscriptSegment| l.transcription_status == TranscriptionStatus::Final;
        // While somebody speaks: how old are the newest words that the text knows?
        let mut translated: Option<&str> = None;
        for (at, l) in states.iter().filter(|(_, l)| !final_text(l)) {
            live.add(Some(at - l.end_ms));
            if l.translated_text.is_some() && l.translated_text.as_deref() != translated {
                translated = l.translated_text.as_deref();
                live_translation.add(Some(at - l.end_ms));
            }
        }
        println!(
            "  {:>5.1} to {:>5.1}  {:>8}   {:>6}  {:>8}   {:>7}  {:>5}  {:>5}",
            last.start_ms as f32 / 1000.0,
            last.end_ms as f32 / 1000.0,
            original.add(after(when(&final_text))),
            first.add(after(when(&|l| l.translated_text.is_some()))),
            whole.add(after(for_good(&|l| l.translation_status == TranslationStatus::Done))),
            order.add(after(when(&|l| l.voice_status == VoiceStatus::Generating))),
            ready.add(after(when(&|l| l.voice_status == VoiceStatus::Ready))),
            voice.add(after(when(&|l| l.voice_status == VoiceStatus::Playing))),
        );
        if texts {
            println!("      {}\n      {}", last.original_text, last.translated_text.as_deref().unwrap_or("-"));
        }
    }
    println!("\nrecording                  {seconds:.1} s");
    println!("live text                  {}", live.summary());
    println!("live translation           {}", live_translation.summary());
    println!("original text of a line    {}", original.summary());
    println!("translation begins         {}", first.summary());
    println!("translation is complete    {}", whole.summary());
    println!("voice is ordered           {}", order.summary());
    println!("voice is ready             {}", ready.summary());
    println!("voice is heard             {}", voice.summary());
    let metrics = diary.metrics();
    let mut processor: Vec<f32> = metrics.iter().map(|m| m.cpu_percent).collect();
    processor.sort_by(f32::total_cmp);
    let memory: Vec<u32> = metrics.iter().map(|m| m.memory_mb).collect();
    if let (Some(first), Some(last), Some(most)) = (memory.first(), memory.last(), memory.iter().max()) {
        println!("processor                  {:.0} % in the middle", processor[processor.len() / 2]);
        println!("memory                     {first} MB at first, {last} MB at last, never more than {most} MB");
    }
    if let Some(m) = metrics.last() {
        println!("given up                   {} lines, {} voices", m.dropped_lines, m.dropped_voices);
    }
}
