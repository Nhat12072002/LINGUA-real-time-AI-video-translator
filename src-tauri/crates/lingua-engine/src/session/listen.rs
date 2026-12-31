//! Listens to the captured sound and cuts it into lines of dialogue.
//!
//! Runs on a thread of its own, because audio must never wait for anything.

use super::Session;
use super::write::{Speech, Writer};
use crate::queue::{Heard, HeardKind};
use lingua_audio::capture::{CaptureEvent, CaptureStream};
use lingua_audio::dsp::level::{LevelControl, Meter};
use lingua_audio::dsp::segmenter::{Fresh, SegmentEvent, Segmenter, SegmenterConfig};
use lingua_audio::dsp::{FRAME_LEN, SPEECH_RATE, rms};
use lingua_providers::{Live, VoiceDetector};
use lingua_types::{AppError, AudioLevels, CaptureSource, ErrorCode, LatencyMode, NoticeLevel};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;
use tokio::sync::oneshot;

pub(super) enum Command {
    /// Listen to something else from now on, and say when that is the case.
    Source(CaptureStream, oneshot::Sender<()>),
    /// What LINGUA plays is heard on the device that is open, or not any more.
    OwnVoice {
        is_excluded: bool,
    },
    Tune {
        detector: Box<dyn VoiceDetector>,
        mode: LatencyMode,
    },
    /// Another recogniser writes along, or none.
    Write(Option<Live>),
}

/// Audio behind one update of the meters, 50 ms.
const METER_UPDATE: usize = SPEECH_RATE as usize / 20;
/// Audio behind one bar, 10 ms.
const METER_BAR: usize = SPEECH_RATE as usize / 100;

pub(super) fn spawn(
    session: Arc<Session>,
    stream: CaptureStream,
    detector: Box<dyn VoiceDetector>,
    live: Option<Live>,
) {
    let (sender, commands) = channel();
    *session.ears.lock().unwrap_or_else(|e| e.into_inner()) = Some(sender);
    let mode = session.settings().recognition.latency_mode;
    let shared = session.clone();
    let spawned = std::thread::Builder::new().name("lingua-listen".into()).spawn(move || {
        let mut ears = Ears::new(detector, mode);
        ears.write_with(&shared, live);
        run(&shared, stream, &commands, &mut ears);
        ears.finish(&shared);
        shared.heard.close();
    });
    if let Err(error) = spawned {
        session.heard.close();
        session.fail(AppError::internal(format!("LINGUA could not begin to listen: {error}")));
    }
}

