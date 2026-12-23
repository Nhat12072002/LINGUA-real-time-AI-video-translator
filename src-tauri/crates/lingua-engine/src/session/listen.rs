//! Listens to the captured sound and cuts it into lines of dialogue.
//!
//! Runs on a thread of its own, because audio must never wait for anything.

use super::Session;
use crate::queue::{Heard, HeardKind};
use lingua_audio::capture::{CaptureEvent, CaptureStream};
use lingua_audio::dsp::level::{LevelControl, Meter};
use lingua_audio::dsp::segmenter::{SegmentEnd, SegmentEvent, Segmenter, SegmenterConfig};
use lingua_audio::dsp::{FRAME_LEN, SPEECH_RATE, rms};
use lingua_providers::VoiceDetector;
use lingua_types::{AppError, AudioLevels, CaptureSource, ErrorCode, NoticeLevel};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

pub(super) enum Command {
    /// Listen to something else from now on.
    Source(CaptureStream),
    Tune {
        detector: Box<dyn VoiceDetector>,
        config: SegmenterConfig,
    },
}

/// Audio behind one update of the meters, 50 ms.
const METER_UPDATE: usize = SPEECH_RATE as usize / 20;
/// Audio behind one bar, 10 ms.
const METER_BAR: usize = SPEECH_RATE as usize / 100;

pub(super) fn spawn(session: Arc<Session>, stream: CaptureStream, detector: Box<dyn VoiceDetector>) {
    let (sender, commands) = channel();
    *session.ears.lock().unwrap_or_else(|e| e.into_inner()) = Some(sender);
    let config = SegmenterConfig::for_mode(session.settings().recognition.latency_mode);
    let shared = session.clone();
    let spawned = std::thread::Builder::new().name("lingua-listen".into()).spawn(move || {
        let mut ears = Ears::new(detector, config);
        run(&shared, stream, &commands, &mut ears);
        ears.finish(&shared);
        shared.heard.close();
    });
    if let Err(error) = spawned {
        session.heard.close();
        session.fail(AppError::internal(format!("The listening thread could not start: {error}")));
    }
}

