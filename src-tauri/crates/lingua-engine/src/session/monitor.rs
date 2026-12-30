//! Measures the session once per second.

use super::{LESS_WORK, Session};
use crate::metrics::ResourceMeter;
use crate::network;
use lingua_audio::capture::CaptureControl;
use lingua_types::{
    AppError, AppEvent, EngineMetrics, ErrorCode, NetworkState, TranscriptionStatus, TranslationStatus, VoiceStatus,
};
use std::sync::Arc;
use std::time::Duration;

/// The capture that the session listens to, and the sound that never reached the ears.
#[derive(Default)]
pub(super) struct Capture {
    pub control: Option<Arc<CaptureControl>>,
    /// What this capture had lost when somebody asked the last time.
    known: Duration,
    /// What the captures before have lost since then.
    rest: Duration,
}

impl Capture {
    /// What a new capture has lost so far does not count: it opens while the models are still loading, or while the
    /// one before is still heard.
    pub fn follow(&mut self, control: Arc<CaptureControl>) {
        if self.control.as_ref().is_some_and(|current| Arc::ptr_eq(current, &control)) {
            return;
        }
        self.rest = self.take_lost();
        self.known = control.lost();
        self.control = Some(control);
    }

    /// How much sound was lost since the last call.
    fn take_lost(&mut self) -> Duration {
        let lost = self.control.as_ref().map_or(Duration::ZERO, |control| control.lost());
        let news = lost.saturating_sub(std::mem::replace(&mut self.known, lost));
        std::mem::take(&mut self.rest) + news
    }
}

pub(super) async fn run(session: Arc<Session>) {
    let mut meter = ResourceMeter::default();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let is_over = tokio::select! {
            _ = session.hush.cancelled() => true,
            _ = tick.tick() => false,
        };
        report_lost_sound(&session);
        if is_over {
            return;
        }
        // Looking at every process takes some milliseconds.
        let measured = tokio::task::spawn_blocking(move || {
            let usage = meter.sample();
            (meter, usage, network::is_connected())
        });
        let Ok((back, (cpu_percent, memory_mb), connected)) = measured.await else { return };
        meter = back;
        let metrics = metrics(&session, cpu_percent, memory_mb, connected);
        session.ports.events.event(AppEvent::Metrics { metrics });
    }
}

/// Words that were not heard leave no trace among the lines, so nobody would know that they are missing.
fn report_lost_sound(session: &Session) {
    let lost = session.capture().take_lost();
    if lost.is_zero() {
        return;
    }
    tracing::warn!(lost_ms = lost.as_millis() as u64, "sound was lost, because the analysis fell behind");
    let error = AppError::new(ErrorCode::Timeout, "Some words may be missing, because the computer was too busy.")
        .with_hint(LESS_WORK);
    session.board.problem_once("LINGUA did not hear everything", &error);
}

fn metrics(session: &Session, cpu_percent: f32, memory_mb: u32, connected: bool) -> EngineMetrics {
    let status = session.board.status();
    let network = match (network::is_needed(&status), connected && !status.offline) {
        (false, _) => NetworkState::NotNeeded,
        (true, true) => NetworkState::Online,
        (true, false) => NetworkState::Offline,
    };
    let (mut waiting_translation, mut waiting_voice) = (0, 0);
    // Older lines are finished long ago.
    for line in session.book().lines.values().rev().take(100) {
        let done = line.transcription_status != TranscriptionStatus::Partial;
        let waits = matches!(line.translation_status, TranslationStatus::Pending | TranslationStatus::Draft);
        waiting_translation += u32::from(done && waits);
        waiting_voice += u32::from(matches!(line.voice_status, VoiceStatus::Pending | VoiceStatus::Ready));
    }
    let stats = session.stats();
    EngineMetrics {
        recognition: stats.recognition.snapshot(),
        translation: stats.translation.snapshot(),
        voice: stats.voice.snapshot(),
        live_text: stats.live_text.snapshot(),
        subtitle_delay: stats.subtitle_delay.snapshot(),
        voice_delay: stats.voice_delay.snapshot(),
        audio_buffer_ms: session.heard.waiting_ms(),
        waiting_recognition: session.heard.waiting() as u32,
        waiting_translation,
        waiting_voice,
        dropped_lines: stats.dropped_lines,
        dropped_voices: stats.dropped_voices,
        cpu_percent,
        memory_mb,
        network,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_audio::capture::CaptureStream;
    use lingua_types::{CaptureInfo, CaptureSource};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A capture that nobody listens to, and a function that lets it lose sound until so many milliseconds are gone.
    fn unheard() -> (CaptureStream, impl Fn(u64)) {
        let wanted_ms = Arc::new(AtomicU64::new(0));
        let shared = wanted_ms.clone();
        let stream = CaptureStream::spawn(move |mut out, control, ready| {
            ready.send(Ok(CaptureInfo {
                source: CaptureSource::System,
                label: "test".into(),
                excludes_own_voice: true,
                warning: None,
            }));
            while !control.is_stopped() {
                if control.lost() < Duration::from_millis(shared.load(Ordering::Relaxed)) {
                    out.audio(vec![0.1; 16]);
                } else {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        })
        .unwrap();
        let control = stream.control.clone();
        let lose = move |until_ms| {
            wanted_ms.store(until_ms, Ordering::Relaxed);
            while control.lost() < Duration::from_millis(until_ms) {
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        (stream, lose)
    }

    #[test]
    fn sound_counts_as_lost_once_and_only_while_somebody_listens() {
        let ms = Duration::from_millis;
        let mut capture = Capture::default();
        let (first, lose_first) = unheard();
        lose_first(30);
        capture.follow(first.control.clone());
        assert_eq!(capture.take_lost(), ms(0), "the models were still loading");
        lose_first(80);
        assert_eq!(capture.take_lost(), ms(50));
        assert_eq!(capture.take_lost(), ms(0));

        // The device was gone for a moment.
        lose_first(100);
        capture.follow(first.control.clone());
        assert_eq!(capture.take_lost(), ms(20));

        // The user listens to something else, and then to something else again.
        let (second, lose_second) = unheard();
        lose_second(40);
        lose_first(107);
        capture.follow(second.control.clone());
        let (third, lose_third) = unheard();
        lose_third(60);
        lose_second(45);
        capture.follow(third.control.clone());
        lose_third(61);
        // Nobody listens to these any more.
        lose_first(500);
        lose_second(500);
        assert_eq!(capture.take_lost(), ms(7 + 5 + 1));
    }
}
