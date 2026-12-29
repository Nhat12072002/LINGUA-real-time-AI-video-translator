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
    Speed(f32),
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

    /// The current line goes on at this speed.
    pub fn set_speed(&self, speed: f32) {
        self.send(Command::Speed(speed));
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
        // The end of a line is still in the buffer. A device that is gone returns an error instead.
        if let Ok(frames) = self.client.get_current_padding() {
            std::thread::sleep(Duration::from_secs_f32(frames as f32 / RATE as f32));
        }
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
                Ok(Command::Speed(speed)) => queue.set_speed(speed),
                Ok(Command::Stop) => queue.stop(&mut on_event),
                // Comes with every change of a sound setting, mostly with the same device.
                Ok(Command::Device(id)) => {
                    if id.as_deref() != route.chosen() {
                        fade_out(&mut queue, route.output.as_ref(), &mut bytes, &mut on_event);
                        route.choose(id, Instant::now(), &mut on_event);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    return fade_out(&mut queue, route.output.as_ref(), &mut bytes, &mut on_event);
                }
            }
        }
        route.keep_open(Instant::now(), queue.is_idle(), &mut on_event);
        let Some(output) = &route.output else {
            // Without a device the dialogue must not queue up.
            queue.stop(&mut on_event);
            queue.tail.clear();
            std::thread::sleep(Duration::from_millis(30));
            continue;
        };
        if let Err(error) = output.write(&mut queue, &mut bytes, &mut on_event) {
            route.lost(error, Instant::now(), &mut on_event);
        }
    }
}

/// Stops the voice on a device that is closed next.
fn fade_out(queue: &mut Queue, output: Option<&Output>, bytes: &mut Vec<u8>, on_event: &mut impl FnMut(PlayerEvent)) {
    queue.stop(on_event);
    if let Some(output) = output {
        // Whether the device still works does not matter any more.
        let _ = output.write(queue, bytes, on_event);
    }
}

struct Active {
    line: VoiceLine,
    /// Played at a higher rate, speech gets higher and shorter. The stretcher makes up for the length.
    shift: f32,
    stretcher: Stretcher,
    resampler: Resampler,
    /// Audio that has arrived. It is made ready bit by bit, so that a new speed is heard at once.
    received: VecDeque<f32>,
    /// Samples at the output rate that are ready to play.
    ready: VecDeque<f32>,
    complete: bool,
    has_started: bool,
    /// How far the voice is faded in, up to `FADE`.
    fade: usize,
}

impl Active {
    fn new(line: VoiceLine) -> Self {
        let shift = 2f32.powf(line.pitch / 12.0);
        Self {
            shift,
            stretcher: Stretcher::new(line.rate, line.speed / shift),
            resampler: Resampler::new(shifted_rate(line.rate, shift), RATE),
            received: VecDeque::new(),
            ready: VecDeque::new(),
            complete: false,
            has_started: false,
            fade: 0,
            line,
        }
    }

    fn set_speed(&mut self, speed: f32) {
        self.stretcher.set_speed(speed / self.shift);
    }

    fn receive(&mut self, wanted: usize) {
        let piece = self.line.rate as usize / 50;
        while !self.complete && self.ready.len() < wanted + FADE {
            if self.received.is_empty() {
                match self.line.audio.try_recv() {
                    Ok(chunk) => self.received = chunk.into(),
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => self.complete = true,
                }
            }
            let (mut stretched, mut out) = (vec![], vec![]);
            let next: Vec<f32> = self.received.drain(..piece.min(self.received.len())).collect();
            self.stretcher.push(&next, &mut stretched);
            if self.complete {
                self.stretcher.finish(&mut stretched);
            }
            self.resampler.process(&stretched, &mut out);
            if self.complete {
                self.resampler.finish(&mut out);
            }
            self.ready.extend(out);
        }
    }

    /// Fades out before the audio ends and in when it begins, because a wave that breaks off clicks.
    /// A provider that is slower than the voice makes such an end in the middle of a line.
    fn next(&mut self) -> Option<f32> {
        let sample = self.ready.pop_front()? * self.line.gain;
        self.fade = (self.fade + 1).min(self.ready.len()).min(FADE);
        Some((sample * self.fade as f32 / FADE as f32).clamp(-1.0, 1.0))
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
    /// The faded end of a line that was stopped.
    tail: Vec<f32>,
}

impl Queue {
    fn push(&mut self, line: VoiceLine) {
        self.waiting.push_back(line);
    }

    /// For the line that is being spoken, or is spoken next.
    fn set_speed(&mut self, speed: f32) {
        match (&mut self.active, self.waiting.front_mut()) {
            (Some(active), _) => active.set_speed(speed),
            (None, Some(line)) => line.speed = speed,
            (None, None) => {}
        }
    }

