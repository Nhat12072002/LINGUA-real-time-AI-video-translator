use super::route::Route;
use crate::com::{ComGuard, wasapi_error};
use crate::devices;
use crate::dsp::resample::Resampler;
use crate::dsp::stretch::Stretcher;
use lingua_types::{AppError, AppResult};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use wasapi::{AudioClient, AudioRenderClient, Direction, Handle, SampleType, StreamMode, WaveFormat};

const RATE: u32 = 48_000;
const CHANNELS: usize = 2;
const BUFFER_HNS: i64 = 400_000; // 40 ms
/// Fade at both ends of a line, 5 ms.
const FADE: usize = RATE as usize / 200;

/// One line of translated speech.
pub struct VoiceLine {
    pub id: u64,
    pub rate: u32,
    /// Mono audio in pieces. The line ends when the sender is dropped.
    pub audio: Receiver<Vec<f32>>,
    /// Tempo change that keeps the pitch. 1.0 plays the audio as it is.
    pub speed: f32,
    /// Semitones. Keeps the tempo.
    pub pitch: f32,
    pub gain: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    Started {
        id: u64,
    },
    /// `completed` is false when the line was stopped or the device failed.
    Finished {
        id: u64,
        completed: bool,
    },
    /// The chosen device cannot be used. The voice plays on the default device instead, if there is one.
    DeviceProblem(AppError),
    /// The chosen device plays again.
    DeviceReady,
}

enum Command {
    Play(VoiceLine),
    Stop,
    Device(Option<String>),
}

/// Plays voice lines one after the other on one playback device.
pub struct Player {
    commands: Option<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    /// `device_id` of `None` follows the Windows default device. This one also plays while the chosen
    /// device is not there. Fails when there is no device at all.
    pub fn open(device_id: Option<String>, on_event: impl FnMut(PlayerEvent) + Send + 'static) -> AppResult<Self> {
        let (commands, rx) = channel();
        let (ready, opened) = sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("lingua-voice".into())
            .spawn(move || run(device_id, rx, on_event, ready))
            .map_err(|e| AppError::internal(format!("The voice thread could not start: {e}")))?;
        let player = Self { commands: Some(commands), thread: Some(thread) };
        opened.recv().unwrap_or_else(|_| Err(AppError::internal("The voice thread ended unexpectedly.")))?;
        Ok(player)
    }

    pub fn play(&self, line: VoiceLine) {
        self.send(Command::Play(line));
    }

    /// Ends the current line and forgets the waiting ones.
    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    pub fn set_device(&self, device_id: Option<String>) {
        self.send(Command::Device(device_id));
    }

