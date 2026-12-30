use super::{AudioCapture, CaptureControl, CaptureEvent, CaptureOutput, CaptureStream};
use crate::com::{ComGuard, wasapi_error};
use crate::devices;
use crate::dsp::resample::Resampler;
use crate::dsp::{SPEECH_RATE, downmix, peak};
use crate::process::ProcessTable;
use lingua_types::{AppError, AppResult, AudioDevice, CaptureInfo, CaptureSource, ErrorCode};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wasapi::{
    AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, Handle, SampleType, StreamMode, WaveFormat,
};

/// Capture format. Windows converts whatever the device runs at.
const RATE: usize = 48_000;
const CHANNELS: usize = 2;
const BUFFER_HNS: i64 = 400_000; // 40 ms

/// How long a missing device may take to come back before LINGUA listens to all applications instead.
const DEVICE_PATIENCE: Duration = Duration::from_secs(15);

/// Captures through WASAPI.
///
/// - All applications: process loopback that excludes LINGUA. Covers every
///   playback device and never hears the translated voice.
/// - One application: process loopback of its process tree.
/// - One device: endpoint loopback. Contains LINGUA's own voice if it plays there.
/// - Microphone: only when the user selects it.
pub struct WasapiCapture;

impl AudioCapture for WasapiCapture {
    fn list_devices(&self) -> AppResult<Vec<AudioDevice>> {
        devices::list()
    }

    fn start(&self, source: &CaptureSource) -> AppResult<CaptureStream> {
        let source = source.clone();
        CaptureStream::spawn(move |mut out, control, ready| {
            let _com = ComGuard::new();
            let _priority = crate::process::audio_thread_priority();
            match Open::new(&source) {
                Ok(open) => {
                    ready.send(Ok(open.info.clone()));
                    run(source, open, &mut out, &control);
                }
                Err(error) => ready.send(Err(error)),
            }
        })
    }
}

fn run(mut source: CaptureSource, mut open: Open, out: &mut CaptureOutput, control: &Arc<CaptureControl>) {
    while let Err(mut error) = open.pump(out, control) {
        drop(open);
        error.hint.get_or_insert_with(|| "LINGUA listens again as soon as it is back.".into());
        out.event(CaptureEvent::Interrupted(error));
        let Some(next) = reopen(&mut source, out, control) else { return };
        out.event(CaptureEvent::Recovered(next.info.clone()));
        open = next;
    }
}

/// Waits for the source to come back. `None` means that capture was stopped meanwhile.
fn reopen(source: &mut CaptureSource, out: &mut CaptureOutput, control: &CaptureControl) -> Option<Open> {
    let mut wait = Duration::from_millis(200);
    // Time in which the computer sleeps does not count.
    let mut waited = Duration::ZERO;
    loop {
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if control.is_stopped() {
                return None;
            }
            out.fill_gap();
            std::thread::sleep(Duration::from_millis(40));
        }
        if let Ok(open) = Open::new(source) {
            return Some(open);
        }
        waited += wait;
        wait = (wait * 2).min(Duration::from_secs(1));
        // The device is gone, but the video now plays somewhere else.
        if waited > DEVICE_PATIENCE
            && matches!(source, CaptureSource::Device { .. })
            && let Ok(mut open) = Open::new(&CaptureSource::System)
        {
            *source = CaptureSource::System;
            open.info.warning = Some("The selected device is gone. LINGUA now listens to all applications.".into());
            return Some(open);
        }
    }
}

/// The source as it is right now. An application gets another process with every start, and who
/// turns its sound down has to know the one that plays.
fn find(source: &CaptureSource, processes: &ProcessTable) -> AppResult<CaptureSource> {
    let CaptureSource::Application { process_id, executable, name } = source else { return Ok(source.clone()) };
    let process_id = processes.find_application(*process_id, executable).ok_or_else(|| {
        AppError::new(ErrorCode::ApplicationNotFound, format!("{name} is not running."))
            .with_hint("Start it again, or let LINGUA listen to all applications.")
    })?;
    Ok(CaptureSource::Application { process_id, executable: executable.clone(), name: name.clone() })
}

/// Stands in for all applications when Windows does not let LINGUA hear them, whatever the reason is.
fn default_device() -> CaptureInfo {
    CaptureInfo {
        source: CaptureSource::System,
        label: "Default playback device".into(),
        excludes_own_voice: false,
        warning: Some(
            "LINGUA cannot leave its own voice out of what it hears. \
             Send the translated voice to another device to avoid an echo."
                .into(),
        ),
    }
}

struct Open {
    info: CaptureInfo,
    client: AudioClient,
    capture: AudioCaptureClient,
    ready: Handle,
    /// Process to watch, for application capture.
    target: Option<u32>,
}