    fn is_idle(&self) -> bool {
        self.active.is_none() && self.waiting.is_empty() && self.tail.is_empty()
    }

    /// Returns `frames` mono samples. Silence stands in for audio that is not there yet.
    fn fill(&mut self, frames: usize, on_event: &mut impl FnMut(PlayerEvent)) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames);
        out.extend(self.tail.drain(..self.tail.len().min(frames)));
        while out.len() < frames {
            if self.active.is_none() {
                self.active = self.waiting.pop_front().map(Active::new);
            }
            let Some(active) = &mut self.active else { break };
            active.receive(frames - out.len());
            let id = active.line.id;
            if !active.ready.is_empty() && !std::mem::replace(&mut active.has_started, true) {
                on_event(PlayerEvent::Started { id });
            }
            while out.len() < frames
                && let Some(sample) = active.next()
            {
                out.push(sample);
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
        if let Some(mut active) = self.active.take() {
            active.ready.truncate(FADE);
            self.tail.extend(std::iter::from_fn(|| active.next()));
            on_event(PlayerEvent::Finished { id: active.line.id, completed: false });
        }
        for line in self.waiting.drain(..) {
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

    /// The largest step from one sample to the next. A wave that breaks off makes a big one.
    fn roughness(samples: &[f32]) -> f32 {
        samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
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
    fn a_stopped_voice_fades_out_before_the_next_one_begins() {
        // At its loudest after 100 ms.
        let voice = sine(442.5, 0.5, RATE, 0.5);
        let mut q = Queue::default();
        let (mut out, mut events) = (vec![], vec![]);
        for id in 1..=2 {
            q.stop(&mut |event| events.push(event));
            let (tx, l) = line(id, RATE, 1.0);
            tx.send(voice.clone()).unwrap();
            q.push(l);
            let (heard, news) = play(&mut q, 4_800);
            out.extend(heard);
            events.extend(news);
        }
        assert!(out[4_799] > 0.45 && crate::dsp::peak(&out[5_000..]) > 0.45);
        assert!(roughness(&out) < 1.2 * roughness(&voice), "the voice clicks");
        let stopped = PlayerEvent::Finished { id: 1, completed: false };
        assert_eq!(events, [PlayerEvent::Started { id: 1 }, stopped, PlayerEvent::Started { id: 2 }]);
    }

    #[test]
    fn a_gap_in_a_streamed_voice_does_not_click() {
        // At its loudest where it is cut into two parts.
        let voice = sine(442.5, 0.5, RATE, 0.2);
        let mut q = Queue::default();
        let (tx, l) = line(1, RATE, 1.0);
        q.push(l);
        let mut out = vec![];
        for part in voice.chunks(4_800) {
            tx.send(part.to_vec()).unwrap();
            out.extend(play(&mut q, 5_760).0);
        }
        assert_eq!(crate::dsp::peak(&out[4_800..5_760]), 0.0);
        assert!(crate::dsp::peak(&out[5_760..]) > 0.45, "the voice goes on as loud as before");
        assert!(roughness(&out) < 1.2 * roughness(&voice), "the voice clicks");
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
    fn a_line_gets_faster_while_it_is_spoken() {
        // The whole line has arrived at once, as from a voice on this computer.
        let voice = sine(200.0, 0.5, 24_000, 3.0);
        let mut q = Queue::default();
        let (tx, l) = line(1, 24_000, 1.0);
        tx.send(voice.clone()).unwrap();
        drop(tx);
        q.push(l);
        let mut out = play(&mut q, RATE as usize).0;
        q.set_speed(1.35);
        out.extend(play(&mut q, 3 * RATE as usize).0);
        let seconds = out.iter().rposition(|s| s.abs() > 0.01).unwrap() as f32 / RATE as f32;
        assert!((seconds - (1.0 + 2.0 / 1.35)).abs() < 0.06, "{seconds} s");
        assert!(roughness(&out) < 1.3 * roughness(&sine(200.0, 0.5, RATE, 0.1)), "the voice clicks");

        // A speed that comes before the first sound counts from the beginning.
        let (tx, l) = line(2, 24_000, 1.0);
        tx.send(voice).unwrap();
        drop(tx);
        q.push(l);
        q.set_speed(1.5);
        let out = play(&mut q, 3 * RATE as usize).0;
        let seconds = out.iter().rposition(|s| s.abs() > 0.01).unwrap() as f32 / RATE as f32;
        assert!((seconds - 2.0).abs() < 0.06, "{seconds} s");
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
