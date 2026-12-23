//! Measures the session once per second.

use super::Session;
use crate::metrics::ResourceMeter;
use crate::network;
use lingua_types::{AppEvent, EngineMetrics, NetworkState, TranscriptionStatus, TranslationStatus, VoiceStatus};
use std::sync::Arc;
use std::time::Duration;

pub(super) async fn run(session: Arc<Session>) {
    let mut meter = ResourceMeter::default();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = session.hush.cancelled() => return,
            _ = tick.tick() => {}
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

fn metrics(session: &Session, cpu_percent: f32, memory_mb: u32, connected: bool) -> EngineMetrics {
    let status = session.board.status();
    let needs_network = [&status.recognition, &status.translation, &status.speech]
        .into_iter()
        .any(|s| s.as_ref().is_some_and(|s| !s.is_local));
    let network = match (needs_network, connected && !status.offline) {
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