fn run(session: &Session, mut stream: CaptureStream, commands: &Receiver<Command>, ears: &mut Ears) {
    while !session.hush.is_cancelled() {
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::Source(next) => {
                    ears.interrupt(session);
                    // The new source starts to count at zero, the session does not.
                    ears.segmenter.skip_to(session.clock.now_ms());
                    session.capture_changed(next.info.clone(), next.control.clone());
                    stream = next;
                }
                Command::Tune { detector, config } => {
                    ears.interrupt(session);
                    ears.tune(detector, config);
                }
            }
        }
        match stream.events.recv_timeout(Duration::from_millis(50)) {
            Ok(CaptureEvent::Audio(samples)) => ears.hear(session, &samples),
            Ok(CaptureEvent::Interrupted(error)) => {
                ears.interrupt(session);
                session.board.problem("Listening was interrupted", &error);
            }
            Ok(CaptureEvent::Recovered(info)) => {
                session.board.notice(NoticeLevel::Success, "Listening again", format!("Source: {}.", info.label));
                session.capture_changed(info, stream.control.clone());
            }
            Ok(CaptureEvent::Ended(error)) => return ended(session, error),
            Err(RecvTimeoutError::Disconnected) => return ended(session, None),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn ended(session: &Session, error: Option<AppError>) {
    if !session.hush.is_cancelled() {
        session.fail(error.unwrap_or_else(|| {
            AppError::new(ErrorCode::AudioDeviceLost, "The audio capture ended unexpectedly.")
                .with_hint("Start again, or choose another audio source.")
        }));
    }
}

struct Ears {
    detector: Box<dyn VoiceDetector>,
    segmenter: Segmenter,
    level: LevelControl,
    meter: Meter,
    metered: usize,
    /// Samples that do not fill a frame yet.
    rest: Vec<f32>,
    events: Vec<SegmentEvent>,
    /// Loudest frame of the open line, before the level control.
    loudest: f32,
    speech: bool,
}

impl Ears {
    fn new(detector: Box<dyn VoiceDetector>, config: SegmenterConfig) -> Self {
        Self {
            detector,
            segmenter: Segmenter::new(config),
            level: LevelControl::default(),
            meter: Meter::new(METER_BAR),
            metered: 0,
            rest: vec![],
            events: vec![],
            loudest: 0.0,
            speech: false,
        }
    }

    fn hear(&mut self, session: &Session, samples: &[f32]) {
        self.show(session, samples);
        self.rest.extend_from_slice(samples);
        let rest = std::mem::take(&mut self.rest);
        let (frames, left) = rest.as_chunks::<FRAME_LEN>();
        self.rest = left.to_vec();
        let is_microphone = matches!(session.settings().audio.source, CaptureSource::Microphone { .. });
        for frame in frames {
            let mut frame = *frame;
            let loudness = rms(&frame);
            self.level.process(&mut frame);
            let own_voice = is_microphone && session.hears_itself();
            self.speech = self.detector.is_speech(&frame) && !own_voice;
            if self.speech {
                self.loudest = self.loudest.max(loudness);
            }
            self.segmenter.push(&frame, self.speech, &mut self.events);
        }
        session.clock.heard(self.segmenter.now_ms());
        self.hand_over(session);
        let hearing = self.segmenter.is_open();
        session.board.activity(|a| a.hearing_speech = hearing);
    }

    /// Feeds the meters of the windows.
    fn show(&mut self, session: &Session, samples: &[f32]) {
        for part in samples.chunks(METER_UPDATE) {
            self.meter.push(part);
            self.metered += part.len();
            if self.metered >= METER_UPDATE {
                self.metered = 0;
                let (peak, rms, bars) = self.meter.take();
                session.ports.events.levels(AudioLevels { peak, rms, speech: self.speech, bars });
            }
        }
    }

    fn hand_over(&mut self, session: &Session) {
        for event in self.events.drain(..) {
            let heard = match event {
                SegmentEvent::Preview { index, start_ms, speech_end_ms, samples, settled } => Heard {
                    index,
                    start_ms,
                    speech_end_ms,
                    end_ms: start_ms + (samples.len() as i64 * 1000 / SPEECH_RATE as i64),
                    samples: samples.into(),
                    level: self.loudest,
                    kind: HeardKind::Preview { settled },
                },
                SegmentEvent::Finished { index, start_ms, speech_end_ms, end_ms, samples, end } => Heard {
                    index,
                    start_ms,
                    speech_end_ms,
                    end_ms,
                    samples: samples.into(),
                    level: std::mem::take(&mut self.loudest),
                    kind: HeardKind::Final { cut: end == SegmentEnd::MaxLength },
                },
                SegmentEvent::Discarded { index } => {
                    self.loudest = 0.0;
                    let now = self.segmenter.now_ms();
                    Heard {
                        index,
                        start_ms: now,
                        speech_end_ms: now,
                        end_ms: now,
                        samples: Arc::from([]),
                        level: 0.0,
                        kind: HeardKind::Discarded,
                    }
                }
            };
            let lost = session.heard.push(heard);
            session.overloaded(&lost);
        }
    }

    /// Finishes the open line, because what comes next does not belong to it.
    fn interrupt(&mut self, session: &Session) {
        self.segmenter.flush(&mut self.events);
        self.hand_over(session);
        self.detector.reset();
        self.rest.clear();
        self.speech = false;
        session.board.activity(|a| a.hearing_speech = false);
    }

    fn tune(&mut self, detector: Box<dyn VoiceDetector>, config: SegmenterConfig) {
        self.detector = detector;
        self.segmenter.set_config(config);
    }

    fn finish(&mut self, session: &Session) {
        self.interrupt(session);
        session.ports.events.levels(AudioLevels { peak: 0.0, rms: 0.0, speech: false, bars: vec![] });
    }
}
