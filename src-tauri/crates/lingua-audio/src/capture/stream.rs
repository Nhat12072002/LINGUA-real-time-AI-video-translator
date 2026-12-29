use crate::dsp::SPEECH_RATE;
use lingua_types::{AppError, AppResult, CaptureInfo, ErrorCode};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum CaptureEvent {
    /// 16 kHz mono. Consecutive blocks form one timeline without gaps: when
    /// Windows delivers nothing, the missing time arrives as silence.
    Audio(Vec<f32>),
    /// Too much time is missing for silence, mostly because the computer has slept. What comes next
    /// is from now.
    Gap,
    /// The device or application is gone. Capture keeps trying.
    Interrupted(AppError),
    /// Capture works again after an interruption or a change of source.
    Recovered(CaptureInfo),
}

/// Values shared with a running capture.
#[derive(Debug)]
pub struct CaptureControl {
    stop: AtomicBool,
    /// See [`CaptureStream::begin`].
    begins: AtomicBool,
    /// Gain as `f32` bits. See [`CaptureControl::set_makeup_gain`].
    makeup: AtomicU32,
    /// Samples that found no room in the queue.
    lost: AtomicU64,
}

impl Default for CaptureControl {
    fn default() -> Self {
        Self {
            stop: AtomicBool::new(false),
            begins: AtomicBool::new(false),
            makeup: AtomicU32::new(1f32.to_bits()),
            lost: AtomicU64::new(0),
        }
    }
}

impl CaptureControl {
    /// Loopback hears an application after its Windows volume. While LINGUA has
    /// turned the original down, this inverse gain gives the recogniser the full
    /// signal back.
    pub fn set_makeup_gain(&self, gain: f32) {
        self.makeup.store(gain.to_bits(), Ordering::Relaxed);
    }

    pub fn makeup_gain(&self) -> f32 {
        f32::from_bits(self.makeup.load(Ordering::Relaxed))
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// How much sound was thrown away since the capture was opened, because the analysis fell behind.
    pub fn lost(&self) -> Duration {
        length(self.lost.load(Ordering::Relaxed))
    }
}

/// Time that so many samples take.
fn length(samples: u64) -> Duration {
    Duration::from_micros(samples * 1_000_000 / SPEECH_RATE as u64)
}

/// A running capture. Dropping it stops the thread and waits for the device to be released.
pub struct CaptureStream {
    pub info: CaptureInfo,
    pub events: Receiver<CaptureEvent>,
    pub control: Arc<CaptureControl>,
    thread: Option<JoinHandle<()>>,
}

/// Upper limit of audio that waits for analysis. More than this is dropped,
/// so memory stays bounded when the computer cannot keep up.
const QUEUE_BLOCKS: usize = 400;

/// Opening a device takes milliseconds. A driver that needs longer is stuck.
const OPEN_TIMEOUT: Duration = Duration::from_secs(8);

/// Reports to [`CaptureStream::spawn`] whether the source could be opened.
pub struct Ready(SyncSender<AppResult<CaptureInfo>>);

impl Ready {
    pub fn send(self, result: AppResult<CaptureInfo>) {
        let _ = self.0.send(result);
    }
}

impl CaptureStream {
    /// Runs `body` on a new thread and waits until it reported [`Ready`], so a
    /// device problem is an error of START and not a surprise later.
    /// The body must return soon after `control.is_stopped()`.
    pub fn spawn(body: impl FnOnce(CaptureOutput, Arc<CaptureControl>, Ready) + Send + 'static) -> AppResult<Self> {
        let (tx, events) = sync_channel(QUEUE_BLOCKS);
        let (ready_tx, ready) = sync_channel(1);
        let control = Arc::new(CaptureControl::default());
        let output = CaptureOutput { tx, control: control.clone(), clock: None };
        let shared = control.clone();
        let thread = std::thread::Builder::new()
            .name("lingua-capture".into())
            .spawn(move || body(output, shared, Ready(ready_tx)))
            .map_err(|e| AppError::internal(format!("The capture thread could not start: {e}")))?;
        match ready.recv_timeout(OPEN_TIMEOUT) {
            Ok(Ok(info)) => Ok(Self { info, events, control, thread: Some(thread) }),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                control.stop();
                Err(AppError::new(ErrorCode::Timeout, "The audio device did not respond.")
                    .with_hint("Reconnect the device or choose another one."))
            }
        }
    }

