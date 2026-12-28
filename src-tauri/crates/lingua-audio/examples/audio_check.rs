//! Checks the audio engine on real hardware, with quiet test tones.
//!
//! Terminal 1: `audio_check tone 1000 0.01 20`  plays a tone and prints its process id
//! Terminal 2: `audio_check verify <pid>`       captures it, speaks over it, ducks and mutes it
//!
//! The two must be separate programs, because LINGUA never captures itself.

use lingua_audio::capture::{AudioCapture, CaptureEvent, CaptureStream, WasapiCapture};
use lingua_audio::dsp::SPEECH_RATE;
use lingua_audio::playback::{Player, PlayerEvent, VoiceLine};
use lingua_audio::volume::{MUTED_LEVEL, VolumeTarget, Volumes};
use lingua_types::CaptureSource;
use std::f32::consts::TAU;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["tone", freq, amplitude, seconds] => {
            println!("{}", std::process::id());
            let seconds = seconds.parse().unwrap();
            let player = Player::open(None, |_| {}).unwrap();
            speak(&player, 1, freq.parse().unwrap(), amplitude.parse().unwrap(), seconds);
            std::thread::sleep(Duration::from_secs_f32(seconds));
        }
        ["verify", pid] => verify(pid.parse().unwrap()),
        _ => eprintln!("usage: tone <hz> <amplitude> <seconds> | verify <pid>"),
    }
}

fn sine(freq: f32, amplitude: f32, seconds: f32) -> Vec<f32> {
    (0..(24_000.0 * seconds) as usize).map(|i| amplitude * (TAU * freq * i as f32 / 24_000.0).sin()).collect()
}

fn speak(player: &Player, id: u64, freq: f32, amplitude: f32, seconds: f32) {
    let (tx, audio) = channel();
    tx.send(sine(freq, amplitude, seconds)).unwrap();
    player.play(VoiceLine { id, rate: 24_000, audio, speed: 1.0, pitch: 0.0, gain: 1.0 });
}

/// Level of one frequency in decibels, over blocks of `block` samples.
fn levels(samples: &[f32], freq: f32, block: usize) -> Vec<f32> {
    samples
        .chunks_exact(block)
        .map(|c| {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, s) in c.iter().enumerate() {
                let w = 0.5 - 0.5 * (TAU * i as f32 / block as f32).cos();
                let p = TAU * freq * i as f32 / SPEECH_RATE as f32;
                re += s * w * p.cos();
                im += s * w * p.sin();
            }
            20.0 * (4.0 * (re * re + im * im).sqrt() / block as f32).max(1e-8).log10()
        })
        .collect()
}

fn record(stream: &CaptureStream, seconds: f32) -> Vec<f32> {
    let end = Instant::now() + Duration::from_secs_f32(seconds);
    let mut all = vec![];
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match stream.events.recv_timeout(left) {
            Ok(CaptureEvent::Audio(a)) => all.extend(a),
            Ok(other) => println!("  event: {other:?}"),
            Err(_) => break,
        }
    }
    all
}

fn drain(stream: &CaptureStream) {
    while stream.events.try_recv().is_ok() {}
}

fn verify(pid: u32) {
    let capture = WasapiCapture;
    for d in capture.list_devices().unwrap() {
        println!(
            "device  {:?} {:?} default={} {} Hz {} ch  {}",
            d.kind, d.form_factor, d.is_default, d.sample_rate, d.channels, d.name
        );
    }
    let started = Instant::now();
    for a in lingua_audio::sessions::list_apps().unwrap() {
        println!(
            "app     {:<6} active={} peak={:.4} volume={:.2} icon={} {}",
            a.process_id,
            a.is_active,
            a.peak,
            a.volume,
            a.icon.is_some(),
            a.executable
        );
    }
    print!("listing applications took {} ms", started.elapsed().as_millis());
    let started = Instant::now();
    lingua_audio::sessions::list_apps().unwrap();
    println!(", the second time {} ms", started.elapsed().as_millis());

    let app =
        CaptureSource::Application { process_id: pid, executable: "audio_check.exe".into(), name: "Test tone".into() };
    let block = SPEECH_RATE as usize / 5;
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;

    println!("\n1. LINGUA must not hear its own voice (1700 Hz)");
    let device_id = capture.list_devices().unwrap().into_iter().find(|d| d.is_default).unwrap().id;
    let (events_tx, events) = channel();
    let player = Player::open(None, move |e| {
        let _ = events_tx.send((Instant::now(), e));
    })
    .unwrap();
    for (label, source) in
        [("all applications", CaptureSource::System), ("this device     ", CaptureSource::Device { device_id })]
    {
        let stream = capture.start(&source).unwrap();
        speak(&player, 1, 1700.0, 0.01, 1.2);
        std::thread::sleep(Duration::from_millis(200));
        drain(&stream);
        let heard = record(&stream, 0.8);
        println!(
            "  {label}  own voice {:6.1} dB   {}",
            mean(&levels(&heard, 1700.0, block)),
            stream.info.warning.clone().unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    println!(
        "  player events: {:?}",
        events.try_iter().map(|e| e.1).filter(|e| !matches!(e, PlayerEvent::DeviceProblem(_))).collect::<Vec<_>>()
    );

    println!("\n2. The recogniser must not notice volume changes of the source (1000 Hz, one value per 20 ms)");
    let started = Instant::now();
    let stream = capture.start(&app).unwrap();
    println!("  opening the capture took {} ms", started.elapsed().as_millis());
    let journal = std::env::temp_dir().join("lingua-audio-check.json");
    let volumes = Volumes::new(journal.clone());
    let volume = volumes.control(VolumeTarget::Application(pid), stream.control.clone());
    drain(&stream);
    let base = mean(&levels(&record(&stream, 0.6), 1000.0, block));
    println!("  before: {base:.1} dB");
    for (label, level) in [("duck to 20%", 0.2), ("back up", 1.0), ("mute", MUTED_LEVEL), ("back up", 1.0)] {
        volume.set_level(level);
        let steps = levels(&record(&stream, 0.7), 1000.0, 320);
        let real =
            lingua_audio::sessions::list_apps().unwrap().into_iter().find(|a| a.process_id == pid).map(|a| a.volume);
        let (low, high) = steps.iter().fold((f32::MAX, f32::MIN), |(l, h), s| (l.min(*s), h.max(*s)));
        println!(
            "  {label:<12} application volume {:.4}  heard {low:.1} to {high:.1} dB, settled at {:.1}",
            real.unwrap_or(-1.0),
            mean(&steps[steps.len() - 8..])
        );
        let trace: Vec<String> = steps[..steps.len().min(24)].iter().map(|s| format!("{:.0}", s - base)).collect();
        println!("    change over time: {}", trace.join(" "));
    }
    drop(volume);
    println!(
        "  after stop: volume {:?}, journal left behind: {}",
        lingua_audio::sessions::list_apps().unwrap().into_iter().find(|a| a.process_id == pid).map(|a| a.volume),
        journal.exists()
    );
}