    fn send(&self, command: Command) {
        if let Some(tx) = &self.commands {
            let _ = tx.send(command);
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Output {
    client: AudioClient,
    render: AudioRenderClient,
    ready: Handle,
}

impl Output {
    fn open(device_id: Option<&str>) -> AppResult<Self> {
        let fail = |e| wasapi_error(e, "opening the device for the translated voice");
        let mut client = match device_id {
            Some(id) => devices::find(id, Direction::Render)?.get_iaudioclient(),
            None => AudioClient::new_default_device_client(Direction::Render),
        }
        .map_err(fail)?;
        let format = WaveFormat::new(32, 32, SampleType::Float, RATE as usize, CHANNELS, None);
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: BUFFER_HNS };
        client.initialize_client(&format, Direction::Render, mode, None).map_err(fail)?;
        let ready = client.set_get_eventhandle().map_err(fail)?;
        let render = client.get_audiorenderclient().map_err(fail)?;
        if let Ok(session) = client.get_audiosessioncontrol() {
            let _ = session.set_display_name("LINGUA voice");
        }
        client.start_stream().map_err(fail)?;
        Ok(Self { client, render, ready })
    }

    fn write(&self, queue: &mut Queue, bytes: &mut Vec<u8>, on_event: &mut impl FnMut(PlayerEvent)) -> AppResult<()> {
        let fail = |e| wasapi_error(e, "playing the translated voice");
        let frames = self.client.get_available_space_in_frames().map_err(fail)? as usize;
        if frames > 0 {
            bytes.clear();
            for sample in queue.fill(frames, on_event) {
                for _ in 0..CHANNELS {
                    bytes.extend_from_slice(&sample.to_le_bytes());
                }
            }
            self.render.write_to_device(bytes, None).map_err(fail)?;
        }
        // A timeout is harmless, a dead device shows up in the next call.
        let _ = self.ready.wait_for_event(100);
        Ok(())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

fn run(
    device_id: Option<String>,
    commands: Receiver<Command>,
    mut on_event: impl FnMut(PlayerEvent),
    ready: SyncSender<AppResult<()>>,
) {
    let _com = ComGuard::new();
    let _priority = crate::process::audio_thread_priority();
    let mut route = match Route::new(Output::open, device_id, &mut on_event) {
        Ok(route) => route,
        Err(error) => return drop(ready.send(Err(error))),
    };
    let _ = ready.send(Ok(()));
    let mut queue = Queue::default();
    let mut bytes = vec![];
    loop {
        loop {
            match commands.try_recv() {
                Ok(Command::Play(line)) => queue.push(line),
                Ok(Command::Stop) => queue.stop(&mut on_event),
                // Comes with every change of a sound setting, mostly with the same device.
                Ok(Command::Device(id)) => {
                    if id.as_deref() != route.chosen() {
                        queue.stop(&mut on_event);
                        route.choose(id, Instant::now(), &mut on_event);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return queue.stop(&mut on_event),
            }
        }
        route.keep_open(Instant::now(), queue.is_idle(), &mut on_event);
        let Some(output) = &route.output else {
            // Without a device the dialogue must not queue up.
            queue.stop(&mut on_event);
            std::thread::sleep(Duration::from_millis(30));
            continue;
        };
        if let Err(error) = output.write(&mut queue, &mut bytes, &mut on_event) {
            route.lost(error, Instant::now(), &mut on_event);
        }
    }
}

struct Active {
    line: VoiceLine,
    stretcher: Stretcher,
    resampler: Resampler,
    /// Samples at the output rate that are ready to play.
    ready: VecDeque<f32>,
    complete: bool,
    played: usize,
}

impl Active {
    fn new(line: VoiceLine) -> Self {
        // Played at a higher rate, speech gets higher and shorter. The stretcher
        // makes up for the length.
        let shift = 2f32.powf(line.pitch / 12.0);
        Self {
            stretcher: Stretcher::new(line.rate, line.speed / shift),
            resampler: Resampler::new(shifted_rate(line.rate, shift), RATE),
            ready: VecDeque::new(),
            complete: false,
            played: 0,
            line,
        }
    }

    fn receive(&mut self, wanted: usize) {
        while !self.complete && self.ready.len() < wanted + FADE {
            let (mut stretched, mut out) = (vec![], vec![]);
            match self.line.audio.try_recv() {
                Ok(chunk) => {
                    self.stretcher.push(&chunk, &mut stretched);
                    self.resampler.process(&stretched, &mut out);
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.stretcher.finish(&mut stretched);
                    self.resampler.process(&stretched, &mut out);
                    self.resampler.finish(&mut out);
                    self.complete = true;
                }
            }
            self.ready.extend(out);
        }
    }

    fn next(&mut self) -> Option<f32> {
        let mut sample = self.ready.pop_front()? * self.line.gain;
        if self.played < FADE {
            sample *= self.played as f32 / FADE as f32;
        }
        if self.complete && self.ready.len() < FADE {
            sample *= self.ready.len() as f32 / FADE as f32;
        }
        self.played += 1;
        Some(sample.clamp(-1.0, 1.0))
    }
}

/// Rounded to 100 Hz, which nobody can hear and which keeps the resampler small.
fn shifted_rate(rate: u32, shift: f32) -> u32 {
    if shift == 1.0 { rate } else { (rate as f32 * shift / 100.0).round() as u32 * 100 }
}

/// Lines in playing order. Independent of any device.
#[derive(Default)]
struct Queue {
    active: Option<Active>,
    waiting: VecDeque<VoiceLine>,
}

impl Queue {
    fn push(&mut self, line: VoiceLine) {
        self.waiting.push_back(line);
    }

    fn is_idle(&self) -> bool {
        self.active.is_none() && self.waiting.is_empty()
    }

    /// Returns `frames` mono samples. Silence stands in for audio that is not there yet.
    fn fill(&mut self, frames: usize, on_event: &mut impl FnMut(PlayerEvent)) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames);
        while out.len() < frames {
            if self.active.is_none() {
                self.active = self.waiting.pop_front().map(Active::new);
            }
            let Some(active) = &mut self.active else { break };
            active.receive(frames - out.len());
            let was_silent = active.played == 0;
            while out.len() < frames
                && let Some(sample) = active.next()
            {
                out.push(sample);
            }
            let id = active.line.id;
            if was_silent && active.played > 0 {
                on_event(PlayerEvent::Started { id });
            }
            if active.complete && active.ready.is_empty() {
                self.active = None;
                on_event(PlayerEvent::Finished { id, completed: true });
            } else if out.len() < frames {
                break; // the provider is still generating
            }
        }
        out.resize(frames, 0.0);
        out
    }

    /// Drops the current line and all waiting ones.
    fn stop(&mut self, on_event: &mut impl FnMut(PlayerEvent)) {
        let lines = self.active.take().map(|a| a.line).into_iter().chain(self.waiting.drain(..));
        for line in lines {
            on_event(PlayerEvent::Finished { id: line.id, completed: false });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::testing::{sine, tone};

    fn line(id: u64, rate: u32, speed: f32) -> (Sender<Vec<f32>>, VoiceLine) {
        let (tx, audio) = channel();
        (tx, VoiceLine { id, rate, audio, speed, pitch: 0.0, gain: 1.0 })
    }

    fn play(queue: &mut Queue, frames: usize) -> (Vec<f32>, Vec<PlayerEvent>) {
        let (mut out, mut events) = (vec![], vec![]);
        while out.len() < frames {
            out.extend(queue.fill(480, &mut |e| events.push(e)));
        }
        (out, events)
    }

    #[test]
    fn plays_lines_in_order_without_overlap() {
        let mut q = Queue::default();
        for id in 1..=2 {
            let (tx, l) = line(id, 24_000, 1.0);
            tx.send(sine(440.0, 0.5, 24_000, 0.25)).unwrap();
            q.push(l);
        }
        let (out, events) = play(&mut q, 48_000);
        let ids: Vec<_> = events
            .iter()
            .map(|e| match e {
                PlayerEvent::Started { id } => ('s', *id),
                PlayerEvent::Finished { id, completed: true } => ('f', *id),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(ids, [('s', 1), ('f', 1), ('s', 2), ('f', 2)]);
        assert!((tone(&out[2_000..10_000], 440.0, RATE) - 0.5).abs() < 0.02);
        assert!(crate::dsp::peak(&out) < 0.52, "lines were mixed");
        assert_eq!(crate::dsp::peak(&out[25_000..]), 0.0);
    }

    #[test]
    fn waits_for_streamed_audio_and_reports_the_start_once() {
        let mut q = Queue::default();
        let (tx, l) = line(7, 16_000, 1.0);
        q.push(l);
        assert_eq!(play(&mut q, 960), (vec![0.0; 960], vec![]));
        tx.send(sine(300.0, 0.4, 16_000, 0.1)).unwrap();
        let (_, events) = play(&mut q, 9_600);
        assert_eq!(events, [PlayerEvent::Started { id: 7 }], "must wait for more audio");
        tx.send(sine(300.0, 0.4, 16_000, 0.1)).unwrap();
        drop(tx);
        let (_, events) = play(&mut q, 9_600);
        assert_eq!(events, [PlayerEvent::Finished { id: 7, completed: true }]);
    }

    #[test]
    fn an_empty_voice_finishes_instead_of_blocking() {
        let mut q = Queue::default();
        let (tx, l) = line(1, 24_000, 1.0);
        drop(tx);
        q.push(l);
        assert_eq!(play(&mut q, 480).1, [PlayerEvent::Finished { id: 1, completed: true }]);
    }

    #[test]
    fn catch_up_speed_shortens_a_line() {
        let seconds = |speed| {
            let mut q = Queue::default();
            let (tx, l) = line(1, 24_000, speed);
            tx.send(sine(200.0, 0.5, 24_000, 1.0)).unwrap();
            drop(tx);
            q.push(l);
            let out = play(&mut q, 72_000).0;
            out.iter().rposition(|s| s.abs() > 0.01).unwrap() as f32 / RATE as f32
        };
        assert!((seconds(1.0) - 1.0).abs() < 0.03);
        assert!((seconds(1.35) - 1.0 / 1.35).abs() < 0.05);
    }

    #[test]
    fn pitch_changes_the_tone_and_not_the_length() {
        let mut q = Queue::default();
        let (tx, mut l) = line(1, 24_000, 1.0);
        l.pitch = 12.0;
        tx.send(sine(220.0, 0.5, 24_000, 1.0)).unwrap();
        drop(tx);
        q.push(l);
        let out = play(&mut q, 72_000).0;
        let seconds = out.iter().rposition(|s| s.abs() > 0.01).unwrap() as f32 / RATE as f32;
        assert!((seconds - 1.0).abs() < 0.05, "{seconds} s");
        let middle = &out[10_000..34_000];
        let (high, low) = (tone(middle, 440.0, RATE), tone(middle, 220.0, RATE));
        assert!(high > 0.3 && low < 0.05, "one octave up: {high} at 440 Hz, {low} at 220 Hz");
    }

    #[test]
    fn stop_reports_every_line() {
        let mut q = Queue::default();
        let keep: Vec<_> = (1..=3)
            .map(|id| {
                let (tx, l) = line(id, 24_000, 1.0);
                q.push(l);
                tx
            })
            .collect();
        play(&mut q, 480);
        let mut events = vec![];
        q.stop(&mut |e| events.push(e));
        assert_eq!(events.len(), 3);
        assert!(q.active.is_none() && q.waiting.is_empty());
        drop(keep);
    }
}