    /// Forgets what was heard so far. The timeline begins now.
    pub fn begin(&self) {
        self.control.begins.store(true, Ordering::Relaxed);
        while let Ok(CaptureEvent::Audio(_)) = self.events.try_recv() {}
    }
}

impl Drop for CaptureStream {
    fn drop(&mut self) {
        self.control.stop();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Sending side, owned by the capture thread.
pub struct CaptureOutput {
    tx: SyncSender<CaptureEvent>,
    control: Arc<CaptureControl>,
    /// Starts with the first call, so the time to open a device is not a gap.
    clock: Option<Clock>,
}

impl CaptureOutput {
    pub fn audio(&mut self, samples: Vec<f32>) {
        let count = samples.len() as u64;
        if !self.send(samples) {
            // The timeline misses it now, so silence takes its place later.
            self.control.lost.fetch_add(count, Ordering::Relaxed);
        }
    }

    /// The result is false when the queue has no room.
    fn send(&mut self, samples: Vec<f32>) -> bool {
        let count = samples.len() as u64;
        if count == 0 {
            return true;
        }
        if let Err(TrySendError::Full(_)) = self.tx.try_send(CaptureEvent::Audio(samples)) {
            return false;
        }
        self.clock().sent += count;
        true
    }

    /// Sends silence for time in which the device delivered nothing. After a very long time the
    /// timeline starts again instead, and the result is true.
    pub fn fill_gap(&mut self) -> bool {
        self.fill_until(Instant::now())
    }

    fn fill_until(&mut self, now: Instant) -> bool {
        let missing = self.clock().missing(now);
        if missing > LONGEST_FILL {
            self.clock = None;
            self.event(CaptureEvent::Gap);
            return true;
        }
        // Without room for it, the next call tries again. It is not lost sound, because nothing was heard.
        self.send(vec![0.0; (missing.as_secs_f64() * SPEECH_RATE as f64) as usize]);
        false
    }

    fn clock(&mut self) -> &mut Clock {
        if self.control.begins.swap(false, Ordering::Relaxed) {
            self.clock = None;
        }
        self.clock.get_or_insert_with(Clock::start)
    }

    /// Waits for room, because the receiver must not miss these. Gives up once
    /// the capture is being stopped, so stopping can never hang.
    pub fn event(&self, mut event: CaptureEvent) {
        while let Err(TrySendError::Full(back)) = self.tx.try_send(event) {
            if self.control.is_stopped() {
                return;
            }
            event = back;
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Compares delivered audio with real time.
struct Clock {
    started: Instant,
    sent: u64,
}

/// Normal scheduling jitter that is not treated as a gap.
const TOLERANCE: Duration = Duration::from_millis(250);
/// Longest gap that becomes silence. A longer one means that the computer has slept.
const LONGEST_FILL: Duration = Duration::from_secs(5);

impl Clock {
    fn start() -> Self {
        Self { started: Instant::now(), sent: 0 }
    }

    fn missing(&self, now: Instant) -> Duration {
        let behind = now.duration_since(self.started).saturating_sub(length(self.sent));
        if behind > TOLERANCE { behind - TOLERANCE / 2 } else { Duration::ZERO }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::CaptureSource;

    fn info() -> CaptureInfo {
        CaptureInfo { source: CaptureSource::System, label: "test".into(), excludes_own_voice: true, warning: None }
    }

    /// Both ends of a capture that runs on no thread.
    fn capture() -> (CaptureOutput, CaptureStream) {
        let (tx, events) = sync_channel(QUEUE_BLOCKS);
        let control = Arc::new(CaptureControl::default());
        let output = CaptureOutput { tx, control: control.clone(), clock: None };
        (output, CaptureStream { info: info(), events, control, thread: None })
    }

    /// Lengths of the blocks in milliseconds. `None` is a gap.
    fn heard(stream: &CaptureStream) -> Vec<Option<usize>> {
        let length = |event| match event {
            CaptureEvent::Audio(samples) => Some(samples.len() / 16),
            CaptureEvent::Gap => None,
            other => panic!("{other:?}"),
        };
        stream.events.try_iter().map(length).collect()
    }

    #[test]
    fn gaps_become_silence_and_jitter_does_not() {
        let mut clock = Clock::start();
        let at = |ms| clock.started + Duration::from_millis(ms);
        assert_eq!(clock.missing(at(200)), Duration::ZERO);
        assert_eq!(clock.missing(at(525)), Duration::from_millis(400));
        clock.sent = 16_000;
        assert_eq!(clock.missing(clock.started + Duration::from_millis(1_100)), Duration::ZERO);
        // Ahead of real time is fine as well.
        assert_eq!(clock.missing(clock.started), Duration::ZERO);
    }

    #[test]
    fn a_computer_that_slept_does_not_hear_hours_of_silence() {
        let (mut out, stream) = capture();
        out.audio(vec![0.1; 160]);
        let start = Instant::now();
        assert!(!out.fill_until(start + Duration::from_secs(3)));
        let blocks = heard(&stream);
        assert!(matches!(blocks[..], [Some(10), Some(2_800..2_900)]), "{blocks:?}");

        assert!(out.fill_until(start + Duration::from_secs(3_600)));
        assert!(!out.fill_gap(), "the timeline has started again");
        out.audio(vec![0.1; 160]);
        assert_eq!(heard(&stream), [None, Some(10)]);
    }

    #[test]
    fn silence_takes_the_place_of_audio_that_did_not_fit_into_the_queue() {
        let (mut out, stream) = capture();
        let start = Instant::now();
        (0..QUEUE_BLOCKS + 100).for_each(|_| out.audio(vec![0.1; 160]));
        assert_eq!(heard(&stream).len(), QUEUE_BLOCKS);
        out.fill_until(start + Duration::from_millis(QUEUE_BLOCKS as u64 * 10 + 1_000));
        let blocks = heard(&stream);
        assert!(matches!(blocks[..], [Some(800..900)]), "{blocks:?}");
    }

    #[test]
    fn what_did_not_fit_into_the_queue_is_counted_as_time() {
        let (mut out, stream) = capture();
        let start = Instant::now();
        (0..QUEUE_BLOCKS).for_each(|_| out.audio(vec![0.1; 160]));
        assert_eq!(stream.control.lost(), Duration::ZERO);
        // The blocks of a device can have any length.
        out.audio(vec![0.1; 160]);
        out.audio(vec![0.1; 800]);
        assert_eq!(stream.control.lost(), Duration::from_millis(60));

        // The silence for a pause of the device finds no room either, as often as it is tried.
        let later = start + Duration::from_millis(QUEUE_BLOCKS as u64 * 10 + 1_000);
        (0..3).for_each(|_| assert!(!out.fill_until(later)));
        assert_eq!(stream.control.lost(), Duration::from_millis(60), "silence is no lost sound");
        assert_eq!(heard(&stream).len(), QUEUE_BLOCKS);
        out.fill_until(later);
        assert_eq!(heard(&stream).len(), 1);
    }

    #[test]
    fn the_time_before_the_session_does_not_count() {
        let (mut out, stream) = capture();
        out.audio(vec![0.1; 160]);
        out.clock().started -= Duration::from_secs(3);
        stream.begin();
        out.fill_gap();
        assert_eq!(heard(&stream), []);
    }

    #[test]
    fn a_slow_receiver_limits_memory_and_stop_still_works() {
        let stream = CaptureStream::spawn(|mut out, control, ready| {
            ready.send(Ok(info()));
            while !control.is_stopped() {
                out.audio(vec![0.0; 16]);
                if control.lost() > Duration::from_millis(10) {
                    // The queue is full now, so this waits until the stop.
                    out.event(CaptureEvent::Gap);
                }
            }
        })
        .unwrap();
        while stream.control.lost() < Duration::from_millis(11) {
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(stream); // must not hang
    }

    #[test]
    fn a_failed_open_is_an_error_of_start() {
        let result = CaptureStream::spawn(|_, _, ready| {
            ready.send(Err(AppError::new(ErrorCode::NoAudioDevice, "none")));
        });
        assert_eq!(result.err().unwrap().code, ErrorCode::NoAudioDevice);
    }
}