impl Open {
    fn new(source: &CaptureSource) -> AppResult<Self> {
        let own = std::process::id();
        let source = &find(source, &ProcessTable::snapshot())?;
        let info = |label: String, excludes_own_voice| CaptureInfo {
            source: source.clone(),
            label,
            excludes_own_voice,
            warning: None,
        };
        match source {
            CaptureSource::System => {
                let started = AudioClient::new_application_loopback_client(own, false)
                    .map_err(|e| wasapi_error(e, "opening the capture of all applications"))
                    .and_then(|client| Self::start(client, info("All applications".into(), true), None));
                started.or_else(|error| {
                    let reason = error.full_text();
                    tracing::warn!(reason, "all applications cannot be heard, the default playback device is tried");
                    let client = AudioClient::new_default_device_client(Direction::Render)
                        .map_err(|e| wasapi_error(e, "opening the default playback device"))?;
                    Self::start(client, default_device(), None)
                })
            }
            CaptureSource::Application { process_id, name, .. } => {
                let client = AudioClient::new_application_loopback_client(*process_id, true)
                    .map_err(|e| wasapi_error(e, "opening the capture of one application"))?;
                Self::start(client, info(name.clone(), true), Some(*process_id))
            }
            CaptureSource::Device { device_id } => {
                let device = devices::find(device_id, Direction::Render)?;
                let name = device.get_friendlyname().unwrap_or_else(|_| "Playback device".into());
                let client = device.get_iaudioclient().map_err(|e| wasapi_error(e, "opening the playback device"))?;
                Self::start(client, info(name, false), None)
            }
            CaptureSource::Microphone { device_id } => {
                let device = match device_id {
                    Some(id) => devices::find(id, Direction::Capture)?,
                    None => DeviceEnumerator::new()
                        .and_then(|e| e.get_default_device(Direction::Capture))
                        .map_err(|e| wasapi_error(e, "looking for a microphone"))?,
                };
                let name = device.get_friendlyname().unwrap_or_else(|_| "Microphone".into());
                let client = device.get_iaudioclient().map_err(|e| wasapi_error(e, "opening the microphone"))?;
                let mut info = info(name, false);
                info.warning =
                    Some("A microphone also hears the translated voice from the speakers. Use headphones.".into());
                Self::start(client, info, None)
            }
        }
    }