fn run(session: &Arc<Session>, mut stream: CaptureStream, commands: &Receiver<Command>, ears: &mut Ears) {
    while !session.hush.is_cancelled() {
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::Source(next, done) => {
                    ears.start_again(session);
                    session.capture_changed(next.info.clone(), next.control.clone());
                    stream = next;
                    let _ = done.send(());
                }
                Command::OwnVoice { is_excluded } => {
                    session.board.update(|s| {
                        // The device may have been replaced meanwhile.
                        if let Some(capture) = &mut s.capture
                            && matches!(capture.source, CaptureSource::Device { .. })
                        {
                            capture.excludes_own_voice = is_excluded;
                        }
                    });
                    // The open line has it already.
                    if session.hears_itself() {
                        ears.segmenter.discard(&mut ears.events);
                        ears.report(session);
                    }
                }
                Command::Tune { detector, mode } => {
                    ears.interrupt(session);
                    (ears.detector, ears.mode) = (detector, mode);
                    ears.configure();
                }
                Command::Write(live) => ears.write_with(session, live),
            }
        }
        match stream.events.recv_timeout(Duration::from_millis(50)) {
            Ok(CaptureEvent::Audio(samples)) => ears.hear(session, &samples),
            Ok(CaptureEvent::Gap) => ears.start_again(session),
            Ok(CaptureEvent::Interrupted(error)) => {
                ears.interrupt(session);
                session.board.problem("Listening was interrupted", &error);
            }
            Ok(CaptureEvent::Recovered(info)) => {
                session.board.notice(NoticeLevel::Success, "Listening again", format!("Source: {}.", info.label));
                session.capture_changed(info, stream.control.clone());
            }
            Err(RecvTimeoutError::Disconnected) => return ended(session),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn ended(session: &Session) {
    if !session.hush.is_cancelled() {
        session.fail(
            AppError::new(ErrorCode::AudioDeviceLost, "The audio capture ended unexpectedly.")
                .with_hint("Start again, or choose another audio source."),
        );
    }
}

struct Ears {
    detector: Box<dyn VoiceDetector>,
    mode: LatencyMode,
    segmenter: Segmenter,
    writer: Option<Writer>,
    level: LevelControl,
    meter: Meter,
    metered: usize,
    /// Samples that do not fill a frame yet.
    rest: Vec<f32>,
    events: Vec<SegmentEvent>,
    peak: Peak,
    speech: bool,
}

/// What stood out in the open line so far.
#[derive(Default, Clone, Copy)]
struct Peak {
    /// Loudness of the loudest frame, before the level control.
    level: f32,
    /// Certainty of the voice detector in its surest frame.
    certainty: f32,
}

impl Ears {
    fn new(detector: Box<dyn VoiceDetector>, mode: LatencyMode) -> Self {
        Self {
            detector,
            mode,
            segmenter: Segmenter::new(SegmenterConfig::for_mode(mode)),
            writer: None,
            level: LevelControl::default(),
            meter: Meter::new(METER_BAR),
            metered: 0,
            rest: vec![],
            events: vec![],
            peak: Peak::default(),
            speech: false,
        }
    }

    fn hear(&mut self, session: &Session, samples: &[f32]) {
        self.show(session, samples);
        self.rest.extend_from_slice(samples);
        let rest = std::mem::take(&mut self.rest);
        let (frames, left) = rest.as_chunks::<FRAME_LEN>();
        self.rest = left.to_vec();
        for frame in frames {
            let mut frame = *frame;
            let loudness = rms(&frame);
            self.level.process(&mut frame);
            self.speech = self.detector.is_speech(&frame) && !session.hears_itself();
            if self.speech {
                self.peak.level = self.peak.level.max(loudness);
                self.peak.certainty = self.peak.certainty.max(self.detector.certainty());
            }
            self.segmenter.push(&frame, self.speech, &mut self.events);
            session.clock.heard(self.segmenter.now_ms());
            // What ends a line must come before the sound of the next one.
            self.report(session);
            if let Some(writer) = &self.writer
                && let Some(Fresh { index, start_ms, speech_end_ms, samples }) = self.segmenter.fresh()
            {
                let (samples, Peak { level, certainty }) = (samples.to_vec(), self.peak);
                writer.hear(Speech { index, start_ms, speech_end_ms, samples, level, certainty });
            }
        }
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

    /// Passes on what the segmenter has found. A line waits only for somebody who writes it, not
    /// for a draft.
    fn report(&mut self, session: &Session) {
        for event in self.events.drain(..) {
            let heard = heard(event, &mut self.peak);
            match &self.writer {
                Some(writer) if writer.is_draft => {
                    // The end of a line must be known before the last words of its draft arrive.
                    session.hand_over(heard.clone());
                    writer.line(heard);
                }
                Some(writer) => writer.line(heard),
                None => session.hand_over(heard),
            }
        }
    }

    /// Finishes the open line, because what comes next does not belong to it.
    fn interrupt(&mut self, session: &Session) {
        self.segmenter.flush(&mut self.events);
        self.report(session);
        self.detector.reset();
        self.rest.clear();
        self.speech = false;
        session.board.activity(|a| a.hearing_speech = false);
    }

    /// Goes on with sound that starts to count at zero. The session does not.
    fn start_again(&mut self, session: &Session) {
        self.interrupt(session);
        self.segmenter.skip_to(session.clock.now_ms());
    }

    /// Lets another recogniser write along. The one before finishes its lines first. A draft can begin
    /// in the middle of a line, but a line has only one author.
    fn write_with(&mut self, session: &Arc<Session>, live: Option<Live>) {
        let drafts = [self.writer.as_ref().map(|w| w.is_draft), live.as_ref().map(|l| l.is_draft)];
        if drafts.contains(&Some(false)) {
            self.interrupt(session);
        }
        if let Some(writer) = self.writer.take() {
            // It may have found more lines than the ears.
            self.segmenter.count_from(writer.finish());
        }
        self.segmenter.repeat();
        let first = self.segmenter.next_index();
        match live.map(|live| Writer::spawn(session, live, first)).transpose() {
            Ok(writer) => self.writer = writer,
            Err(error) => session.fail(error),
        }
        self.configure();
    }

    fn configure(&mut self) {
        let finds_sentences = self.writer.as_ref().is_some_and(|w| !w.is_draft);
        let config = if finds_sentences { SegmenterConfig::for_live } else { SegmenterConfig::for_mode };
        self.segmenter.set_config(config(self.mode));
    }

    fn finish(&mut self, session: &Session) {
        self.interrupt(session);
        if let Some(writer) = self.writer.take() {
            writer.finish();
        }
        session.ports.events.levels(AudioLevels { peak: 0.0, rms: 0.0, speech: false, bars: vec![] });
    }
}

/// `peak` belongs to the open line. The next one begins with an empty one.
fn heard(event: SegmentEvent, peak: &mut Peak) -> Heard {
    let Peak { level, certainty } = *peak;
    if !matches!(event, SegmentEvent::Preview { .. }) {
        *peak = Peak::default();
    }
    match event {
        SegmentEvent::Preview { index, start_ms, speech_start_ms, speech_end_ms, samples, settled } => Heard {
            index,
            start_ms,
            speech_start_ms,
            speech_end_ms,
            end_ms: start_ms + (samples.len() as i64 * 1000 / SPEECH_RATE as i64),
            samples: samples.into(),
            level,
            certainty,
            kind: HeardKind::Preview { settled },
            written: None,
        },
        SegmentEvent::Finished { index, start_ms, speech_start_ms, speech_end_ms, end_ms, samples, end } => Heard {
            index,
            start_ms,
            speech_start_ms,
            speech_end_ms,
            end_ms,
            samples: samples.into(),
            level,
            certainty,
            kind: HeardKind::Final { end },
            written: None,
        },
        SegmentEvent::Discarded { index } => Heard {
            index,
            start_ms: 0,
            speech_start_ms: 0,
            speech_end_ms: 0,
            end_ms: 0,
            samples: Arc::from([]),
            level: 0.0,
            certainty: 0.0,
            kind: HeardKind::Discarded,
            written: None,
        },
    }
}
