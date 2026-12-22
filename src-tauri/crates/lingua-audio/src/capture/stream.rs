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
    /// The device or application is gone. Capture keeps trying.
    Interrupted(AppError),
    /// Capture works again after an interruption or a change of source.
    Recovered(CaptureInfo),
    /// Capture ended for good.
    Ended(Option<AppError>),
}

/// Values shared with a running capture.
#[derive(Debug)]
pub struct CaptureControl {
    stop: AtomicBool,
    /// Gain as `f32` bits. See [`CaptureControl::set_makeup_gain`].
    makeup: AtomicU32,
    dropped_blocks: AtomicU64,
}

impl Default for CaptureControl {
    fn default() -> Self {
        Self { stop: AtomicBool::new(false), makeup: AtomicU32::new(1f32.to_bits()), dropped_blocks: AtomicU64::new(0) }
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

    /// Blocks lost because the analysis fell behind.
    pub fn dropped_blocks(&self) -> u64 {
        self.dropped_blocks.load(Ordering::Relaxed)
    }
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
    pub fn spawn(
        body: impl FnOnce(CaptureOutput, Arc<CaptureControl>, Ready) + Send + 'static,
    ) -> AppResult<Self> {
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
        if samples.is_empty() {
            return;
        }
        self.clock.get_or_insert_with(Clock::start).sent += samples.len() as u64;
        if let Err(TrySendError::Full(_)) = self.tx.try_send(CaptureEvent::Audio(samples)) {
            self.control.dropped_blocks.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Sends silence for time in which the device delivered nothing.
    pub fn fill_gap(&mut self) {
        let missing = self.clock.get_or_insert_with(Clock::start).missing(Instant::now());
        if missing > 0 {
            self.audio(vec![0.0; missing]);
        }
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
/// Longest silence sent at once. The rest follows with the next calls.
const LONGEST_FILL: usize = SPEECH_RATE as usize;

impl Clock {
    fn start() -> Self {
        Self { started: Instant::now(), sent: 0 }
    }

    fn missing(&self, now: Instant) -> usize {
        let elapsed = now.duration_since(self.started);
        let sent = Duration::from_micros(self.sent * 1_000_000 / SPEECH_RATE as u64);
        match elapsed.checked_sub(sent) {
            Some(behind) if behind > TOLERANCE => {
                let fill = behind - TOLERANCE / 2;
                ((fill.as_micros() as u64 * SPEECH_RATE as u64 / 1_000_000) as usize).min(LONGEST_FILL)
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::CaptureSource;

    fn info() -> CaptureInfo {
        CaptureInfo { source: CaptureSource::System, label: "test".into(), excludes_own_voice: true, warning: None }
    }

    #[test]
    fn gaps_become_silence_and_jitter_does_not() {
        let mut clock = Clock::start();
        let at = |ms| clock.started + Duration::from_millis(ms);
        assert_eq!(clock.missing(at(200)), 0);
        assert_eq!(clock.missing(at(525)), 400 * 16);
        assert_eq!(clock.missing(at(60_000)), LONGEST_FILL);
        clock.sent = 16_000;
        assert_eq!(clock.missing(clock.started + Duration::from_millis(1_100)), 0);
        // Ahead of real time is fine as well.
        assert_eq!(clock.missing(clock.started), 0);
    }

    #[test]
    fn a_slow_receiver_limits_memory_and_stop_still_works() {
        let stream = CaptureStream::spawn(|mut out, control, ready| {
            ready.send(Ok(info()));
            while !control.is_stopped() {
                out.audio(vec![0.0; 16]);
                if control.dropped_blocks() > 10 {
                    // The queue is full now, so this waits until the stop.
                    out.event(CaptureEvent::Ended(None));
                }
            }
        })
        .unwrap();
        while stream.control.dropped_blocks() < 11 {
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