    fn start(mut client: AudioClient, info: CaptureInfo, target: Option<u32>) -> AppResult<Self> {
        let fail = |e| wasapi_error(e, "starting the capture");
        let format = WaveFormat::new(32, 32, SampleType::Float, RATE, CHANNELS, None);
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: BUFFER_HNS };
        client.initialize_client(&format, Direction::Capture, mode, None).map_err(fail)?;
        let ready = client.set_get_eventhandle().map_err(fail)?;
        let capture = client.get_audiocaptureclient().map_err(fail)?;
        client.start_stream().map_err(fail)?;
        Ok(Self { info, client, capture, ready, target })
    }

    /// Delivers audio until capture is stopped (`Ok`) or the source is lost (`Err`).
    fn pump(&mut self, out: &mut CaptureOutput, control: &CaptureControl) -> AppResult<()> {
        let mut resampler = Resampler::new(RATE as u32, SPEECH_RATE);
        let mut makeup = Makeup::new(control.makeup_gain());
        let mut bytes: VecDeque<u8> = VecDeque::new();
        let (mut frames, mut mono) = (vec![], vec![]);
        let mut checked = Instant::now();
        while !control.is_stopped() {
            // A timeout only means that nothing is playing.
            let _ = self.ready.wait_for_event(60);
            let lost = |e| wasapi_error(e, "reading captured audio");
            while self.capture.get_next_packet_size().map_err(lost)?.unwrap_or(0) > 0 {
                self.capture.read_from_device_to_deque(&mut bytes).map_err(lost)?;
                frames.clear();
                frames.extend(bytes.make_contiguous().as_chunks::<4>().0.iter().map(|b| sample(*b)));
                bytes.clear();
                mono.clear();
                downmix(&frames, CHANNELS, &mut mono);
                makeup.apply(&mut mono, control.makeup_gain());
                let mut block = Vec::with_capacity(mono.len() / 3 + 1);
                resampler.process(&mono, &mut block);
                out.audio(block);
            }
            if out.fill_gap() {
                // A stream from before the computer slept can stay silent without an error.
                *self = Self::new(&self.info.source)?;
            }
            if let Some(target) = self.target
                && checked.elapsed() > Duration::from_secs(1)
            {
                checked = Instant::now();
                if !crate::process::is_running(target) {
                    return Err(AppError::new(
                        ErrorCode::ApplicationNotFound,
                        format!("{} was closed.", self.info.label),
                    )
                    .with_hint("LINGUA continues as soon as the application runs again."));
                }
            }
        }
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

/// Sound can go above 1, but never so far.
const LOUDEST: f32 = 100.0;

/// A driver can deliver a value that is no sound, such as an infinite one. The level control would not find its
/// gain again, and nobody would be heard until the next start.
fn sample(bytes: [u8; 4]) -> f32 {
    let sample = f32::from_le_bytes(bytes);
    if sample.abs() < LOUDEST { sample } else { 0.0 }
}

/// Applies the makeup gain in step with the volume change it compensates.
///
/// A new application volume reaches the capture a few packets after it was set.
/// Using the gain too early would send a burst of loud audio to the recogniser.
struct Makeup {
    current: f32,
    pending: VecDeque<f32>,
}

const MAKEUP_DELAY_PACKETS: usize = 2;

impl Makeup {
    fn new(gain: f32) -> Self {
        Self { current: gain, pending: VecDeque::new() }
    }

    fn apply(&mut self, samples: &mut [f32], wanted: f32) {
        self.pending.push_back(wanted);
        let target = if self.pending.len() > MAKEUP_DELAY_PACKETS {
            self.pending.pop_front().unwrap_or(wanted)
        } else {
            self.current
        };
        if target == 1.0 && self.current == 1.0 {
            return;
        }
        // A sound that was not turned down, for example a notification of Windows, must not explode.
        let highest = 1.0 / peak(samples);
        let (from, to) = (self.current.min(highest), target.min(highest));
        let step = (to - from) / samples.len().max(1) as f32;
        self.current = from;
        for s in samples {
            self.current += step;
            *s *= self.current;
        }
        self.current = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::testing::sine;
    use crate::process::testing::table;

    #[test]
    fn a_restarted_application_is_known_by_its_new_process() {
        let vlc = |process_id| CaptureSource::Application {
            process_id,
            executable: "vlc.exe".into(),
            name: "VLC media player".into(),
        };
        let processes = table(&[(1, 0, "explorer.exe"), (50, 1, "vlc.exe")]);
        assert_eq!(find(&vlc(10), &processes).unwrap(), vlc(50));
        assert_eq!(find(&vlc(50), &processes).unwrap(), vlc(50));
        let closed = find(&vlc(50), &table(&[(1, 0, "explorer.exe")])).unwrap_err();
        assert_eq!(closed.code, ErrorCode::ApplicationNotFound);
        assert_eq!(find(&CaptureSource::System, &processes).unwrap(), CaptureSource::System);
    }

    #[test]
    fn a_device_that_stands_in_for_all_applications_warns_of_an_echo() {
        let CaptureInfo { source, excludes_own_voice, warning, .. } = default_device();
        assert_eq!((source, excludes_own_voice), (CaptureSource::System, false));
        let warning = warning.unwrap();
        assert!(warning.contains("another device to avoid an echo"), "{warning}");
        assert!(!warning.contains("Windows"), "the version of Windows is not the reason: {warning}");
    }

    #[test]
    fn makeup_gain_waits_glides_and_never_overshoots() {
        let mut m = Makeup::new(1.0);
        let mut packet = |gain| {
            let mut s = [0.1f32; 480];
            m.apply(&mut s, gain);
            s
        };
        assert_eq!(packet(5.0), [0.1; 480]);
        assert_eq!(packet(5.0), [0.1; 480]);
        let glide = packet(5.0);
        assert!(glide[0] < 0.11 && (glide[479] - 0.5).abs() < 1e-3);
        assert!(packet(5.0).iter().all(|s| (s - 0.5).abs() < 1e-6));
        (0..4).for_each(|_| {
            packet(500.0);
        });
        assert!(packet(500.0).iter().all(|s| (s - 1.0).abs() < 1e-3));
    }

    #[test]
    fn a_sound_that_is_not_turned_down_keeps_its_shape() {
        let chime = sine(1_000.0, 0.2, RATE as u32, 0.03);
        let mut heard = chime.clone();
        let mut m = Makeup::new(500.0);
        heard.chunks_mut(480).for_each(|packet| m.apply(packet, 500.0));
        assert!(heard.iter().zip(&chime).all(|(h, c)| (h - c * 5.0).abs() < 0.01), "{heard:?}");
    }

    #[test]
    fn what_is_no_sound_becomes_silence() {
        let heard = [0.5, f32::NAN, f32::INFINITY, -1e38, -1.5].map(|value| sample(value.to_le_bytes()));
        assert_eq!(heard, [0.5, 0.0, 0.0, 0.0, -1.5]);
    }
}
