//! The whole pipeline with fake devices and fake providers.

use super::*;
use crate::testing::{Dialogue, FakeWriter, Fakes, Take, Take::*, eventually, problem};
use lingua_audio::playback::PlayerEvent;
use lingua_audio::volume::VolumeTarget;
use lingua_types::{
    CaptureSource, ErrorCode, Gender, LanguageGuess, LatencyMode, LocalModelKind, OperatingMode, OriginalAudio,
    OutputFeatures, PreviewState, StageLatency, TranscriptionStatus, TranslationStatus, VoiceRef, VoiceStatus,
};
use std::sync::atomic::Ordering;
use std::time::Instant;

fn settings(voice: bool) -> Settings {
    let mut s = Settings::default();
    s.recognition.source_language = Some("en".into());
    s.recognition.live_preview = false;
    s.features.voice = voice;
    // A busy computer must not make the tests drop lines.
    s.dubbing.max_lag_ms = 60_000;
    s
}

fn engine(takes: &[Take], settings: Settings) -> (Engine, Fakes) {
    let (fakes, ports) = Fakes::new(takes);
    (Engine::new(ports, settings, vec![]), fakes)
}

/// Presses START and goes on at once.
fn begin(engine: &Engine) -> tokio::task::JoinHandle<AppResult<EngineStatus>> {
    let engine = engine.clone();
    tokio::spawn(async move { engine.start().await })
}

fn done(engine: &Engine, count: usize) -> bool {
    engine.segments().iter().filter(|l| l.translation_status == TranslationStatus::Done).count() >= count
}

fn texts(engine: &Engine) -> Vec<String> {
    engine.segments().into_iter().map(|l| l.original_text).collect()
}

/// The user corrects the line at this place.
fn correct(engine: &Engine, at: usize, original: Option<&str>, translated: Option<&str>) -> TranscriptSegment {
    let patch = SegmentPatch {
        original_text: original.map(Into::into),
        translated_text: translated.map(Into::into),
        speaker_id: None,
    };
    engine.edit(&engine.segments()[at].id, &patch).unwrap()
}

const LINE: [Take; 2] = [Speech(1_600), Silence(800)];

#[tokio::test(flavor = "multi_thread")]
async fn a_dialogue_becomes_translated_lines() {
    let (engine, fakes) = engine(&[LINE, LINE].concat(), settings(false));
    fakes.say(&["Where have you been?", "[door slams] I missed the bus."]);
    let status = engine.start().await.unwrap();
    assert_eq!(status.state, EngineState::Listening);
    assert_eq!(status.capture.unwrap().label, "Test sound");
    eventually("two translated lines", || done(&engine, 2)).await;
    engine.stop().await;

    let lines = engine.segments();
    assert_eq!(texts(&engine), ["Where have you been?", "I missed the bus."]);
    assert_eq!(lines[1].translated_text.as_deref(), Some("Tongue:vi: I missed the bus."));
    assert!(lines[0].end_ms <= lines[1].start_ms && lines[0].end_ms > 1_500);
    assert!(lines.iter().all(|l| l.latency.subtitle_delay_ms.is_some() && l.voice_status == VoiceStatus::Off));

    // The second line was translated with the first one as context.
    let requests = fakes.script.translated.lock().unwrap();
    assert_eq!(requests[1].context[0].translation.as_deref(), Some("Tongue:vi: Where have you been?"));

    // Everything was stored, the last state included.
    let stored = fakes.recorder.stored.lock().unwrap();
    assert_eq!(stored.iter().rfind(|l| l.id == lines[1].id), lines.last());
    let sessions = fakes.recorder.sessions.lock().unwrap();
    assert_eq!((sessions.len(), sessions[1].segment_count, sessions[1].word_count), (2, 2, 8));
    assert!(sessions[1].ended_at.is_some());
    assert_eq!(engine.status().state, EngineState::Idle);
    assert_eq!(fakes.sound.running.load(Ordering::Relaxed), 0, "the device was not released");
    assert_eq!(fakes.recorder.activity(), Default::default());
    assert!(fakes.recorder.levels.load(Ordering::Relaxed) > 20);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mode_decides_how_many_lines_a_translator_reads_along() {
    for (mode, count) in [(LatencyMode::LowLatency, 1), (LatencyMode::Balanced, 2), (LatencyMode::Accuracy, 4)] {
        let mut s = settings(false);
        s.recognition.latency_mode = mode;
        s.translation.context_lines = 2;
        let (engine, fakes) = engine(&[LINE; 5].concat(), s);
        engine.start().await.unwrap();
        eventually("five lines", || done(&engine, 5)).await;
        assert_eq!(fakes.script.translated.lock().unwrap()[4].context.len(), count, "{mode:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn revisions_only_grow() {
    let (engine, fakes) = engine(&[LINE, LINE, LINE].concat(), settings(true));
    engine.start().await.unwrap();
    eventually("three lines", || done(&engine, 3)).await;
    engine.stop().await;
    let mut last = std::collections::HashMap::new();
    for line in fakes.recorder.segments() {
        if let Some(before) = last.insert(line.id.clone(), line.revision) {
            assert!(line.revision > before, "revision {} after {before}", line.revision);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_becomes_the_finished_line() {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(&[Speech(1_500), Gate, Speech(1_500), Silence(800)], s);
    engine.start().await.unwrap();
    eventually("a preview", || !engine.segments().is_empty()).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    let shown = fakes.recorder.segments();
    assert_eq!(
        (shown[0].original_text.as_str(), shown[0].transcription_status),
        ("so far", TranscriptionStatus::Partial)
    );
    assert_eq!(engine.segments().len(), 1);
    assert_eq!(shown[0].id, engine.segments()[0].id, "the line must not jump to another place");
    let stored = fakes.recorder.stored.lock().unwrap();
    assert!(stored.iter().all(|l| l.transcription_status == TranscriptionStatus::Final), "a preview was stored");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_without_words_disappears() {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(&[Speech(1_500), Gate, Silence(800)], s);
    fakes.say(&["[Music]"]);
    engine.start().await.unwrap();
    eventually("a preview", || !engine.segments().is_empty()).await;
    fakes.sound.go_on();
    eventually("the preview is taken back", || !fakes.recorder.removed().is_empty()).await;
    assert!(engine.segments().is_empty());
    engine.stop().await;
    assert!(fakes.recorder.stored.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_nobody_has_said_are_left_out() {
    let (engine, fakes) = engine(&[LINE, LINE, LINE].concat(), settings(false));
    *fakes.script.speech.lock().unwrap() = [6.0, -6.0].into();
    fakes.say(&["Where have you been?", "Yeah.", "I missed the bus."]);
    engine.start().await.unwrap();
    eventually("two translated lines", || done(&engine, 2)).await;
    engine.stop().await;
    assert_eq!(texts(&engine), ["Where have you been?", "I missed the bus."]);
    let requests = fakes.script.translated.lock().unwrap();
    assert!(requests.iter().all(|r| r.text != "Yeah." && r.context.iter().all(|line| line.original != "Yeah.")));
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_nobody_has_said_never_appear() {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(&[Speech(1_500), Gate, Silence(800)], s);
    *fakes.script.speech.lock().unwrap() = [-6.0; 50].into();
    engine.start().await.unwrap();
    eventually("a preview", || fakes.script.previews.load(Ordering::Relaxed) > 0).await;
    fakes.sound.go_on();
    eventually("a finished line", || fakes.script.recognised.load(Ordering::Relaxed) > 0).await;
    engine.stop().await;
    assert!(fakes.recorder.segments().is_empty(), "{:?}", fakes.recorder.segments());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_waits_until_somebody_clearly_speaks() {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(&[Speech(1_500), Gate, Silence(800)], s);
    // Enough for a finished line, and too little for words that could vanish again.
    *fakes.script.speech.lock().unwrap() = [-2.0; 50].into();
    engine.start().await.unwrap();
    eventually("a preview", || fakes.script.previews.load(Ordering::Relaxed) > 0).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    engine.stop().await;
    let lines = fakes.recorder.segments();
    assert!(lines.iter().all(|line| line.transcription_status != TranscriptionStatus::Partial), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_line_counts_when_nobody_can_judge_it() {
    let (engine, fakes) = engine(&LINE, settings(false));
    fakes.script.no_judge.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("a translated line", || done(&engine, 1)).await;
    assert!(fakes.recorder.notices().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_is_recognised_while_its_pause_lasts() {
    let (engine, fakes) = engine(&[Speech(1_600), Silence(160), Gate, Silence(640)], settings(false));
    engine.start().await.unwrap();
    let recognised = || fakes.script.recognised.load(Ordering::Relaxed);
    eventually("the text is known", || recognised() == 1).await;
    assert!(engine.segments().is_empty(), "the user wanted no live text");
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(engine.segments()[0].original_text, "This is line 1.");
    assert_eq!(recognised(), 1, "the same audio was recognised twice");
}

#[tokio::test(flavor = "multi_thread")]
async fn more_words_after_a_short_pause_belong_to_the_line() {
    let takes = [Speech(1_600), Silence(128), Gate, Speech(1_600), Silence(800)];
    let (engine, fakes) = engine(&takes, settings(false));
    fakes.say(&["I told you", "I told you not to come."]);
    engine.start().await.unwrap();
    eventually("the first words are known", || fakes.script.recognised.load(Ordering::Relaxed) == 1).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    let texts: Vec<_> = engine.segments().into_iter().map(|l| l.original_text).collect();
    assert_eq!(texts, ["I told you not to come."]);
}

/// A line whose pause has begun, and the rest of the dialogue after a gate.
fn paused(rest: &[Take], voice: bool) -> (Engine, Fakes) {
    let mut s = settings(voice);
    s.recognition.live_preview = true;
    engine(&[&[Speech(1_600), Silence(128), Gate], rest].concat(), s)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_that_began_in_the_pause_is_used() {
    let (engine, fakes) = paused(&[&[Silence(640)], &LINE[..]].concat(), true);
    engine.start().await.unwrap();
    eventually("a translation of the open line", || done(&engine, 1)).await;
    let line = engine.segments().remove(0);
    assert_eq!(line.transcription_status, TranscriptionStatus::Partial);
    assert_eq!(line.translated_text.as_deref(), Some("Tongue:vi: This is line 1."));
    assert!(fakes.script.spoken.lock().unwrap().is_empty(), "the line may still get more words");
    fakes.sound.go_on();
    let is_spoken = |l: &TranscriptSegment| l.voice_status == VoiceStatus::Played;
    eventually("both lines are spoken", || engine.segments().iter().filter(|l| is_spoken(l)).count() == 2).await;
    assert_eq!(translations(&engine), 2, "each line counts once");
    engine.stop().await;
    let lines = engine.segments();
    assert_eq!((lines.len(), &lines[0].id), (2, &line.id));
    assert!(lines.iter().all(|l| l.transcription_status == TranscriptionStatus::Final));
    assert!(lines.iter().all(|l| l.latency.subtitle_delay_ms.is_some()));
    let requests = fakes.script.translated.lock().unwrap();
    assert_eq!(requests.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["This is line 1.", "This is line 2."]);
    assert_eq!(requests[1].context[0].translation.as_deref(), Some("Tongue:vi: This is line 1."));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_translation_is_adopted_by_the_finished_line() {
    let (engine, fakes) = paused(&[Silence(640)], true);
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let requests = || fakes.script.translated.lock().unwrap().len();
    eventually("the translation begins", || requests() == 1).await;
    fakes.sound.go_on();
    let status = || engine.segments()[0].transcription_status;
    eventually("the line is finished", || status() == TranscriptionStatus::Final).await;
    assert_eq!(engine.segments()[0].translation_status, TranslationStatus::Translating);
    fakes.script.hold_translation.store(false, Ordering::Relaxed);
    eventually("the line is spoken", || fakes.sound.played.lock().unwrap().len() == 1).await;
    assert_eq!(requests(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_of_the_first_words_makes_room_for_the_whole_line() {
    let (engine, fakes) = paused(&[Speech(1_600), Silence(800)], false);
    fakes.say(&["I told you", "I told you not to come."]);
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let requests = || fakes.script.translated.lock().unwrap().len();
    eventually("the translation of the first words begins", || requests() == 1).await;
    fakes.sound.go_on();
    // A local translator does one thing at a time, so the first work has to end for this.
    eventually("the translation of the line begins", || requests() == 2).await;
    fakes.script.hold_translation.store(false, Ordering::Relaxed);
    let is_final = || engine.segments()[0].transcription_status == TranscriptionStatus::Final;
    eventually("a translated line", || is_final() && done(&engine, 1)).await;
    assert_eq!(engine.segments()[0].translated_text.as_deref(), Some("Tongue:vi: I told you not to come."));
    assert_eq!((engine.segments().len(), requests()), (1, 2));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_early_translation_that_fails_is_tried_again_in_silence() {
    for fails_after_the_end in [false, true] {
        let (engine, fakes) = paused(&[Silence(640)], false);
        fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::ProviderFailed));
        fakes.script.hold_translation.store(fails_after_the_end, Ordering::Relaxed);
        engine.start().await.unwrap();
        let requests = || fakes.script.translated.lock().unwrap().len();
        eventually("the first attempt", || requests() == 1).await;
        if fails_after_the_end {
            fakes.sound.go_on();
            let is_final = || engine.segments()[0].transcription_status == TranscriptionStatus::Final;
            eventually("the line is finished", is_final).await;
            fakes.script.hold_translation.store(false, Ordering::Relaxed);
        } else {
            eventually("the failure", || fakes.recorder.activity().translating == 0).await;
            fakes.sound.go_on();
        }
        eventually("a translated line", || done(&engine, 1)).await;
        assert_eq!((requests(), fakes.recorder.notices().len()), (2, 0));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recogniser_that_writes_along_finishes_its_own_lines() {
    let (engine, fakes) = engine(&[Speech(4_000), Gate, Silence(800), Speech(1_600), Silence(800)], settings(true));
    let first = vec![(200, " Where have"), (600, " you been?"), (2_500, " I"), (3_000, " waited.")];
    *fakes.script.dialogue.lock().unwrap() = Some(vec![first, vec![(300, " Let us go.")]]);
    engine.start().await.unwrap();
    eventually("the first sentence is translated while somebody speaks", || done(&engine, 1)).await;
    fakes.sound.go_on();
    eventually("three translated lines", || done(&engine, 3)).await;
    assert_eq!(texts(&engine), ["Where have you been?", "I waited.", "Let us go."]);
    assert_eq!(fakes.script.recognised.load(Ordering::Relaxed), 0, "nothing is recognised twice");
    eventually("all are spoken", || fakes.sound.played.lock().unwrap().len() == 3).await;
    let lines = engine.segments();
    assert!(lines.windows(2).all(|l| l[0].end_ms <= l[1].start_ms), "{lines:?}");
    assert!(lines[0].speaker_id.is_some(), "the voice of every sentence is known");
    assert_eq!(fakes.recorder.activity().transcribing, 0);
}

/// Somebody speaks this dialogue while a quick translator writes drafts.
fn sketched(takes: &[Take], dialogue: Dialogue, quick: &str) -> (Engine, Fakes) {
    let mut s = settings(true);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(takes, s);
    *fakes.script.dialogue.lock().unwrap() = Some(dialogue);
    *fakes.script.quick.lock().unwrap() = Some(quick.into());
    (engine, fakes)
}

fn shows(engine: &Engine, text: &str) -> bool {
    engine.segments().first().is_some_and(|l| l.translated_text.as_deref() == Some(text))
}

/// Number of measured translations.
fn translations(engine: &Engine) -> u32 {
    engine.session().unwrap().stats().translation.snapshot().samples
}

#[tokio::test(flavor = "multi_thread")]
async fn words_are_translated_while_they_are_spoken() {
    let dialogue = vec![vec![(200, " Where"), (900, " are"), (2_000, " you?")]];
    let (engine, fakes) = sketched(&[Speech(1_600), Gate, Speech(1_600), Silence(800)], dialogue, "Quick");
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("a draft of the first words", || shows(&engine, "quick: Where are")).await;
    let line = engine.segments().remove(0);
    let status = (line.transcription_status, line.translation_status);
    assert_eq!(status, (TranscriptionStatus::Partial, TranslationStatus::Draft));
    fakes.sound.go_on();
    eventually("a draft of the whole line", || shows(&engine, "quick: Where are you.")).await;
    eventually("the chosen translator begins", || fakes.script.translated.lock().unwrap().len() == 1).await;
    assert!(shows(&engine, "quick: Where are you."));
    assert!(fakes.script.spoken.lock().unwrap().is_empty(), "the voice waits for the better translation");
    fakes.script.hold_translation.store(false, Ordering::Relaxed);
    eventually("the better translation", || shows(&engine, "Tongue:vi: Where are you?")).await;
    eventually("the line is spoken", || fakes.sound.played.lock().unwrap().len() == 1).await;
    let line = engine.segments().remove(0);
    assert_eq!(line.translation_status, TranslationStatus::Done);
    assert!(line.latency.subtitle_delay_ms.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quick_translator_can_be_the_chosen_one() {
    let dialogue = vec![vec![(200, " Where have"), (900, " you been?"), (2_400, " I"), (2_800, " waited.")]];
    let (engine, fakes) = sketched(&[Speech(1_600), Gate, Speech(2_400), Silence(800)], dialogue, "Tongue");
    engine.start().await.unwrap();
    eventually("the open line is translated", || done(&engine, 1)).await;
    let line = engine.segments().remove(0);
    assert_eq!(line.transcription_status, TranscriptionStatus::Partial);
    assert!(fakes.script.spoken.lock().unwrap().is_empty(), "the line may still get more words");
    fakes.sound.go_on();
    eventually("both lines are spoken", || fakes.sound.played.lock().unwrap().len() == 2).await;
    let lines = engine.segments();
    assert_eq!((lines.len(), lines[0].translated_text.as_deref()), (2, Some("quick: Where have you been.")));
    assert!(lines.iter().all(|l| l.latency.subtitle_delay_ms.is_some()));
    let requests = fakes.script.translated.lock().unwrap();
    assert!(requests.iter().all(|r| r.text != "Where have you been?"), "the line was translated twice");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_time_of_a_quick_translation_counts_once_for_each_line() {
    // The first line has a draft while it is spoken. The second one is written only at its end.
    let dialogue = vec![vec![(200, " Where"), (700, " are you?")], vec![(2_150, " Here.")]];
    let (engine, fakes) = sketched(&[&LINE[..], &[Gate], &LINE[..]].concat(), dialogue, "Tongue");
    engine.start().await.unwrap();
    eventually("the first line", || translations(&engine) == 1).await;
    let requests = || fakes.script.translated.lock().unwrap().len();
    let before = requests();
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.retranslate(&engine.segments()[0].id).unwrap();
    eventually("the chosen translator is busy", || requests() > before).await;
    fakes.sound.go_on();
    eventually("the second line", || done(&engine, 1) && translations(&engine) == 2).await;
    let line = engine.segments().remove(1);
    assert_eq!(line.translated_text.as_deref(), Some("quick: Here."));
    let states = fakes.recorder.segments().into_iter().filter(|l| l.id == line.id);
    assert!(states.map(|l| l.transcription_status).all(|status| status == TranscriptionStatus::Final));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_draft_stays_when_the_chosen_translator_fails() {
    let (engine, fakes) = sketched(&LINE, vec![vec![(200, " Where are you?")]], "Quick");
    fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::ProviderFailed));
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("the chosen translator begins", || fakes.script.translated.lock().unwrap().len() == 1).await;
    eventually("a draft", || shows(&engine, "quick: Where are you.")).await;
    fakes.script.hold_translation.store(false, Ordering::Relaxed);
    eventually("the draft is spoken", || fakes.sound.played.lock().unwrap().len() == 1).await;
    assert_eq!(engine.segments()[0].translation_status, TranslationStatus::Done);
    assert!(shows(&engine, "quick: Where are you."));
    assert_eq!(fakes.recorder.notices().len(), 1, "the user hears about the problem");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quick_translator_is_asked_once_for_a_language_it_does_not_know() {
    let dialogue = vec![vec![(200, " Where"), (900, " are"), (2_000, " you?")]];
    let (engine, fakes) = sketched(&[Speech(1_600), Gate, Speech(1_600), Silence(800)], dialogue, "Quick");
    fakes.script.cannot_sketch.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let attempts = || fakes.script.sketched.lock().unwrap().len();
    eventually("the attempt", || attempts() == 1).await;
    fakes.sound.go_on();
    eventually("a translated line", || shows(&engine, "Tongue:vi: Where are you?")).await;
    assert_eq!((attempts(), fakes.recorder.notices().len()), (1, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn live_text_can_be_hidden() {
    for live_preview in [true, false] {
        let mut s = settings(false);
        s.recognition.live_preview = live_preview;
        let (engine, fakes) = engine(&[Speech(1_600), Gate, Speech(1_600), Silence(800)], s);
        *fakes.script.dialogue.lock().unwrap() = Some(vec![vec![(200, " Where"), (900, " are"), (2_000, " you?")]]);
        *fakes.script.quick.lock().unwrap() = Some("Quick".into());
        engine.start().await.unwrap();
        if live_preview {
            let text = || engine.segments().first().map(|l| l.original_text.clone());
            eventually("the first words", || text().as_deref() == Some("Where are")).await;
        }
        fakes.sound.go_on();
        eventually("a translated line", || done(&engine, 1)).await;
        assert_eq!(engine.segments()[0].original_text, "Where are you?");
        let shown = fakes.recorder.segments();
        assert_eq!(shown.iter().any(|l| l.transcription_status == TranscriptionStatus::Partial), live_preview);
        assert_eq!(fakes.script.sketched.lock().unwrap().is_empty(), !live_preview);
        assert_eq!(live_text(&engine).samples > 0, live_preview);
    }
}

/// Somebody writes this dialogue along, but the finished lines come from another recogniser.
fn drafted(takes: &[Take], dialogue: Dialogue, careful: &[&str]) -> (Engine, Fakes) {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(takes, s);
    fakes.script.is_draft.store(true, Ordering::Relaxed);
    *fakes.script.dialogue.lock().unwrap() = Some(dialogue);
    fakes.say(careful);
    (engine, fakes)
}

/// Measured delay of the words that were visible while somebody spoke.
fn live_text(engine: &Engine) -> StageLatency {
    engine.session().unwrap().stats().live_text.snapshot()
}

#[tokio::test(flavor = "multi_thread")]
async fn live_text_is_as_late_as_its_newest_word() {
    let began = Instant::now();
    let takes = [Speech(704), Gate, Speech(864), Gate, Silence(800)];
    let dialogue = vec![vec![(100, " wear"), (1_200, " are you")]];
    let (engine, fakes) = drafted(&takes, dialogue, &["Where are you?"]);
    engine.start().await.unwrap();
    for (samples, said_ms, heard_ms) in [(1, 100, 704), (2, 1_200, 1_568)] {
        eventually("a new word", || live_text(&engine).samples == samples).await;
        // The sound comes quicker than in real life. The time goes on by itself only at the gate.
        let most_ms = heard_ms - said_ms + began.elapsed().as_millis() as i64;
        let last_ms = i64::from(live_text(&engine).last_ms.unwrap());
        assert!((FakeWriter::DELAY_MS..=most_ms).contains(&last_ms), "{last_ms} ms, but at most {most_ms}");
        fakes.sound.go_on();
    }
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(texts(&engine), ["Where are you?"]);
    assert_eq!(live_text(&engine).samples, 2, "the careful text has no new words");
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_move_to_another_line_are_measured_once() {
    // Nonstop speech is cut at its quietest moment, here before the last words.
    let first = [Speech(704), Gate, Speech(5_184), Gate, Speech(96), Murmur(64), Speech(672), Gate];
    let takes = [&first[..], &[Speech(800), Gate]].concat();
    let words = vec![(100, " eye told you not to come hear again."), (5_500, " but you"), (6_200, " never listen")];
    let (engine, fakes) = drafted(&takes, vec![words], &["I told you not to come here again. But you"]);
    fakes.script.hold_recognition.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    for samples in 1..=3 {
        eventually("a new word", || live_text(&engine).samples == samples).await;
        fakes.sound.go_on();
    }
    let draft = ["eye told you not to come hear again. but you", "never listen"];
    eventually("the words of both lines", || texts(&engine) == draft).await;
    fakes.script.hold_recognition.store(false, Ordering::Relaxed);
    let joined = ["I told you not to come here again.", "But you never listen"];
    eventually("the sentence is whole", || texts(&engine) == joined).await;
    let session = engine.session().unwrap();
    engine.stop().await;
    assert_eq!(session.stats().live_text.snapshot().samples, 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn words_after_the_end_of_a_line_are_not_live() {
    // The writer has not written the last word yet when the speaker pauses.
    let dialogue = vec![vec![(100, " Where are"), (3_950, " you")]];
    let takes = [Speech(704), Gate, Speech(3_296), Silence(800)];
    let (engine, fakes) = drafted(&takes, dialogue, &["Where are you?"]);
    fakes.script.hold_recognition.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("the first words", || live_text(&engine).samples == 1).await;
    fakes.sound.go_on();
    eventually("the last word", || texts(&engine) == ["Where are you"]).await;
    fakes.script.hold_recognition.store(false, Ordering::Relaxed);
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(live_text(&engine).samples, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn previews_are_as_late_as_the_end_of_their_sound() {
    for (careful, samples) in [("So far.", 1), ("So far, so good.", 2)] {
        let began = Instant::now();
        let mut s = settings(false);
        s.recognition.live_preview = true;
        let (engine, fakes) = engine(&[Speech(1_600), Gate, Silence(128), Gate, Silence(640)], s);
        fakes.say(&[careful]);
        fakes.script.recognition_ms.store(60, Ordering::Relaxed);
        engine.start().await.unwrap();
        eventually("a preview", || live_text(&engine).samples == 1).await;
        // It has the first 960 ms, and nobody knows when a word was said.
        let most_ms = 1_600 - 960 + began.elapsed().as_millis() as i64;
        assert!(i64::from(live_text(&engine).last_ms.unwrap()) <= most_ms);
        fakes.sound.go_on();
        eventually("the text of the pause", || texts(&engine) == [careful]).await;
        fakes.sound.go_on();
        eventually("a translated line", || done(&engine, 1)).await;
        let time = live_text(&engine);
        assert_eq!(time.samples, samples, "{careful}");
        assert!(samples == 1 || time.last_ms.unwrap() >= 60, "the recogniser needs time as well");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_draft_is_replaced_by_the_careful_text() {
    let dialogue = vec![vec![(200, " wear"), (700, " are you")]];
    let (engine, fakes) = drafted(&[Speech(1_600), Gate, Silence(800)], dialogue, &["Where are you?"]);
    engine.start().await.unwrap();
    eventually("the draft", || texts(&engine) == ["wear are you"]).await;
    let id = engine.segments().remove(0).id;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(texts(&engine), ["Where are you?"]);
    assert_eq!(engine.segments()[0].id, id, "the line must not jump to another place");
    // The careful recogniser got these words and only had to check them.
    assert_eq!(fakes.script.hints.lock().unwrap()[0].draft.as_deref(), Some("wear are you"));
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_are_written_along_appear_when_nobody_can_judge_the_sound() {
    let dialogue = vec![vec![(200, " wear"), (700, " are you")]];
    let (engine, fakes) = drafted(&[Speech(1_600), Gate, Silence(800)], dialogue, &["Where are you?"]);
    fakes.script.no_judge.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("the draft", || texts(&engine) == ["wear are you"]).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(texts(&engine), ["Where are you?"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_are_written_along_with_music_stay_unseen() {
    let dialogue = vec![vec![(200, " yeah"), (700, " oh")]];
    let (engine, fakes) = drafted(&[Speech(1_600), Gate, Silence(800)], dialogue, &["Yeah, oh."]);
    *fakes.script.speech.lock().unwrap() = [-6.0; 50].into();
    engine.start().await.unwrap();
    eventually("the sound model has listened to the open line", || fakes.script.speech.lock().unwrap().len() < 50)
        .await;
    fakes.sound.go_on();
    eventually("a finished line", || fakes.script.recognised.load(Ordering::Relaxed) > 0).await;
    engine.stop().await;
    assert!(fakes.recorder.segments().is_empty(), "{:?}", fakes.recorder.segments());
    // The careful recogniser still got the words that were written along.
    assert_eq!(fakes.script.hints.lock().unwrap()[0].draft.as_deref(), Some("yeah oh"));
}

#[tokio::test(flavor = "multi_thread")]
async fn words_wait_for_the_end_of_a_line_until_somebody_clearly_speaks() {
    let dialogue = vec![vec![(200, " wear"), (700, " are you")]];
    let (engine, fakes) = drafted(&[Speech(1_600), Gate, Silence(800)], dialogue, &["Where are you?"]);
    // Enough for a finished line, and too little for words that could vanish again.
    *fakes.script.speech.lock().unwrap() = [-2.0; 50].into();
    engine.start().await.unwrap();
    eventually("the sound model has listened to the open line", || fakes.script.speech.lock().unwrap().len() < 50)
        .await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    let lines = fakes.recorder.segments();
    assert!(lines.iter().all(|line| line.original_text == "Where are you?"), "{lines:?}");
    // The careful text of the pause had to wait for the end of the line as well.
    assert!(lines.iter().all(|line| line.transcription_status != TranscriptionStatus::Partial), "{lines:?}");
    assert_eq!(live_text(&engine).samples, 0, "nobody has seen the words that were written along");
}

#[tokio::test(flavor = "multi_thread")]
async fn words_after_a_short_pause_stay_unseen_in_music() {
    let takes = [Speech(1_600), Silence(128), Gate, Speech(1_600), Gate, Silence(800)];
    let dialogue = vec![vec![(200, " yeah"), (700, " oh"), (2_300, " yeah"), (2_700, " oh")]];
    let (engine, fakes) = drafted(&takes, dialogue, &["Yeah, oh.", "Yeah, oh, yeah."]);
    *fakes.script.speech.lock().unwrap() = [-6.0; 50].into();
    engine.start().await.unwrap();
    let recognised = || fakes.script.recognised.load(Ordering::Relaxed);
    // The careful recogniser has written the text of the short pause, and the music goes on.
    eventually("the text of the pause", || recognised() == 1).await;
    fakes.sound.go_on();
    fakes.sound.go_on();
    eventually("a finished line", || recognised() == 2).await;
    engine.stop().await;
    assert!(fakes.recorder.segments().is_empty(), "{:?}", fakes.recorder.segments());
}

#[tokio::test(flavor = "multi_thread")]
async fn words_after_a_short_pause_follow_when_somebody_was_heard_in_the_pause() {
    let takes = [Speech(1_600), Silence(128), Gate, Speech(1_600), Gate, Silence(800)];
    let dialogue = vec![vec![(200, " wear"), (700, " are you"), (2_300, " i am"), (2_700, " here")]];
    let (engine, fakes) = drafted(&takes, dialogue, &["Where are you?", "Where are you? I am here."]);
    // Whoever writes along is never sure that somebody speaks. The one who listens at the pause is.
    fakes.script.writer_in_doubt.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("the careful text of the pause", || texts(&engine) == ["Where are you?"]).await;
    fakes.sound.go_on();
    // One of the two has heard somebody in this line, and that is enough for the words that follow.
    eventually("the words after the pause", || texts(&engine) == ["Where are you? i am here"]).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(texts(&engine), ["Where are you? I am here."]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_next_words_appear_while_the_last_line_is_recognised() {
    let takes = [Speech(4_000), Silence(800), Speech(1_600), Gate, Silence(800)];
    let dialogue = vec![vec![(200, " eye have been"), (3_000, " looking")], vec![(300, " hear i"), (900, " am")]];
    let careful = "I have been looking for you since this morning. \
                   Nobody could tell me where you were, and your mother was worried as well.";
    let (engine, fakes) = drafted(&takes, dialogue, &[careful, "Here I am."]);
    fakes.script.hold_recognition.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("the words of both lines", || texts(&engine) == ["eye have been looking", "hear i am"]).await;
    let open = engine.segments().remove(1).id;
    fakes.script.hold_recognition.store(false, Ordering::Relaxed);
    eventually("the careful text", || engine.segments().len() == 3).await;
    fakes.sound.go_on();
    eventually("three translated lines", || done(&engine, 3)).await;
    let texts = texts(&engine);
    assert_eq!((texts[..2].join(" ").as_str(), texts[2].as_str()), (careful, "Here I am."));
    let drafts: Vec<_> = fakes.script.hints.lock().unwrap().iter().map(|request| request.draft.clone()).collect();
    assert!(drafts.last().unwrap().as_ref().is_some_and(|words| words.starts_with("hear i")), "{drafts:?}");
    assert_eq!(engine.segments()[2].id, open, "a line of two pieces must not push the next one away");
}

#[tokio::test(flavor = "multi_thread")]
async fn new_words_go_on_after_the_careful_text() {
    let takes = [Speech(1_600), Silence(128), Gate, Speech(1_600), Gate, Silence(800)];
    let dialogue = vec![vec![(200, " eye told"), (700, " you"), (2_300, " not to"), (2_700, " come")]];
    let (engine, fakes) = drafted(&takes, dialogue, &["I told you.", "I told you not to come."]);
    engine.start().await.unwrap();
    eventually("the careful text", || texts(&engine) == ["I told you."]).await;
    fakes.sound.go_on();
    eventually("the words after it", || texts(&engine) == ["I told you not to come"]).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(texts(&engine), ["I told you not to come."]);
}

#[tokio::test(flavor = "multi_thread")]
async fn visible_words_get_the_beginning_of_their_sentence() {
    // Nonstop speech is cut at its quietest moment.
    let takes = [Speech(6_000), Murmur(64), Speech(2_000), Gate, Silence(800)];
    let first = [(200, " eye told you not to come hear again."), (5_500, " but you")];
    let dialogue = vec![first.into_iter().chain([(6_600, " never listen to me")]).collect()];
    let careful = ["I told you not to come here again. But you", "never listen to me."];
    let (engine, fakes) = drafted(&takes, dialogue, &careful);
    fakes.script.hold_recognition.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let draft = ["eye told you not to come hear again. but you", "never listen to me"];
    eventually("the words of both lines", || texts(&engine) == draft).await;
    fakes.script.hold_recognition.store(false, Ordering::Relaxed);
    let joined = ["I told you not to come here again.", "But you never listen to me"];
    eventually("the sentence is whole", || texts(&engine) == joined).await;
    assert_eq!(engine.segments()[1].transcription_status, TranscriptionStatus::Partial);
    fakes.sound.go_on();
    eventually("two translated lines", || done(&engine, 2)).await;
    assert_eq!(texts(&engine), ["I told you not to come here again.", "But you never listen to me."]);
}

/// The texts of the lines that the recogniser got along with each line.
fn lines_before(fakes: &Fakes) -> Vec<Option<String>> {
    let hints = fakes.script.hints.lock().unwrap();
    hints.iter().map(|request| request.before.as_ref().map(|said| said.text.clone())).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_line_is_recognised_once() {
    let (engine, fakes) = engine(&[Lively(4_096), Silence(1_600), Gate], settings(false));
    fakes.script.hold_recognition.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("the silence after the line", || fakes.sound.at_gate.load(Ordering::Relaxed)).await;
    fakes.script.hold_recognition.store(false, Ordering::Relaxed);
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(fakes.script.asked.load(Ordering::Relaxed), 1, "what began with the pause was in vain");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_recogniser_hears_the_line_before_as_well() {
    // The last line comes after a long break.
    let takes = [&LINE[..], &[Speech(1_600), Silence(3_000)], &LINE].concat();
    let long = [Lively(4_096), Silence(800), Speech(1_600), Silence(3_000), Speech(1_600), Silence(800)];
    let answered = [Lively(4_096), Silence(320), Speech(1_600), Silence(3_000), Speech(1_600), Silence(800)];
    let first = Some("Where are you?".to_owned());
    for (takes, mode, language, expected) in [
        (&takes[..], LatencyMode::Balanced, Some("en"), [None, first.clone(), None]),
        (&long, LatencyMode::Balanced, Some("en"), [None, first, None]),
        // It takes longer.
        (&takes, LatencyMode::LowLatency, Some("en"), [None, None, None]),
        // Somebody else may answer in another language.
        (&takes, LatencyMode::Balanced, None, [None, None, None]),
        (&answered, LatencyMode::Balanced, None, [None, None, None]),
    ] {
        let mut s = settings(false);
        s.recognition.latency_mode = mode;
        s.recognition.source_language = language.map(Into::into);
        let (engine, fakes) = engine(takes, s);
        fakes.say(&["Where are you?", "I missed the bus.", "Then come home by taxi."]);
        engine.start().await.unwrap();
        eventually("three translated lines", || done(&engine, 3)).await;
        assert_eq!(lines_before(&fakes), expected, "{mode:?} {language:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nonstop_speech_is_in_one_language() {
    let mut s = settings(false);
    s.recognition.source_language = None;
    let (engine, fakes) = engine(&[Speech(6_000), Murmur(64), Speech(2_000), Silence(800)], s);
    fakes.say(&["I told you not to come here again. But you", "never listen to me."]);
    engine.start().await.unwrap();
    eventually("two translated lines", || done(&engine, 2)).await;
    assert_eq!(lines_before(&fakes), [None, Some("I told you not to come here again. But you".to_owned())]);
}

/// The user chooses this spoken language, and another recogniser takes over.
async fn hear(engine: &Engine, language: &str) {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    s.recognition.source_language = Some(language.into());
    s.recognition.service.model = Some("New ears".into());
    engine.apply(&s);
    eventually("the other recogniser", || engine.status().recognition.is_some_and(|r| r.name == "New ears")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_in_another_language_does_not_help_the_next_one() {
    for (language, is_helpful) in [("en", true), ("ja", false)] {
        let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..]].concat(), settings(false));
        engine.start().await.unwrap();
        eventually("the first line", || done(&engine, 1)).await;
        hear(&engine, language).await;
        fakes.sound.go_on();
        eventually("the second line", || done(&engine, 2)).await;
        assert_eq!(lines_before(&fakes), [None, is_helpful.then(|| "This is line 1.".to_owned())], "{language}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_is_finished_in_the_language_that_was_chosen_in_its_pause() {
    for (language, expected) in [("en", "Come hear."), ("ja", "神谷さん。")] {
        let (engine, fakes) = paused(&[Silence(640)], false);
        fakes.say(&["Come hear.", "神谷さん。"]);
        engine.start().await.unwrap();
        eventually("a translation of the open line", || done(&engine, 1)).await;
        hear(&engine, language).await;
        fakes.sound.go_on();
        let is_final = || engine.segments()[0].transcription_status == TranscriptionStatus::Final;
        eventually("a translated line", || is_final() && done(&engine, 1)).await;
        let line = engine.segments().remove(0);
        assert_eq!((line.original_text.as_str(), line.source_language.as_deref()), (expected, Some(language)));
        assert_eq!(line.translated_text, Some(format!("Tongue:vi: {expected}")));
        assert_eq!(fakes.script.translated.lock().unwrap().last().unwrap().source_language.as_deref(), Some(language));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn live_words_do_not_follow_the_text_of_another_language() {
    let takes = [Speech(1_600), Silence(128), Gate, Speech(1_600), Gate, Silence(800)];
    let careful = ["I told you.", "神谷さん、元気ですか。"];
    let (engine, fakes) = drafted(&takes, vec![vec![(200, " eye told you")]], &careful);
    engine.start().await.unwrap();
    eventually("the careful text", || texts(&engine) == ["I told you."]).await;
    *fakes.script.dialogue.lock().unwrap() = Some(vec![vec![(200, "神谷"), (2_300, "さん")]]);
    hear(&engine, "ja").await;
    fakes.sound.go_on();
    eventually("the words of the chosen language", || texts(&engine) == ["神谷さん"]).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(texts(&engine), ["神谷さん、元気ですか。"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_sentence_does_not_go_on_in_another_language() {
    let takes = [Speech(6_000), Murmur(64), Speech(2_000), Gate, Speech(1_000), Silence(900)];
    let (engine, fakes) = engine(&takes, settings(false));
    fakes.say(&["I told you not to come here again. But you", "神谷さん。"]);
    engine.start().await.unwrap();
    eventually("the first sentence", || done(&engine, 1)).await;
    hear(&engine, "ja").await;
    fakes.sound.go_on();
    eventually("three translated lines", || done(&engine, 3)).await;
    assert_eq!(texts(&engine), ["I told you not to come here again.", "But you", "神谷さん。"]);
    let languages: Vec<_> = engine.segments().into_iter().filter_map(|line| line.source_language).collect();
    assert_eq!(languages, ["en", "en", "ja"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn detection_begins_afresh_after_a_chosen_language() {
    let mut s = settings(false);
    s.recognition.source_language = None;
    let (engine, fakes) = engine(&[&LINE[..], &[Gate, Speech(800), Silence(800)]].concat(), s.clone());
    let guess = LanguageGuess { code: "en".into(), confidence: Some(0.99) };
    fakes.script.guesses.lock().unwrap().push_back(guess);
    engine.start().await.unwrap();
    eventually("the first line", || done(&engine, 1)).await;
    assert_eq!(engine.status().detected_language.as_deref(), Some("en"));
    hear(&engine, "ja").await;
    engine.apply(&s);
    eventually("the first recogniser", || engine.status().recognition.is_some_and(|r| r.name == "Ears")).await;
    eventually("no language is known", || engine.status().detected_language.is_none()).await;
    fakes.sound.go_on();
    eventually("a short line", || done(&engine, 2)).await;
    assert_eq!(fakes.script.hints.lock().unwrap()[1].language, None, "English was spoken long ago");
}

#[tokio::test(flavor = "multi_thread")]
async fn previews_help_where_nobody_writes_along() {
    // The writer does not know the language, for example.
    let (engine, fakes) = drafted(&[Speech(1_600), Gate, Silence(800)], vec![vec![]], &["Where are you?"]);
    engine.start().await.unwrap();
    eventually("a preview", || texts(&engine) == ["so far"]).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(texts(&engine), ["Where are you?"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_recogniser_can_take_over() {
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..], &[Gate], &LINE[..]].concat(), settings(false));
    *fakes.script.dialogue.lock().unwrap() = Some(vec![vec![(200, " One.")]]);
    engine.start().await.unwrap();
    eventually("the first line", || done(&engine, 1)).await;
    let use_model = |model: &str| {
        let mut s = settings(false);
        s.recognition.service.model = Some(model.into());
        engine.apply(&s);
        model.to_owned()
    };
    let is_active = |name: &str| engine.status().recognition.is_some_and(|r| r.name == name);
    let name = use_model("Whole lines");
    eventually("the other recogniser", || is_active(&name)).await;
    fakes.sound.go_on();
    eventually("the second line", || done(&engine, 2)).await;
    *fakes.script.dialogue.lock().unwrap() = Some(vec![vec![(200, " Three.")]]);
    let name = use_model("Writes along");
    eventually("the third recogniser", || is_active(&name)).await;
    fakes.sound.go_on();
    eventually("the third line", || done(&engine, 3)).await;
    let texts: Vec<_> = engine.segments().into_iter().map(|l| l.original_text).collect();
    assert_eq!(texts, ["One.", "This is line 1.", "Three."]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_recogniser_takes_over_as_soon_as_it_can() {
    let model = (ErrorCode::ModelNotInstalled, Renewal::Model(LocalModelKind::Recognition));
    let key = (ErrorCode::InvalidApiKey, Renewal::Connection("cloud".into()));
    for (before, chosen, (obstacle, arrival)) in [("cloud", "local", model), ("local", "cloud", key)] {
        let mut s = settings(false);
        s.recognition.service.connection_id = before.into();
        let (engine, fakes) = engine(&[], s.clone());
        engine.start().await.unwrap();
        *fakes.script.refuse_recognizer.lock().unwrap() = Some(problem(obstacle));
        s.recognition.service.connection_id = chosen.into();
        engine.apply(&s);
        eventually("the reason", || !fakes.recorder.notices().is_empty()).await;
        let works = |id: &str| engine.status().recognition.is_some_and(|r| r.connection_id == id);
        assert!(works(before));
        engine.renew(arrival);
        eventually("the chosen recogniser", || works(chosen)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_old_recogniser_works_until_the_new_one_has_its_place() {
    let (engine, fakes) = engine(&[&[Gate], &LINE[..]].concat(), settings(false));
    engine.start().await.unwrap();
    fakes.script.hold_memory.store(true, Ordering::Relaxed);
    hear(&engine, "ja").await;
    let memory = ["only Ears", "load Ears", "load New ears", "only New ears"];
    eventually("the memory is freed at the end", || *fakes.script.memory.lock().unwrap() == memory).await;
    fakes.sound.go_on();
    eventually("a line from the new recogniser", || done(&engine, 1)).await;
    assert_eq!(fakes.script.hints.lock().unwrap()[0].language.as_deref(), Some("ja"));
    fakes.script.hold_memory.store(false, Ordering::Relaxed);
}

#[tokio::test(flavor = "multi_thread")]
async fn models_are_freed_after_the_last_line_that_may_need_them() {
    let (engine, fakes) = engine(&LINE, settings(false));
    fakes.script.hold_recognition.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("a line is under way", || fakes.script.asked.load(Ordering::Relaxed) == 1).await;
    hear(&engine, "ja").await;
    let frees = || fakes.script.memory.lock().unwrap().iter().filter(|step| step.starts_with("only")).count();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(frees(), 1, "only at the start");
    fakes.script.hold_recognition.store(false, Ordering::Relaxed);
    eventually("the memory is freed", || frees() == 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn another_mode_keeps_the_recogniser() {
    let mut s = settings(false);
    let (engine, fakes) = engine(&[], s.clone());
    engine.start().await.unwrap();
    s.recognition.latency_mode = LatencyMode::LowLatency;
    s.features.voice = true;
    engine.apply(&s);
    // The voice comes last.
    eventually("the changes are carried out", || engine.status().speech.is_some()).await;
    assert_eq!(*fakes.script.memory.lock().unwrap(), ["only Ears", "load Ears"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn cloud_recognition_is_never_asked_for_previews() {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(&[Speech(3_000), Silence(800)], s);
    fakes.script.is_cloud.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(fakes.script.previews.load(Ordering::Relaxed), 0);
    assert_eq!(fakes.script.recognised.load(Ordering::Relaxed), 1, "the user would pay twice");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_that_was_cut_is_completed_by_the_next_line() {
    let (engine, fakes) = engine(&[Speech(6_000), Murmur(64), Speech(3_000), Silence(900)], settings(false));
    fakes.say(&["I told you not to come here again. But you", "never listen to me."]);
    engine.start().await.unwrap();
    eventually("two translated lines", || done(&engine, 2)).await;
    assert_eq!(texts(&engine), ["I told you not to come here again.", "But you never listen to me."]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_in_two_parts_has_no_word_times() {
    let (engine, fakes) = engine(&[Speech(6_000), Murmur(64), Speech(3_000), Silence(900)], settings(false));
    fakes.say(&["I told you not to come here again. But you", "never listen to me."]);
    fakes.script.has_word_times.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("two translated lines", || done(&engine, 2)).await;
    let lines = engine.segments();
    assert_eq!(texts(&engine), ["I told you not to come here again.", "But you never listen to me."]);
    assert_eq!([lines[0].words.len(), lines[1].words.len()], [8, 0]);
    assert!(lines[0].end_ms <= lines[1].start_ms && lines[1].start_ms < lines[1].end_ms, "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn word_times_that_nobody_asked_for_are_used_in_every_mode() {
    for mode in [LatencyMode::LowLatency, LatencyMode::Balanced, LatencyMode::Accuracy] {
        let mut s = settings(true);
        s.recognition.latency_mode = mode;
        s.recognition.service.connection_id = "cloud".into();
        let (engine, fakes) = engine(&[LINE, LINE].concat(), s);
        fakes.say(&["Where have you been?", "I missed the bus."]);
        fakes.script.has_word_times.store(true, Ordering::Relaxed);
        engine.start().await.unwrap();
        eventually("two spoken lines", || fakes.sound.played.lock().unwrap().len() == 2).await;
        assert!(fakes.script.hints.lock().unwrap().iter().all(|request| !request.words), "{mode:?}");
        let lines = engine.segments();
        assert_eq!(texts(&engine), ["Where have you been?", "I missed the bus."], "{mode:?}");
        // The first line begins together with the session.
        assert_eq!((lines[0].start_ms, lines[0].end_ms), (100, 1_200), "{mode:?}");
        assert_eq!(lines[1].end_ms - lines[1].start_ms, 1_100, "{mode:?}");
        assert!(lines.iter().all(|line| line.words.len() == 4), "{mode:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_ends_between_two_words_does_not_wait_for_the_next_one() {
    let (engine, fakes) = engine(&[Speech(4_000), Silence(96), Speech(1_600), Gate, Silence(900)], settings(false));
    fakes.say(&["I told you not to come here again. But you", "never listen to me."]);
    engine.start().await.unwrap();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(engine.segments()[0].original_text, "I told you not to come here again. But you");
    fakes.sound.go_on();
    eventually("the next line", || done(&engine, 2)).await;
    assert_eq!(engine.segments()[1].original_text, "never listen to me.");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_sentence_without_continuation_is_not_lost() {
    let (engine, fakes) = engine(&[Speech(9_900), Silence(1_500)], settings(false));
    fakes.say(&["I told you not to come here again. But you", ""]);
    engine.start().await.unwrap();
    eventually("both parts", || done(&engine, 2)).await;
    assert_eq!(engine.segments()[1].original_text, "But you");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rest_of_a_cut_line_is_not_lost_when_the_speaker_stops_at_the_cut() {
    // Seven seconds without a pause are cut at a place that lies back. The speaker stops in that very moment,
    // so the second line is nothing but what was heard before the cut, and that must count for it.
    let (engine, _fakes) = engine(&[Speech(7_008), Silence(1_500)], settings(false));
    engine.start().await.unwrap();
    eventually("both parts", || done(&engine, 2)).await;
    assert_eq!(texts(&engine), ["This is line 1.", "This is line 2."]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_original_survives_a_failed_translation() {
    let (engine, fakes) = engine(&[LINE, LINE].concat(), settings(true));
    fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::ProviderFailed));
    engine.start().await.unwrap();
    eventually("the second line is spoken", || {
        engine.segments().get(1).is_some_and(|l| l.voice_status == VoiceStatus::Played)
    })
    .await;
    let first = &engine.segments()[0];
    assert_eq!(first.translation_status, TranslationStatus::Failed);
    assert_eq!((first.original_text.as_str(), first.error.is_some()), ("This is line 1.", true));
    assert_eq!(first.voice_status, VoiceStatus::Skipped);
    assert_eq!(fakes.recorder.notices().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_key_is_not_tried_again_for_every_line() {
    let (engine, fakes) = engine(&[LINE, LINE, LINE].concat(), settings(false));
    fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::InvalidApiKey));
    engine.start().await.unwrap();
    eventually("three failed lines", || {
        engine.segments().iter().filter(|l| l.translation_status == TranslationStatus::Failed).count() == 3
    })
    .await;
    assert_eq!(fakes.script.translated.lock().unwrap().len(), 1);
    assert_eq!(fakes.recorder.notices().len(), 1, "one message is enough");
    assert_eq!(engine.status().state, EngineState::Listening);
}

#[tokio::test(flavor = "multi_thread")]
async fn work_continues_when_the_connection_returns() {
    // Online, and a server on this computer that starts too late.
    let [(online, _), (server, fakes)] = [true, false].map(|is_cloud| {
        let (engine, fakes) = engine(&LINE, settings(false));
        fakes.script.is_cloud.store(is_cloud, Ordering::Relaxed);
        fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::Offline));
        (engine, fakes)
    });
    online.start().await.unwrap();
    server.start().await.unwrap();
    eventually("LINGUA says that it is offline", || online.status().offline).await;
    eventually("both lines are translated after all", || done(&online, 1) && done(&server, 1)).await;
    assert!(!online.status().offline);
    assert!(fakes.recorder.statuses().iter().all(|status| !status.offline));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_to_this_computer_ends_the_wait_for_the_internet() {
    let mut s = settings(false);
    s.translation.service.connection_id = "cloud".into();
    let (engine, fakes) = engine(&LINE, s.clone());
    fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::Offline));
    engine.start().await.unwrap();
    eventually("LINGUA says that it is offline", || engine.status().offline).await;
    s.translation.service.connection_id = "local".into();
    engine.apply(&s);
    eventually("the other translator", || engine.status().translation.is_some_and(|t| t.is_local)).await;
    assert!(!engine.status().offline);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translator_that_was_forbidden_gets_nothing_more() {
    let mut s = settings(false);
    s.translation.service.connection_id = "cloud".into();
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..]].concat(), s.clone());
    fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::Offline));
    engine.start().await.unwrap();
    eventually("the line is going to be sent again", || engine.status().offline).await;
    s.privacy.local_only = true;
    engine.apply(&s);
    let line = |at: usize| engine.segments().get(at).cloned();
    eventually("the line is given up", || line(0).is_some_and(|l| l.translation_status == TranslationStatus::Failed))
        .await;
    assert_eq!(line(0).unwrap().error.as_deref(), Some("Online services are switched off."));
    assert_eq!(fakes.script.translated.lock().unwrap().len(), 1);

    // It is not left alone for a while like a service with a wrong key.
    s.privacy.local_only = false;
    engine.apply(&s);
    eventually("it is there again", || engine.status().translation.is_some_and(|t| !t.is_local)).await;
    fakes.sound.go_on();
    eventually("the next line is translated", || done(&engine, 1)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_ends_when_its_recogniser_is_forbidden() {
    let mut s = settings(false);
    s.recognition.service.connection_id = "cloud".into();
    let (engine, fakes) = engine(&[&LINE[..], &[Speech(1_600)]].concat(), s.clone());
    engine.start().await.unwrap();
    let is_open = || fakes.recorder.activity().hearing_speech;
    eventually("somebody says the second line", || done(&engine, 1) && is_open()).await;
    s.privacy.local_only = true;
    engine.apply(&s);
    eventually("the session ends", || engine.status().state == EngineState::Failed).await;
    assert_eq!(engine.status().error.unwrap().code, ErrorCode::ProviderNotConfigured);
    assert_eq!(fakes.script.recognised.load(Ordering::Relaxed), 1, "the open line was sent as well");
}

/// Exchanges the recogniser for one that takes long to load.
fn load_another_recogniser(engine: &Engine, fakes: &Fakes, s: &mut Settings) {
    fakes.script.loading_ms.store(400, Ordering::Relaxed);
    s.recognition.service = lingua_types::ServiceChoice { connection_id: "local".into(), model: Some("Slow".into()) };
    engine.apply(s);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_user_forbids_does_not_wait_until_a_model_is_loaded() {
    let mut s = settings(true);
    s.recognition.service.connection_id = "cloud".into();
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..], &[Gate], &LINE[..]].concat(), s.clone());
    engine.start().await.unwrap();
    eventually("a spoken line", || fakes.sound.played.lock().unwrap().len() == 1).await;
    load_another_recogniser(&engine, &fakes, &mut s);

    s.features.voice = false;
    s.privacy.local_only = true;
    engine.apply(&s);
    let status = engine.status();
    assert!(status.speech.is_none() && !status.features.voice);
    assert!(!status.recognition.unwrap().is_local, "the other model is ready too early for this test");
    eventually("the player stops", || fakes.sound.silenced.load(Ordering::Relaxed) == 1).await;
    fakes.sound.go_on();
    let status = |at: usize| engine.segments().get(at).map(|l| (l.transcription_status, l.voice_status));
    eventually("the next line is given up", || status(1).is_some()).await;
    assert_eq!(status(1), Some((TranscriptionStatus::Failed, VoiceStatus::Off)));
    assert_eq!(fakes.script.recognised.load(Ordering::Relaxed), 1);

    eventually("the other model is ready", || engine.status().recognition.is_some_and(|r| r.is_local)).await;
    fakes.sound.go_on();
    eventually("the last line is recognised here", || done(&engine, 2)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_is_switched_off_and_on_while_a_model_loads_comes_back() {
    let mut s = settings(true);
    let (engine, fakes) = engine(&[&[Gate], &LINE[..]].concat(), s.clone());
    engine.start().await.unwrap();
    load_another_recogniser(&engine, &fakes, &mut s);
    for voice in [false, true] {
        s.features.voice = voice;
        engine.apply(&s);
    }
    eventually("the voice is there again", || engine.status().speech.is_some()).await;
    fakes.sound.go_on();
    eventually("a spoken line", || fakes.sound.played.lock().unwrap().len() == 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_is_switched_off_while_it_loads_is_given_up() {
    let (engine, fakes) = engine(&[], settings(false));
    engine.start().await.unwrap();
    fakes.script.hold_voices.store(true, Ordering::Relaxed);
    engine.apply(&settings(true));
    eventually("the voice loads", || fakes.script.listed.load(Ordering::Relaxed) == 1).await;
    let mut s = settings(false);
    s.translation.service.model = Some("Other".into());
    engine.apply(&s);
    let translator = || engine.status().translation.map(|t| t.name);
    eventually("the next change is made", || translator().as_deref() == Some("Other")).await;
    assert!(fakes.recorder.statuses().iter().all(|status| status.speech.is_none()));
    assert!(fakes.recorder.notices().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_is_forbidden_while_it_loads_is_given_up() {
    let (engine, fakes) = engine(&[], settings(false));
    engine.start().await.unwrap();
    fakes.script.hold_voices.store(true, Ordering::Relaxed);
    let mut s = settings(true);
    s.dubbing.service.connection_id = "cloud".into();
    engine.apply(&s);
    eventually("the voice loads", || fakes.script.listed.load(Ordering::Relaxed) == 1).await;
    s.privacy.local_only = true;
    engine.apply(&s);
    eventually("the reason", || !fakes.recorder.notices().is_empty()).await;
    let codes: Vec<_> = fakes.recorder.notices().into_iter().map(|n| n.code).collect();
    assert_eq!(codes, [Some(ErrorCode::ProviderNotConfigured)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_waits_for_voices_that_were_forbidden() {
    let mut s = settings(true);
    s.dubbing.service.connection_id = "cloud".into();
    let (engine, fakes) = engine(&[], s.clone());
    engine.start().await.unwrap();
    // The session looks for a voice that the user has named by its id, and the provider does not answer.
    fakes.script.hold_voices.store(true, Ordering::Relaxed);
    let voice = VoiceRef { connection_id: "cloud".into(), voice_id: "zoe".into() };
    s.dubbing.voices.insert("vi".into(), voice);
    engine.apply(&s);
    eventually("the provider is asked", || fakes.script.listed.load(Ordering::Relaxed) == 2).await;
    s.privacy.local_only = true;
    s.translation.service.model = Some("Other".into());
    engine.apply(&s);
    eventually("the other translator", || engine.status().translation.is_some_and(|t| t.name == "Other")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unusable_recogniser_ends_the_session_with_its_reason() {
    let (engine, fakes) = engine(&LINE, settings(false));
    fakes.script.is_cloud.store(true, Ordering::Relaxed);
    fakes.script.texts.lock().unwrap().push_back(Err(problem(ErrorCode::QuotaExceeded)));
    engine.start().await.unwrap();
    eventually("the session ends", || engine.status().state == EngineState::Failed).await;
    assert_eq!(engine.status().error.unwrap().code, ErrorCode::QuotaExceeded);
    assert_eq!(fakes.sound.running.load(Ordering::Relaxed), 0);
    // The next start works.
    assert_eq!(engine.start().await.unwrap().state, EngineState::Listening);
    assert_eq!(engine.status().error, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_line_that_cannot_be_recognised_is_marked() {
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..]].concat(), settings(false));
    // The first attempt is made while the pause lasts, the second one for the finished line. A busy
    // computer leaves the first one out.
    fakes.script.texts.lock().unwrap().extend([(); 2].map(|()| Err(problem(ErrorCode::Timeout))));
    engine.start().await.unwrap();
    let has_failed = |l: &TranscriptSegment| l.transcription_status == TranscriptionStatus::Failed;
    eventually("the first line is marked", || engine.segments().first().is_some_and(has_failed)).await;
    fakes.script.texts.lock().unwrap().clear();
    fakes.sound.go_on();
    eventually("the second line", || done(&engine, 1)).await;
    let first = &engine.segments()[0];
    assert!(has_failed(first) && first.error.is_some() && first.original_text.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn lines_are_spoken_in_order_and_the_original_is_turned_down() {
    let mut s = settings(true);
    s.dubbing.tuning.speed = 1.2;
    s.dubbing.tuning.pitch = 2.0;
    let (engine, fakes) = engine(&[LINE, LINE, LINE].concat(), s);
    // The first translation arrives after the others.
    fakes.script.is_cloud.store(true, Ordering::Relaxed);
    fakes.script.first_translation_ms.store(400, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("three spoken lines", || fakes.sound.played.lock().unwrap().len() == 3).await;
    let played = fakes.sound.played.lock().unwrap().clone();
    let order: Vec<_> = engine.segments().iter().map(|l| l.sequence).collect();
    assert_eq!(played.iter().map(|p| p.sequence).collect::<Vec<_>>(), order);
    assert!(played.iter().all(|p| p.speed >= 1.2 && p.pitch == 2.0 && p.samples == 12_000), "{played:?}");
    eventually("the original is back", || fakes.sound.volumes.lock().unwrap().last() == Some(&1.0)).await;
    assert!(fakes.sound.volumes.lock().unwrap().contains(&0.2));
    eventually("all are marked as spoken", || engine.segments().iter().all(|l| l.voice_status == VoiceStatus::Played))
        .await;
    let first = engine.segments().remove(0);
    assert!(first.latency.voice_ms.is_some() && first.latency.voice_delay_ms.is_some());
    assert_eq!(engine.recordings().get(&first.id).unwrap().samples.len(), 12_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_is_being_spoken_hurries_when_the_next_one_waits() {
    let mut s = settings(true);
    s.dubbing.tuning.speed = 1.2;
    // The first line begins at the normal speed, however late it is.
    s.dubbing.catch_up = false;
    let (engine, fakes) = engine(&[LINE, LINE].concat(), s.clone());
    // Two online voices arrive slowly and at the same time.
    fakes.script.is_cloud.store(true, Ordering::Relaxed);
    fakes.script.hold_voice.store(true, Ordering::Relaxed);
    fakes.sound.goes_on.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let voice = |at: usize| engine.segments().get(at).map(|line| line.voice_status);
    let second_waits = || (voice(0), voice(1)) == (Some(VoiceStatus::Playing), Some(VoiceStatus::Ready));
    eventually("the second line waits for the first one", second_waits).await;
    s.dubbing.catch_up = true;
    engine.apply(&s);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let speeds = || fakes.sound.speeds.lock().unwrap().clone();
    assert!(speeds().is_empty(), "a voice that still arrives would break into pieces");

    fakes.script.hold_voice.store(false, Ordering::Relaxed);
    eventually("a faster voice", || speeds().last().is_some_and(|speed| *speed > 1.2 * 1.15)).await;
    assert!(speeds().is_sorted() && speeds().iter().all(|speed| *speed <= 1.2 * 1.36), "{:?}", speeds());
    assert!(fakes.sound.played.lock().unwrap().is_empty(), "the first line is not over");
    fakes.sound.goes_on.store(false, Ordering::Relaxed);
    eventually("both lines", || fakes.sound.played.lock().unwrap().len() == 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_fails_does_not_stop_the_others() {
    // The provider can also have lost the voice of the first speaker for good.
    for code in [ErrorCode::ProviderFailed, ErrorCode::NotFound] {
        let (engine, fakes) = engine(&[LINE, LINE].concat(), settings(true));
        fakes.script.voices.lock().unwrap().push_back(problem(code));
        engine.start().await.unwrap();
        eventually("the second line is spoken", || fakes.sound.played.lock().unwrap().len() == 1).await;
        let line = engine.segments().remove(0);
        assert_eq!((line.voice_status, line.translation_status), (VoiceStatus::Failed, TranslationStatus::Done));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn subtitles_do_not_depend_on_the_voice() {
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..]].concat(), settings(true));
    let refuse = |code: Option<ErrorCode>| *fakes.script.refuse_voices.lock().unwrap() = code.map(problem);
    refuse(Some(ErrorCode::Offline));
    let status = engine.start().await.unwrap();
    assert_eq!((status.state, status.speech), (EngineState::Listening, None));
    eventually("a line without a voice", || done(&engine, 1)).await;
    let attempts = || fakes.script.listed.load(Ordering::Relaxed);
    eventually("the voice is tried again", || attempts() > 3).await;

    // The connection is back.
    refuse(None);
    eventually("there is a voice", || engine.status().speech.is_some()).await;
    fakes.sound.go_on();
    eventually("the next line is spoken", || fakes.sound.played.lock().unwrap().len() == 1).await;
    let titles: Vec<_> = fakes.recorder.notices().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["The voice is not available"], "once is enough");
}

#[tokio::test(flavor = "multi_thread")]
async fn subtitles_do_not_wait_for_an_online_voice_that_hangs() {
    let mut s = settings(true);
    s.dubbing.service.connection_id = "cloud".into();
    let (engine, fakes) = engine(&LINE, s);
    fakes.script.hold_voices.store(true, Ordering::Relaxed);
    let status = tokio::time::timeout(Duration::from_secs(20), engine.start()).await.unwrap().unwrap();
    assert_eq!((status.state, status.speech), (EngineState::Listening, None));
    eventually("a line without a voice", || done(&engine, 1)).await;
    fakes.script.hold_voices.store(false, Ordering::Relaxed);
    eventually("the voice comes later", || engine.status().speech.is_some()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_the_user_has_to_repair_is_not_tried_again() {
    for has_other_key in [true, false] {
        let mut s = settings(true);
        let (engine, fakes) = engine(&[], s.clone());
        *fakes.script.refuse_voices.lock().unwrap() = Some(problem(ErrorCode::InvalidApiKey));
        engine.start().await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(fakes.script.listed.load(Ordering::Relaxed), 1);
        *fakes.script.refuse_voices.lock().unwrap() = None;
        if has_other_key {
            engine.renew(Renewal::Connection("local".into()));
        } else {
            let voice = VoiceRef { connection_id: "local".into(), voice_id: "cleo".into() };
            s.dubbing.voices.insert("vi".into(), voice);
            engine.apply(&s);
        }
        eventually("there is a voice", || engine.status().speech.is_some()).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn half_a_voice_is_spoken_but_not_kept() {
    let (engine, fakes) = engine(&LINE, settings(true));
    *fakes.script.broken_voice.lock().unwrap() = Some(problem(ErrorCode::Offline));
    engine.start().await.unwrap();
    eventually("half the line is spoken", || fakes.sound.played.lock().unwrap().len() == 1).await;
    assert_eq!(fakes.sound.played.lock().unwrap()[0].samples, 4_800);
    let line = engine.segments().remove(0);
    assert!(engine.recordings().get(&line.id).is_none(), "nobody would ever hear the rest of it");
}

/// Gives the first line to a new speaker, who has a voice of their own.
fn give_away(engine: &Engine) {
    let speaker = engine.add_speaker(&engine.status().session_id.unwrap(), "Tom".into()).unwrap();
    assert_ne!(speaker.voice, engine.speakers()[0].voice);
    let patch = SegmentPatch { speaker_id: Some(speaker.id), ..Default::default() };
    engine.edit(&engine.segments()[0].id, &patch).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recording_has_the_words_and_the_voice_of_its_line() {
    type Correction = fn(&Engine);
    let corrections: [(Correction, bool); 3] = [
        (|engine| drop(correct(engine, 0, Some("Corrected."), None)), true),
        (|engine| drop(correct(engine, 0, None, Some("Bằng tay"))), false),
        (give_away, false),
    ];
    for (correct_it, is_kept) in corrections {
        // The user is faster than the voice, or the line was spoken before.
        for status in [VoiceStatus::Playing, VoiceStatus::Played] {
            let (engine, fakes) = engine(&LINE, settings(true));
            fakes.script.hold_voice.store(status == VoiceStatus::Playing, Ordering::Relaxed);
            engine.start().await.unwrap();
            eventually("the line is spoken", || engine.segments().iter().any(|l| l.voice_status == status)).await;
            correct_it(&engine);
            fakes.script.hold_voice.store(false, Ordering::Relaxed);
            eventually("the voice has ended", || fakes.sound.played.lock().unwrap().len() == 1).await;
            let line = engine.segments().remove(0);
            assert_eq!(engine.recordings().get(&line.id).is_some(), is_kept, "{status:?}: {line:?}");
        }
    }
}

#[test]
fn recordings_go_when_the_user_chooses_another_voice() {
    let (engine, _) = engine(&[], settings(true));
    let voice = |id: &str| lingua_types::VoiceRef { connection_id: "local".into(), voice_id: id.into() };
    let recording =
        crate::Recording { samples: vec![0.0; 10].into(), rate: 24_000, voice: voice("anna"), has_speed: true };
    engine.recordings().put("line", recording);
    let mut s = settings(true);
    s.dubbing.tuning.volume = 0.5;
    engine.apply(&s);
    assert!(engine.recordings().get("line").is_some());
    s.dubbing.voices.insert("vi".into(), voice("cleo"));
    engine.apply(&s);
    assert!(engine.recordings().get("line").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_without_words_is_not_spoken() {
    let (engine, fakes) = engine(&[LINE, LINE].concat(), settings(true));
    fakes.script.answers.lock().unwrap().push_back("...".into());
    engine.start().await.unwrap();
    let is_spoken = |l: &TranscriptSegment| l.voice_status == VoiceStatus::Played;
    eventually("the second line is spoken", || engine.segments().get(1).is_some_and(is_spoken)).await;
    let first = engine.segments().remove(0);
    assert_eq!((first.translated_text.as_deref(), first.voice_status), (Some("..."), VoiceStatus::Skipped));
    assert_eq!((first.error, fakes.recorder.notices().len()), (None, 0), "nothing is wrong");
    assert_eq!(fakes.script.spoken.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_original_can_be_muted_or_left_alone() {
    for (choice, wanted) in [(OriginalAudio::Mute, Some(0.002)), (OriginalAudio::Keep, None)] {
        let mut s = settings(true);
        s.audio.original_audio = choice;
        let (engine, fakes) = engine(&LINE, s);
        engine.start().await.unwrap();
        eventually("a spoken line", || fakes.sound.played.lock().unwrap().len() == 1).await;
        let volumes = fakes.sound.volumes.lock().unwrap().clone();
        assert_eq!(volumes.last().copied(), wanted, "{choice:?}");
        engine.stop().await;
        let restored = fakes.sound.volumes.lock().unwrap().last().copied();
        assert_eq!(restored, wanted.map(|_| 1.0));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_what_lingua_listens_to_is_turned_down() {
    let vlc = CaptureSource::Application { process_id: 7, executable: "vlc.exe".into(), name: "VLC".into() };
    let headphones = CaptureSource::Device { device_id: "headphones".into() };
    for (source, target) in [
        (CaptureSource::System, VolumeTarget::AllApplications),
        (vlc, VolumeTarget::Application(7)),
        (headphones, VolumeTarget::Device("headphones".into())),
    ] {
        let mut s = settings(true);
        s.audio.source = source;
        let (engine, fakes) = engine(&[], s);
        engine.start().await.unwrap();
        eventually("it is turned down", || fakes.sound.target.lock().unwrap().as_ref() == Some(&target)).await;
        engine.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_voice_setting_does_not_let_a_muted_original_through() {
    let mut s = settings(true);
    s.audio.original_audio = OriginalAudio::Mute;
    let (engine, fakes) = engine(&[], s.clone());
    let volumes = || fakes.sound.volumes.lock().unwrap().clone();
    engine.start().await.unwrap();
    eventually("the voice follows a slider that the user drags", || {
        s.dubbing.tuning.volume *= 0.99;
        engine.apply(&s);
        volumes().len() > 5
    })
    .await;
    assert!(volumes().ends_with(&[0.002; 3]), "{:?}", volumes());

    s.audio.source = CaptureSource::Application { process_id: 7, executable: "vlc.exe".into(), name: "VLC".into() };
    engine.apply(&s);
    eventually("another source is muted instead", || volumes().ends_with(&[1.0, 0.002])).await;
    s.audio.original_audio = OriginalAudio::Keep;
    engine.apply(&s);
    eventually("the original is back", || volumes().last() == Some(&1.0)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_silences_at_once_and_finishes_the_text() {
    let (engine, fakes) = engine(&[LINE, [Speech(1_600), Silence(0)]].concat(), settings(true));
    fakes.script.translation_ms.store(300, Ordering::Relaxed);
    engine.start().await.unwrap();
    // The second line has to be open as well, and longer than a noise. A busy computer hears it only later.
    // The meters are updated every 64 ms.
    eventually("the first line is spoken while somebody says the second one", || {
        let speaks = |l: &TranscriptSegment| matches!(l.voice_status, VoiceStatus::Playing | VoiceStatus::Played);
        engine.segments().first().is_some_and(speaks) && fakes.recorder.levels.load(Ordering::Relaxed) >= 50
    })
    .await;
    let started = Instant::now();
    engine.stop().await;
    assert!(started.elapsed() < Duration::from_secs(3));
    let lines = engine.segments();
    assert_eq!(lines.len(), 2, "the line that was cut off by STOP is missing");
    assert_eq!(lines[1].translation_status, TranslationStatus::Done);
    assert!(lines.iter().all(|l| matches!(l.voice_status, VoiceStatus::Played | VoiceStatus::Skipped)));
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_does_not_wait_for_a_provider_that_hangs() {
    let (engine, fakes) = engine(&LINE, settings(false));
    fakes.script.translation_ms.store(60_000, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("a line is being translated", || fakes.recorder.activity().translating == 1).await;
    engine.shut_down().await;
    let line = &engine.segments()[0];
    assert_eq!(line.translation_status, TranslationStatus::Failed);
    assert!(line.error.is_some());
    assert_eq!(fakes.recorder.activity().translating, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_is_visible_while_it_is_written() {
    let (engine, fakes) = engine(&LINE, settings(false));
    fakes.script.drafts.store(true, Ordering::Relaxed);
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let text = || engine.segments().first().and_then(|l| l.translated_text.clone());
    eventually("half a translation", || text().as_deref() == Some("half a")).await;
    assert_eq!(engine.segments()[0].translation_status, TranslationStatus::Translating);
    fakes.script.hold_translation.store(false, Ordering::Relaxed);
    eventually("the whole translation", || done(&engine, 1)).await;
    assert_eq!(text().as_deref(), Some("Tongue:vi: This is line 1."));
}

#[tokio::test(flavor = "multi_thread")]
async fn half_a_translation_does_not_stay() {
    let (engine, fakes) = engine(&LINE, settings(false));
    fakes.script.drafts.store(true, Ordering::Relaxed);
    fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::ProviderFailed));
    engine.start().await.unwrap();
    let status = || engine.segments().first().map(|l| l.translation_status);
    eventually("the translation fails", || status() == Some(TranslationStatus::Failed)).await;
    assert_eq!(engine.segments()[0].translated_text, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_during_loading_gives_up_the_start() {
    let (engine, fakes) = engine(&[], settings(false));
    fakes.script.loading_ms.store(30_000, Ordering::Relaxed);
    let starting = begin(&engine);
    eventually("loading", || engine.status().state == EngineState::Starting).await;
    assert_eq!(engine.stop().await.state, EngineState::Idle);
    assert_eq!(starting.await.unwrap().unwrap().state, EngineState::Idle);
    eventually("the device is released", || fakes.sound.running.load(Ordering::Relaxed) == 0).await;
    assert!(fakes.recorder.sessions.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_session_stays_until_a_new_one_has_started() {
    let (engine, fakes) = engine(&LINE, settings(true));
    engine.start().await.unwrap();
    eventually("a spoken line", || !fakes.sound.played.lock().unwrap().is_empty()).await;
    engine.stop().await;
    let id = engine.segments()[0].id.clone();
    let has_voice = || engine.recordings().get(&id).is_some();
    let correct = |text: &str| {
        let patch = SegmentPatch { original_text: Some(text.into()), ..Default::default() };
        engine.edit(&id, &patch).is_some_and(|line| line.original_text == text)
    };

    *fakes.script.refuse_recognizer.lock().unwrap() = Some(problem(ErrorCode::ModelNotInstalled));
    engine.start().await.unwrap_err();
    assert!(has_voice() && correct("After a failed start."));

    fakes.script.loading_ms.store(60_000, Ordering::Relaxed);
    let start = begin(&engine);
    eventually("a start", || engine.status().state == EngineState::Starting).await;
    assert!(correct("During a start."));
    engine.stop().await;
    start.await.unwrap().unwrap();
    assert!(correct("After a cancelled start."));

    fakes.script.loading_ms.store(0, Ordering::Relaxed);
    engine.start().await.unwrap();
    assert!(engine.segments().is_empty() && !has_voice());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_during_the_start_is_not_lost() {
    let (engine, fakes) = engine(&[], settings(false));
    fakes.script.loading_ms.store(100, Ordering::Relaxed);
    let starting = begin(&engine);
    eventually("the start begins", || engine.status().state != EngineState::Idle).await;
    engine.apply(&settings(true));
    starting.await.unwrap().unwrap();
    eventually("the voice is on", || engine.status().speech.is_some()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_user_forbids_during_the_start_holds_at_once() {
    let mut s = settings(true);
    // Without subtitles everything depends on the voice, so the start waits for it.
    s.features = OutputFeatures::preset(OperatingMode::VoiceDubbing);
    s.dubbing.service.connection_id = "cloud".into();
    let (engine, fakes) = engine(&[], s.clone());
    fakes.script.hold_voices.store(true, Ordering::Relaxed);
    begin(&engine);
    eventually("the provider is asked", || fakes.script.listed.load(Ordering::Relaxed) == 1).await;
    s.privacy.local_only = true;
    engine.apply(&s);
    eventually("the start goes on", || engine.status().state == EngineState::Listening).await;
    eventually("the reason", || !fakes.recorder.notices().is_empty()).await;
    assert_eq!(fakes.recorder.notices()[0].code, Some(ErrorCode::ProviderNotConfigured));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_is_ready_too_late_stays_silent() {
    let (engine, fakes) = engine(&[&[Gate], &LINE[..]].concat(), settings(true));
    fakes.script.loading_ms.store(100, Ordering::Relaxed);
    let starting = begin(&engine);
    // It is ready long before the recogniser.
    eventually("the voice loads", || fakes.script.listed.load(Ordering::Relaxed) == 1).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    engine.apply(&settings(false));
    starting.await.unwrap().unwrap();
    assert_eq!(engine.status().speech, None);
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert!(fakes.sound.played.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_is_switched_off_and_on_during_the_start_comes_back() {
    let (engine, fakes) = engine(&[&[Gate], &LINE[..]].concat(), settings(true));
    fakes.script.loading_ms.store(100, Ordering::Relaxed);
    fakes.script.hold_voices.store(true, Ordering::Relaxed);
    let starting = begin(&engine);
    eventually("the voice loads", || fakes.script.listed.load(Ordering::Relaxed) == 1).await;
    engine.apply(&settings(false));
    // Long enough to give it up.
    tokio::time::sleep(Duration::from_millis(20)).await;
    engine.apply(&settings(true));
    fakes.script.hold_voices.store(false, Ordering::Relaxed);
    starting.await.unwrap().unwrap();
    eventually("the voice is there again", || engine.status().speech.is_some()).await;
    fakes.sound.go_on();
    eventually("a spoken line", || fakes.sound.played.lock().unwrap().len() == 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_arrives_during_the_start_is_used() {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(&LINE, s);
    fakes.script.loading_ms.store(100, Ordering::Relaxed);
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    let starting = begin(&engine);
    eventually("the services are chosen", || engine.status().recognition.is_some()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    *fakes.script.quick.lock().unwrap() = Some("Quick".into());
    engine.renew(Renewal::Model(LocalModelKind::QuickTranslation));
    starting.await.unwrap().unwrap();
    eventually("the quick translator helps", || shows(&engine, "quick: This is line 1.")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_fails_says_why() {
    let (engine, fakes) = engine(&[], settings(false));
    *fakes.sound.refuse.lock().unwrap() = Some(problem(ErrorCode::NoAudioDevice));
    assert_eq!(engine.start().await.unwrap_err().code, ErrorCode::NoAudioDevice);
    assert_eq!(engine.status().state, EngineState::Failed);

    // Without subtitles, everything depends on the voice.
    let mut s = settings(true);
    s.features = OutputFeatures::preset(OperatingMode::VoiceDubbing);
    s.translation.target_language = "ko".into();
    engine.apply(&s);
    let error = engine.start().await.unwrap_err();
    assert_eq!(
        (error.code, error.message.as_str()),
        (ErrorCode::UnsupportedLanguage, "Voice has no voice for Korean.")
    );
    eventually("the device is released", || fakes.sound.running.load(Ordering::Relaxed) == 0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_does_not_depend_on_who_tells_speakers_apart() {
    let (engine, fakes) = engine(&LINE, settings(false));
    *fakes.script.refuse_identifier.lock().unwrap() = Some(problem(ErrorCode::ModelLoadFailed));
    engine.start().await.unwrap();
    eventually("a translated line", || done(&engine, 1)).await;
    let titles: Vec<_> = fakes.recorder.notices().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["Speakers cannot be told apart"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_does_not_depend_on_the_instant_text() {
    let mut s = settings(false);
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..]].concat(), s.clone());
    let error = problem(ErrorCode::ModelLoadFailed).with_hint("Close other programs.");
    *fakes.script.no_draft.lock().unwrap() = Some(error);
    engine.start().await.unwrap();
    eventually("a translated line", || done(&engine, 1)).await;
    let told = || fakes.recorder.notices().into_iter().map(|n| (n.title, n.message.unwrap())).collect::<Vec<_>>();
    let once = [("Live text comes later than usual".into(), "ModelLoadFailed happened. Close other programs.".into())];
    assert_eq!(told(), once);

    // The next recogniser has no draft either, and the user knows that already.
    s.recognition.service.model = Some("New ears".into());
    engine.apply(&s);
    eventually("the other recogniser", || engine.status().recognition.is_some_and(|r| r.name == "New ears")).await;
    fakes.sound.go_on();
    eventually("its first line", || done(&engine, 2)).await;
    assert_eq!(told(), once);

    engine.stop().await;
    engine.start().await.unwrap();
    assert_eq!(told().len(), 2, "every session says it once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recogniser_that_cannot_listen_is_not_used() {
    let mut s = settings(false);
    let (engine, fakes) = engine(&[], s.clone());
    let refuse = || *fakes.script.refuse_listening.lock().unwrap() = Some(problem(ErrorCode::ModelLoadFailed));
    refuse();
    assert_eq!(engine.start().await.unwrap_err().code, ErrorCode::ModelLoadFailed);
    assert_eq!(engine.status().state, EngineState::Failed);

    engine.start().await.unwrap();
    refuse();
    s.recognition.service.model = Some("New ears".into());
    engine.apply(&s);
    eventually("the reason", || !fakes.recorder.notices().is_empty()).await;
    assert_eq!(fakes.recorder.notices()[0].title, "The speech recognition was not changed");
    assert_eq!(engine.status().recognition.unwrap().name, "Ears");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_without_a_speaker_says_why() {
    let (engine, fakes) = engine(&[&[Gate], &LINE[..]].concat(), settings(false));
    engine.start().await.unwrap();
    *fakes.script.refuse_identifier.lock().unwrap() = Some(problem(ErrorCode::Internal));
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(engine.segments()[0].speaker_id, None);
    let titles: Vec<_> = fakes.recorder.notices().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["Speakers cannot be told apart"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn starting_twice_and_stopping_twice_is_harmless() {
    let (engine, fakes) = engine(&LINE, settings(true));
    let (a, b) = tokio::join!(engine.start(), engine.start());
    assert_eq!(a.unwrap().session_id, b.unwrap().session_id);
    assert_eq!(fakes.sound.opened.lock().unwrap().len(), 1);
    let (a, b) = tokio::join!(engine.stop(), engine.stop());
    assert_eq!((a.state, b.state), (EngineState::Idle, EngineState::Idle));
    assert_eq!(fakes.recorder.sessions.lock().unwrap().len(), 2, "started and finished once each");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_interruption_does_not_end_the_session_but_a_crash_does() {
    let takes = [Speech(1_600), Interrupted, Recovered, Speech(1_600), Silence(800), Gate, Crash];
    let (engine, fakes) = engine(&takes, settings(false));
    engine.start().await.unwrap();
    eventually("lines before and after the interruption", || done(&engine, 2)).await;
    fakes.sound.go_on();
    eventually("the session ends", || engine.status().state == EngineState::Failed).await;
    assert_eq!(engine.status().error.unwrap().code, ErrorCode::AudioDeviceLost);
    let titles: Vec<_> = fakes.recorder.notices().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["Listening was interrupted", "Listening again"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_that_slept_goes_on_as_after_a_pause() {
    let (engine, fakes) = engine(&[Speech(1_600), Gate, Slept, Speech(1_600), Silence(800)], settings(false));
    engine.start().await.unwrap();
    // The meters are updated every 64 ms.
    eventually("the line was heard", || fakes.recorder.levels.load(Ordering::Relaxed) >= 25).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    fakes.sound.go_on();
    eventually("this line and the next one", || done(&engine, 2)).await;
    let lines = engine.segments();
    let (before, after) = (&lines[0], &lines[1]);
    assert!(before.end_ms <= 1_600, "it ends before the sleep, at {} ms", before.end_ms);
    assert!(after.start_ms >= 1_750, "it starts after the sleep, at {} ms", after.start_ms);
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_change_a_running_session() {
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..]].concat(), settings(false));
    engine.start().await.unwrap();
    eventually("the first line", || done(&engine, 1)).await;

    let mut s = settings(true);
    s.translation.target_language = "ja".into();
    s.translation.service.model = Some("Other".into());
    engine.apply(&s);
    eventually("the services are ready", || {
        let status = engine.status();
        status.speech.is_some() && status.translation.is_some_and(|t| t.name == "Other")
    })
    .await;
    fakes.sound.go_on();
    let spoken = || engine.segments().into_iter().find(|l| l.voice_status == VoiceStatus::Played);
    eventually("a line in the new language is spoken", || spoken().is_some()).await;
    let line = spoken().unwrap();
    assert!(line.translated_text.unwrap().starts_with("Other:ja: "));
    assert_eq!(line.target_language, "ja");
    let request = fakes.script.translated.lock().unwrap().last().unwrap().clone();
    assert!(request.context.iter().all(|l| l.translation.as_ref().is_none_or(|t| t.contains(":ja:"))));

    s.features = OutputFeatures { original_subtitles: true, translated_subtitles: false, voice: false };
    engine.apply(&s);
    eventually("voice and translation are off", || {
        let status = engine.status();
        status.speech.is_none() && status.translation.is_none() && !status.features.voice
    })
    .await;
    engine.stop().await;
    assert!(engine.segments().iter().all(|l| l.translation_status != TranslationStatus::Pending));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_model_does_not_cut_the_line_that_is_being_spoken() {
    let takes = [Speech(1_600), Gate, Speech(1_600), Gate, Silence(800)];
    let (engine, fakes) = drafted(&takes, vec![vec![(200, " wear")]], &["Where are you?"]);
    engine.start().await.unwrap();
    eventually("the first words", || texts(&engine) == ["wear"]).await;
    *fakes.script.dialogue.lock().unwrap() = Some(vec![vec![(200, " where"), (700, " are"), (1_900, " you")]]);
    engine.renew(Renewal::Model(LocalModelKind::InstantText));
    eventually("the new model is there", || fakes.script.dialogue.lock().unwrap().is_none()).await;
    // Now the ears learn about it.
    tokio::time::sleep(Duration::from_millis(50)).await;
    fakes.sound.go_on();
    eventually("all words of the line, from the new model", || texts(&engine) == ["where are you"]).await;
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(texts(&engine), ["Where are you?"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_goes_on_whatever_is_installed_or_forbidden() {
    let mut s = settings(true);
    s.dubbing.auto_assign = false;
    let (engine, fakes) = engine(&LINE, s.clone());
    engine.start().await.unwrap();
    let voices = || -> Vec<_> { fakes.script.spoken.lock().unwrap().iter().map(|r| r.voice_id.clone()).collect() };
    eventually("a spoken line", || fakes.sound.played.lock().unwrap().len() == 1).await;
    let before = fakes.recorder.statuses().len();

    use LocalModelKind::*;
    fakes.script.has_new_voice.store(true, Ordering::Relaxed);
    let kinds = [Recognition, InstantText, Translation, QuickTranslation, SpeakerIdentification, Voice];
    for kind in kinds {
        engine.renew(Renewal::Model(kind));
    }
    s.privacy.local_only = true;
    let dora = VoiceRef { connection_id: "local".into(), voice_id: "dora".into() };
    s.dubbing.voices.insert("vi".into(), dora);
    // This is changed last.
    s.audio.source = device("headphones");
    *fakes.sound.takes.lock().unwrap() = LINE.to_vec();
    engine.apply(&s);
    eventually("the second line is spoken", || fakes.sound.played.lock().unwrap().len() == 2).await;
    assert_eq!(voices(), ["anna", "dora"]);
    assert_eq!(fakes.sound.silenced.load(Ordering::Relaxed), 0);
    assert!(fakes.recorder.statuses()[before..].iter().all(|status| status.speech.is_some()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_online_voice_comes_back_when_it_is_allowed_again() {
    let mut s = settings(true);
    s.privacy.local_only = true;
    s.dubbing.voices.insert("vi".into(), VoiceRef { connection_id: "cloud".into(), voice_id: "zoe".into() });
    let (engine, fakes) = engine(&[Gate], s.clone());
    engine.start().await.unwrap();
    let speaker = || engine.status().speech.map(|service| service.connection_id);
    assert_eq!(speaker().as_deref(), Some("local"));
    s.privacy.local_only = false;
    engine.apply(&s);
    eventually("the chosen voice", || speaker().as_deref() == Some("cloud")).await;

    fakes.sound.go_on();
    engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_audio_source_can_change_while_listening() {
    let (engine, fakes) = engine(&LINE, settings(false));
    engine.start().await.unwrap();
    eventually("the first line", || done(&engine, 1)).await;
    let first_end = engine.segments()[0].end_ms;
    *fakes.sound.takes.lock().unwrap() = LINE.to_vec();
    let app = CaptureSource::Application { process_id: 7, executable: "vlc.exe".into(), name: "VLC".into() };
    let mut s = settings(false);
    s.audio.source = app.clone();
    engine.apply(&s);
    eventually("the second line", || done(&engine, 2)).await;
    assert_eq!(*fakes.sound.opened.lock().unwrap(), [CaptureSource::System, app.clone()]);
    assert_eq!(engine.status().capture.unwrap().source, app);
    assert!(engine.segments()[1].start_ms >= first_end, "the clock must not start again");
    assert_eq!(fakes.sound.running.load(Ordering::Relaxed), 1, "the old capture still runs");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_microphone_that_cannot_be_opened_changes_nothing() {
    let (engine, fakes) = engine(&[&[Gate], &LINE[..]].concat(), settings(false));
    engine.start().await.unwrap();
    *fakes.sound.refuse.lock().unwrap() = Some(problem(ErrorCode::NoAudioDevice));
    let mut s = settings(false);
    s.audio.source = CaptureSource::Microphone { device_id: None };
    engine.apply(&s);
    eventually("the reason", || !fakes.recorder.notices().is_empty()).await;
    assert_eq!(fakes.recorder.notices()[0].title, "The audio source was not changed");
    // All applications are still the source, and what LINGUA plays is never a part of that.
    engine.sample(PreviewState::Playing);
    fakes.sound.go_on();
    eventually("a translated line", || done(&engine, 1)).await;
}

fn device(id: &str) -> CaptureSource {
    CaptureSource::Device { device_id: id.into() }
}

fn source(engine: &Engine) -> CaptureSource {
    engine.status().capture.unwrap().source
}

#[tokio::test(flavor = "multi_thread")]
async fn lingua_never_listens_to_the_device_it_speaks_on() {
    let mut s = settings(true);
    s.audio.source = device("speakers");
    let (engine, fakes) = engine(&[], s.clone());
    let capture = engine.start().await.unwrap().capture.unwrap();
    assert_eq!(capture.source, CaptureSource::System);
    assert!(capture.warning.is_some());
    engine.stop().await;
    // Another device for the voice makes it possible.
    s.audio.output_device_id = Some("headphones".into());
    engine.apply(&s);
    engine.start().await.unwrap();
    assert_eq!(fakes.sound.opened.lock().unwrap()[1], s.audio.source);
}

#[tokio::test(flavor = "multi_thread")]
async fn lingua_leaves_a_device_as_soon_as_its_voice_moves_there() {
    let mut s = settings(true);
    s.audio.source = device("speakers");
    let (engine, fakes) = engine(&[], s);
    // The voice follows the default device, which is the first one.
    fakes.sound.connect(&["headphones", "speakers"]);
    engine.start().await.unwrap();
    assert_eq!(source(&engine), device("speakers"));
    fakes.sound.connect(&["speakers"]);
    eventually("all applications are heard", || source(&engine) == CaptureSource::System).await;
    assert!(engine.status().capture.unwrap().warning.is_some());
    fakes.sound.connect(&["headphones", "speakers"]);
    eventually("the speakers are heard again", || source(&engine) == device("speakers")).await;
    let expected = [device("speakers"), CaptureSource::System, device("speakers")];
    assert_eq!(*fakes.sound.opened.lock().unwrap(), expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn lingua_forgets_the_line_that_has_its_own_voice_in_it() {
    let mut s = settings(true);
    s.audio.source = device("speakers");
    let (engine, fakes) = engine(&[Speech(1_600)], s);
    fakes.sound.connect(&["headphones", "speakers"]);
    engine.start().await.unwrap();
    eventually("a line is open", || fakes.recorder.activity().hearing_speech).await;
    engine.sample(PreviewState::Playing);
    fakes.sound.connect(&["speakers"]);
    eventually("all applications are heard", || source(&engine) == CaptureSource::System).await;
    engine.stop().await;
    assert!(engine.segments().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn lingua_leaves_a_device_that_stands_in_for_the_one_of_its_voice() {
    let mut s = settings(true);
    s.audio.source = device("speakers");
    s.audio.output_device_id = Some("headphones".into());
    let (engine, fakes) = engine(&[], s);
    engine.start().await.unwrap();
    assert_eq!(source(&engine), device("speakers"));
    // Another program uses the headphones alone.
    fakes.sound.tell(PlayerEvent::DeviceProblem(problem(ErrorCode::CaptureBlocked)));
    eventually("all applications are heard", || source(&engine) == CaptureSource::System).await;
    fakes.sound.tell(PlayerEvent::DeviceReady);
    eventually("the speakers are heard again", || source(&engine) == device("speakers")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_device_for_the_voice_does_not_stop_the_start() {
    let mut s = settings(true);
    s.audio.source = device("speakers");
    s.audio.output_device_id = Some("headset".into());
    let (engine, fakes) = engine(&LINE, s);
    engine.start().await.unwrap();
    assert_eq!(source(&engine), CaptureSource::System, "the voice plays on the speakers");
    eventually("the line is spoken", || fakes.sound.played.lock().unwrap().len() == 1).await;
    let titles: Vec<_> = fakes.recorder.notices().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["The device for the voice has a problem"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_voice_comes_with_the_first_device_for_it() {
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..]].concat(), settings(true));
    fakes.sound.connect(&[]);
    assert_eq!(engine.start().await.unwrap().speech, None);
    eventually("a line without a voice", || done(&engine, 1)).await;
    fakes.sound.connect(&["headset"]);
    eventually("there is a voice", || engine.status().speech.is_some()).await;
    fakes.sound.go_on();
    eventually("the next line is spoken", || fakes.sound.played.lock().unwrap().len() == 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_came_back_is_heard_again_once_it_stays() {
    let mut s = settings(false);
    s.audio.source = device("tv");
    let (engine, fakes) = engine(&[Gate, Replaced], s);
    fakes.sound.connect(&["speakers", "tv"]);
    engine.start().await.unwrap();
    fakes.sound.connect(&["speakers"]);
    fakes.sound.go_on();
    eventually("all applications are heard", || source(&engine) == CaptureSource::System).await;
    let many_looks = async || {
        let looks = || fakes.sound.looks.load(Ordering::Relaxed);
        let before = looks();
        eventually("many looks", || looks() > before + 20).await;
    };
    many_looks().await;

    // It comes and goes.
    fakes.sound.is_flaky.store(true, Ordering::Relaxed);
    fakes.sound.connect(&["speakers", "tv"]);
    many_looks().await;
    assert_eq!(*fakes.sound.opened.lock().unwrap(), [device("tv")]);

    fakes.sound.is_flaky.store(false, Ordering::Relaxed);
    eventually("the device is heard again", || source(&engine) == device("tv")).await;
    assert_eq!(*fakes.sound.opened.lock().unwrap(), [device("tv"), device("tv")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_in_the_target_language_is_not_translated() {
    let mut s = settings(true);
    s.recognition.source_language = None;
    let (engine, fakes) = engine(&[LINE, LINE].concat(), s);
    fakes.say(&["Anh đã ở đâu vậy? Em tìm anh từ sáng.", "Where have you been? I was looking for you."]);
    engine.start().await.unwrap();
    eventually("the English line", || done(&engine, 1)).await;
    let lines = engine.segments();
    assert_eq!(
        (lines[0].source_language.as_deref(), lines[0].translation_status),
        (Some("vi"), TranslationStatus::Skipped)
    );
    assert_eq!(
        (lines[1].source_language.as_deref(), lines[1].translation_status),
        (Some("en"), TranslationStatus::Done)
    );
    assert_eq!(fakes.script.translated.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_doubtful_guess_names_no_line_and_is_reported() {
    let mut s = settings(false);
    s.recognition.source_language = None;
    let (engine, fakes) = engine(&[LINE; 5].concat(), s);
    fakes.say(&["Where have you been?", "Oh, Sokolov.", "Sokolov!", "Hmm, Sokolov.", "I don't know."]);
    let guess = |(code, confidence): (&str, f32)| LanguageGuess { code: code.into(), confidence: Some(confidence) };
    let guesses = [("en", 0.99), ("pl", 0.4), ("vi", 0.3), ("ja", 0.5), ("en", 0.98)].map(guess);
    *fakes.script.guesses.lock().unwrap() = guesses.into();
    engine.start().await.unwrap();
    eventually("five lines", || done(&engine, 5)).await;
    assert!(engine.segments().iter().all(|l| l.source_language.as_deref() == Some("en")));
    let notices = fakes.recorder.notices();
    assert_eq!(notices.iter().filter(|n| n.code == Some(ErrorCode::UnsupportedLanguage)).count(), 1, "{notices:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_language_without_a_model_leaves_the_old_one_in_place() {
    let (engine, fakes) = engine(&[&LINE[..], &[Gate], &LINE[..]].concat(), settings(false));
    engine.start().await.unwrap();
    eventually("the first line", || done(&engine, 1)).await;
    *fakes.script.refuse_recognizer.lock().unwrap() = Some(problem(ErrorCode::ModelNotInstalled));
    let mut s = settings(false);
    s.recognition.source_language = Some("th".into());
    engine.apply(&s);
    eventually("the reason", || !fakes.recorder.notices().is_empty()).await;
    fakes.sound.go_on();
    eventually("the second line", || done(&engine, 2)).await;
    assert_eq!(engine.segments()[1].source_language.as_deref(), Some("en"));
    let hints = fakes.script.hints.lock().unwrap();
    assert!(hints.iter().all(|request| request.language.as_deref() == Some("en")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_speaker_gets_a_voice_that_fits() {
    let (engine, fakes) = engine(&[LINE, LINE, LINE].concat(), settings(true));
    // A man and a woman take turns. In his first line, he sounds like a woman.
    *fakes.script.man.lock().unwrap() = [-1.0, -5.0, 6.0].into();
    engine.start().await.unwrap();
    eventually("three spoken lines", || fakes.script.spoken.lock().unwrap().len() == 3).await;
    let speakers = engine.speakers();
    let voice = |i: usize| speakers[i].voice.as_ref().unwrap().voice_id.clone();
    assert_eq!((speakers[0].voice_type, voice(0).as_str()), (Gender::Male, "ben"));
    assert_eq!((speakers[1].voice_type, voice(1).as_str()), (Gender::Female, "cleo"));
}

#[tokio::test(flavor = "multi_thread")]
async fn every_speaker_gets_a_voice_and_the_user_can_change_it() {
    let (engine, fakes) = engine(&[LINE, LINE, LINE, LINE].concat(), settings(true));
    engine.start().await.unwrap();
    eventually("four spoken lines", || fakes.script.spoken.lock().unwrap().len() == 4).await;
    let speakers = engine.speakers();
    assert_eq!(speakers.len(), 2);
    assert_ne!(speakers[0].voice, speakers[1].voice);
    // A busy computer may generate a later line first.
    let voices: std::collections::HashSet<_> =
        fakes.script.spoken.lock().unwrap().iter().map(|r| r.voice_id.clone()).collect();
    assert_eq!(voices.len(), 2);

    let voice = lingua_types::VoiceRef { connection_id: "local".into(), voice_id: "cleo".into() };
    let patch = SpeakerPatch { name: Some(" Anna ".into()), voice: Some(voice.clone()), automatic_voice: None };
    let spoken = engine.segments().into_iter().find(|l| l.speaker_id.as_ref() == Some(&speakers[0].id)).unwrap();
    let recording =
        crate::Recording { samples: vec![0.0; 10].into(), rate: 24_000, voice: voice.clone(), has_speed: true };
    engine.recordings().put(&spoken.id, recording);
    let changed = engine.edit_speaker(&speakers[0].id, &patch).unwrap();
    assert_eq!((changed.name.as_deref(), changed.voice, changed.voice_locked), (Some("Anna"), Some(voice), true));
    assert!(engine.recordings().get(&spoken.id).is_none());
    let patch = SpeakerPatch { automatic_voice: Some(true), ..SpeakerPatch::default() };
    let changed = engine.edit_speaker(&speakers[0].id, &patch).unwrap();
    assert_eq!((changed.name.as_deref(), changed.voice.is_some(), changed.voice_locked), (Some("Anna"), true, false));
    let added = engine.add_speaker(&engine.status().session_id.unwrap(), "Tom".into()).unwrap();
    assert_eq!((added.number, added.voice.is_some()), (3, true));
    assert!(engine.add_speaker("another session", "Tom".into()).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_speaks_with_voices_that_it_does_not_list() {
    // On this computer, such a voice does not exist.
    for (connection, expected) in [("server", ["zoe", "max"]), ("local", ["anna", "anna"])] {
        let voice = |id: &str| VoiceRef { connection_id: connection.into(), voice_id: id.into() };
        let mut s = settings(true);
        s.dubbing.service.connection_id = connection.into();
        s.dubbing.auto_assign = false;
        s.dubbing.voices.insert("vi".into(), voice("tom"));
        let (engine, fakes) = engine(&[&[Gate], &LINE[..], &[Gate], &LINE[..], &LINE[..]].concat(), s.clone());
        engine.start().await.unwrap();
        let spoken = |count: usize| fakes.script.spoken.lock().unwrap().len() == count;

        // The voice for the language.
        s.dubbing.voices.insert("vi".into(), voice("zoe"));
        engine.apply(&s);
        fakes.sound.go_on();
        eventually("a spoken line", || spoken(1)).await;
        // The voice of a speaker. This one also says the third line.
        let patch = SpeakerPatch { voice: Some(voice("max")), ..Default::default() };
        engine.edit_speaker(&engine.speakers()[0].id, &patch).unwrap();
        fakes.sound.go_on();
        eventually("three spoken lines", || spoken(3)).await;
        let spoken = fakes.script.spoken.lock().unwrap();
        assert_eq!([&spoken[0].voice_id, &spoken[2].voice_id], expected);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_is_loaded_before_somebody_needs_it() {
    for (tells_speakers_apart, voices) in [(true, &["anna", "ben"][..]), (false, &["anna"])] {
        let mut s = settings(true);
        s.recognition.identify_speakers = tells_speakers_apart;
        let (engine, fakes) = engine(&[Gate], s.clone());
        engine.start().await.unwrap();
        let loaded = || fakes.script.prepared.lock().unwrap().clone();
        eventually("the voices of everybody, a man and a woman", || loaded().len() == voices.len()).await;
        assert_eq!(loaded(), voices);

        // Nobody has said a word yet.
        let cleo = lingua_types::VoiceRef { connection_id: "local".into(), voice_id: "cleo".into() };
        s.dubbing.voices.insert("vi".into(), cleo);
        engine.apply(&s);
        eventually("the voice that the user has chosen", || loaded().len() > voices.len()).await;
        assert_eq!(loaded(), [voices, &["cleo"]].concat());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_that_the_user_chooses_speaks_at_once() {
    let mut s = settings(true);
    let (engine, fakes) = engine(&LINE, s.clone());
    engine.start().await.unwrap();
    eventually("a spoken line", || fakes.sound.played.lock().unwrap().len() == 1).await;
    let mut choose = |id: &str, threads| {
        let voice = lingua_types::VoiceRef { connection_id: "local".into(), voice_id: id.into() };
        s.dubbing.voices.insert("vi".into(), voice.clone());
        s.performance.threads = threads;
        engine.apply(&s);
        let engine = engine.clone();
        eventually("the speaker has this voice", move || engine.speakers()[0].voice.as_ref() == Some(&voice))
    };
    choose("cleo", None).await;
    // A service lists every voice that the user has named by its id.
    fakes.script.has_new_voice.store(true, Ordering::Relaxed);
    choose("dora", None).await;
    assert_eq!(fakes.sound.silenced.load(Ordering::Relaxed), 0, "the voice did not finish its line");
    // Something else changes too, and the voices have to be loaded again.
    choose("anna", Some(2)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_voice_speaks_as_soon_as_it_is_installed() {
    let dora = VoiceRef { connection_id: "local".into(), voice_id: "dora".into() };
    let mut s = settings(true);
    s.dubbing.voices.insert("vi".into(), dora.clone());
    let (engine, fakes) = engine(&LINE, s);
    fakes.script.offers_new_voice.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("a spoken line", || fakes.sound.played.lock().unwrap().len() == 1).await;
    let voice = || engine.speakers()[0].voice.clone();
    let stand_in = voice();
    assert!(stand_in.is_some() && stand_in.as_ref() != Some(&dora));

    // Another voice is no reason to speak differently.
    let listed = || fakes.script.listed.load(Ordering::Relaxed);
    let before = listed();
    engine.renew(Renewal::Model(LocalModelKind::Voice));
    eventually("the voices are listed again", || listed() > before).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(voice(), stand_in);

    fakes.script.has_new_voice.store(true, Ordering::Relaxed);
    engine.renew(Renewal::Model(LocalModelKind::Voice));
    eventually("the speaker has the chosen voice", || voice().as_ref() == Some(&dora)).await;
    assert_eq!(fakes.sound.silenced.load(Ordering::Relaxed), 0, "the voice did not finish its line");
}

#[tokio::test(flavor = "multi_thread")]
async fn another_language_keeps_what_was_spoken() {
    let mut s = settings(true);
    s.dubbing.voices.insert("vi".into(), VoiceRef { connection_id: "local".into(), voice_id: "dora".into() });
    let (engine, fakes) = engine(&LINE, s.clone());
    fakes.script.offers_new_voice.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let has_recording = || engine.segments().first().is_some_and(|line| engine.recordings().get(&line.id).is_some());
    eventually("a line that was spoken by another voice", has_recording).await;

    let listed = || fakes.script.listed.load(Ordering::Relaxed);
    let before = listed();
    s.translation.target_language = "ja".into();
    engine.apply(&s);
    eventually("the voices for the new language", || listed() > before).await;
    // This one is carried out after the change of the language.
    let before = listed();
    engine.renew(Renewal::Model(LocalModelKind::Voice));
    eventually("the voices once more", || listed() > before).await;
    assert!(has_recording(), "no voice was installed, so the old line can be heard again");
}

#[tokio::test(flavor = "multi_thread")]
async fn corrections_win_over_late_results() {
    let (engine, fakes) = engine(&LINE, settings(false));
    fakes.script.translation_ms.store(300, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("a line is being translated", || fakes.recorder.activity().translating == 1).await;
    let id = correct(&engine, 0, None, Some("Bằng tay")).id;
    eventually("the late result arrives", || fakes.recorder.activity().translating == 0).await;
    let line = engine.segments().remove(0);
    assert_eq!(
        (line.translated_text.as_deref(), line.translation_status),
        (Some("Bằng tay"), TranslationStatus::Edited)
    );

    let line = correct(&engine, 0, Some("Corrected."), None);
    assert_eq!(line.transcription_status, TranscriptionStatus::Edited);
    assert_eq!(line.translated_text.as_deref(), Some("Bằng tay"), "it stays until the user asks for another one");
    assert_eq!(engine.retranslate(&id).unwrap().translation_status, TranslationStatus::Pending);
    eventually("the corrected line is translated", || done(&engine, 1)).await;
    let line = engine.segments().remove(0);
    assert_eq!(line.translated_text.as_deref(), Some("Tongue:vi: Corrected."));
    assert_eq!(line.latency.subtitle_delay_ms, None, "nobody was waiting for it");

    engine.stop().await;
    assert!(engine.retranslate(&id).is_none(), "nothing translates after the end");
    assert!(engine.edit("unknown", &SegmentPatch::default()).is_none());
    engine.forget(None);
    assert!(engine.segments().is_empty());
}

/// One line is being translated for as long as the test wants, and the next one waits for its turn.
async fn busy(rest: &[Take], voice: bool) -> (Engine, Fakes) {
    let (engine, fakes) = engine(&[&LINE[..], &LINE, rest].concat(), settings(voice));
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let is_busy = || fakes.script.translated.lock().unwrap().len() == 1 && engine.segments().len() == 2;
    eventually("two lines", is_busy).await;
    (engine, fakes)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translator_that_gives_up_leaves_corrected_lines_alone() {
    for is_switched_off in [false, true] {
        let (engine, fakes) = busy(&[], false).await;
        let typed = [correct(&engine, 0, None, Some("Một")), correct(&engine, 1, None, Some("Hai"))];
        if is_switched_off {
            let mut s = settings(false);
            s.features.translated_subtitles = false;
            engine.apply(&s);
            eventually("the translation is off", || engine.status().translation.is_none()).await;
        } else {
            fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::ProviderFailed));
        }
        fakes.script.hold_translation.store(false, Ordering::Relaxed);
        engine.stop().await;
        assert_eq!(engine.segments(), typed);
        assert_eq!(fakes.recorder.notices().len(), 0, "no translation is missing");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn corrected_words_are_translated_and_remembered() {
    let (engine, fakes) = busy(&[&[Gate], &LINE[..]].concat(), true).await;
    correct(&engine, 0, Some("Where is John?"), None);
    correct(&engine, 1, Some("He is late."), None);
    fakes.script.hold_translation.store(false, Ordering::Relaxed);
    eventually("both lines are spoken", || fakes.sound.played.lock().unwrap().len() == 2).await;
    fakes.sound.go_on();
    eventually("the third line", || done(&engine, 3)).await;
    let translated = engine.segments().into_iter().map(|l| l.translated_text.unwrap());
    let expected = ["Where is John?", "He is late.", "This is line 3."].map(|text| format!("Tongue:vi: {text}"));
    assert_eq!(translated.collect::<Vec<_>>(), expected);
    let context = fakes.script.translated.lock().unwrap().last().unwrap().context.clone();
    assert_eq!(context.into_iter().map(|l| l.translation.unwrap()).collect::<Vec<_>>(), expected[..2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_translation_is_spoken_at_once() {
    let (engine, fakes) = busy(&[], true).await;
    let typed = [correct(&engine, 0, None, Some("Một")), correct(&engine, 1, None, Some("Hai"))];
    // The translator is still busy with the first line.
    eventually("both lines are spoken", || fakes.sound.played.lock().unwrap().len() == 2).await;
    let played = fakes.sound.played.lock().unwrap().iter().map(|line| line.sequence).collect::<Vec<_>>();
    assert_eq!(played, typed.map(|line| line.sequence));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_is_corrected_before_its_turn_gets_another_voice() {
    let (engine, fakes) = engine(&[LINE, LINE].concat(), settings(true));
    // Several lines are translated at the same time, and the first one takes far too long.
    fakes.script.is_cloud.store(true, Ordering::Relaxed);
    fakes.script.first_translation_ms.store(600_000, Ordering::Relaxed);
    engine.start().await.unwrap();
    let has_voice = |count: usize| {
        let is_ready = |l: &TranscriptSegment| l.voice_status == VoiceStatus::Ready;
        fakes.script.spoken.lock().unwrap().len() == count && engine.segments().get(1).is_some_and(is_ready)
    };
    eventually("the second line has a voice", || has_voice(1)).await;
    let line = correct(&engine, 1, None, Some("Hai"));
    eventually("it has a voice for the new words", || has_voice(2)).await;
    let speaker_id = engine.segments()[0].speaker_id.clone();
    engine.edit(&line.id, &SegmentPatch { speaker_id, ..Default::default() }).unwrap();
    eventually("it has the voice of the other speaker", || has_voice(3)).await;
    correct(&engine, 0, None, Some("Một"));
    eventually("both lines are spoken", || fakes.sound.played.lock().unwrap().len() == 2).await;
    let spoken = fakes.script.spoken.lock().unwrap();
    let texts: Vec<_> = spoken.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(texts, ["Tongue:vi: This is line 2.", "Hai", "Hai", "Một"]);
    assert_ne!(spoken[1].voice_id, spoken[2].voice_id);
    assert_eq!(spoken[2].voice_id, spoken[3].voice_id);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_line_is_tried_again_in_silence_as_well() {
    let (engine, fakes) = paused(&[Silence(640)], false);
    fakes.script.translations.lock().unwrap().extend([(); 2].map(|()| problem(ErrorCode::ProviderFailed)));
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    let requests = || fakes.script.translated.lock().unwrap().len();
    eventually("the early attempt", || requests() == 1).await;
    fakes.sound.go_on();
    let is_final = || engine.segments()[0].transcription_status == TranscriptionStatus::Final;
    eventually("the line is finished", is_final).await;
    correct(&engine, 0, Some("Corrected."), None);
    fakes.script.hold_translation.store(false, Ordering::Relaxed);
    eventually("a translated line", || done(&engine, 1)).await;
    assert_eq!(engine.segments()[0].translated_text.as_deref(), Some("Tongue:vi: Corrected."));
    assert_eq!((requests(), fakes.recorder.notices().len()), (3, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_translator_loses_the_oldest_lines() {
    let takes: Vec<Take> = (0..10).flat_map(|_| LINE).collect();
    let (engine, fakes) = engine(&takes, settings(false));
    fakes.script.hold_translation.store(true, Ordering::Relaxed);
    engine.start().await.unwrap();
    eventually("ten lines", || engine.segments().len() == 10).await;
    let typed = correct(&engine, 1, None, Some("Bằng tay"));
    fakes.script.hold_translation.store(false, Ordering::Relaxed);
    eventually("the last line", || {
        engine.segments().last().is_some_and(|l| l.translation_status == TranslationStatus::Done)
    })
    .await;
    // The first line was in progress, and the user has finished the second one. Six lines may wait.
    let given_up: Vec<_> = engine
        .segments()
        .into_iter()
        .enumerate()
        .filter(|(_, l)| l.translation_status == TranslationStatus::Failed)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(given_up, [2]);
    assert_eq!(engine.segments()[1], typed);
}

#[tokio::test(flavor = "multi_thread")]
async fn measurements_arrive_every_second() {
    let mut s = settings(false);
    s.recognition.live_preview = true;
    let (engine, fakes) = engine(&[Speech(1_600), Gate, Silence(800)], s);
    engine.start().await.unwrap();
    eventually("the first words", || !texts(&engine).is_empty()).await;
    fakes.sound.go_on();
    eventually("measurements of a line", || {
        fakes.recorder.metrics().last().is_some_and(|m| m.subtitle_delay.samples == 1)
    })
    .await;
    let metrics = fakes.recorder.metrics().pop().unwrap();
    assert!(metrics.memory_mb > 0 && metrics.translation.last_ms.is_some() && metrics.live_text.last_ms.is_some());
    assert_eq!(metrics.network, lingua_types::NetworkState::NotNeeded);
}

/// More than a capture keeps for somebody who does not listen.
const TOO_MUCH: Take = Silence(20_000);

#[tokio::test(flavor = "multi_thread")]
async fn the_user_learns_once_that_sound_was_lost() {
    let (engine, fakes) = engine(&[Gate, TOO_MUCH], settings(false));
    let is_busy = |busy| fakes.script.hold_listening.store(busy, Ordering::Relaxed);
    engine.start().await.unwrap();
    is_busy(true);
    fakes.sound.go_on();
    eventually("a notice", || !fakes.recorder.notices().is_empty()).await;
    let notice = fakes.recorder.notices().remove(0);
    assert_eq!(notice.title, "LINGUA did not hear everything");
    let message = "Some words may be missing, because the computer was too busy. \
                   Choose a faster recognition model, or close other programs that keep the computer busy.";
    assert_eq!(notice.message.as_deref(), Some(message));
    is_busy(false);

    // Another source is lost in the same way.
    *fakes.sound.takes.lock().unwrap() = vec![Gate, TOO_MUCH];
    let mut s = settings(false);
    s.audio.source = CaptureSource::Microphone { device_id: None };
    engine.apply(&s);
    eventually("the other source", || source(&engine) == s.audio.source).await;
    is_busy(true);
    fakes.sound.go_on();
    let control = engine.session().unwrap().capture_control().unwrap();
    eventually("more sound is lost", || !control.lost().is_zero()).await;
    let looks = fakes.recorder.metrics().len();
    eventually("LINGUA has seen it", || fakes.recorder.metrics().len() > looks + 1).await;
    assert_eq!(fakes.recorder.notices().len(), 1);
    is_busy(false);
}

#[tokio::test(flavor = "multi_thread")]
async fn sound_that_is_lost_just_before_the_end_is_reported() {
    let (engine, fakes) = engine(&[Gate, TOO_MUCH], settings(false));
    engine.start().await.unwrap();
    eventually("a measurement, so the next one is a second away", || !fakes.recorder.metrics().is_empty()).await;
    fakes.script.hold_listening.store(true, Ordering::Relaxed);
    fakes.sound.go_on();
    let control = engine.session().unwrap().capture_control().unwrap();
    eventually("sound is lost", || !control.lost().is_zero()).await;
    fakes.script.hold_listening.store(false, Ordering::Relaxed);
    engine.stop().await;
    assert_eq!(fakes.recorder.notices().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_misses_the_sound_from_before_the_session() {
    let (engine, fakes) = engine(&[], settings(false));
    fakes.sound.early_blocks.store(600, Ordering::Relaxed);
    engine.start().await.unwrap();
    let control = engine.session().unwrap().capture_control().unwrap();
    assert!(!control.lost().is_zero(), "nothing was lost, so this test proves nothing");
    eventually("a measurement", || !fakes.recorder.metrics().is_empty()).await;
    assert_eq!(fakes.recorder.notices().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_memory_is_free_when_nobody_needs_the_models() {
    let mut s = settings(false);
    let (engine, fakes) = engine(&[], s.clone());
    let released = || fakes.script.released.swap(0, Ordering::Relaxed) > 0;
    engine.start().await.unwrap();
    engine.stop().await;
    engine.sample(PreviewState::Stopped);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!released(), "the user wants to keep the models");

    engine.start().await.unwrap();
    s.performance.keep_models_loaded = false;
    engine.apply(&s);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!released(), "the session needs the models");
    engine.stop().await;
    eventually("free memory after a session", released).await;

    engine.sample(PreviewState::Playing);
    engine.sample(PreviewState::Stopped);
    eventually("free memory after a voice sample", released).await;

    *fakes.script.refuse_recognizer.lock().unwrap() = Some(problem(ErrorCode::ModelLoadFailed));
    engine.start().await.unwrap_err();
    eventually("free memory after a failed start", released).await;

    s.performance.keep_models_loaded = true;
    engine.apply(&s);
    s.performance.keep_models_loaded = false;
    engine.apply(&s);
    eventually("free memory when the user wants it back", released).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_waits_until_the_memory_is_free() {
    let mut s = settings(false);
    s.performance.keep_models_loaded = false;
    let (engine, fakes) = engine(&[], s);
    // A start was cancelled, and one of its models is still loading.
    fakes.script.hold_release.store(true, Ordering::Relaxed);
    engine.free_memory();
    let released = |count: usize| fakes.script.released.load(Ordering::Relaxed) == count;
    eventually("the first attempt", || released(1)).await;
    let limit = Duration::from_secs(20);
    tokio::time::timeout(limit, engine.start()).await.unwrap().unwrap();
    engine.stop().await;
    eventually("the second attempt", || released(2)).await;
    tokio::time::timeout(limit, engine.shut_down()).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_session_keeps_its_lines_but_no_model() {
    let (engine, fakes) = engine(&LINE, settings(true));
    engine.start().await.unwrap();
    eventually("a spoken line", || !fakes.sound.played.lock().unwrap().is_empty()).await;
    engine.stop().await;
    // Only the test and the port that creates the services are left.
    eventually("no service", || Arc::strong_count(&fakes.script) == 2).await;
    assert_eq!(engine.segments().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_voice_waits_until_a_sample_is_over() {
    // The second voice is switched on while the sample plays.
    for has_voice in [true, false] {
        let (engine, fakes) = engine(&[&[Gate], &LINE[..]].concat(), settings(has_voice));
        engine.start().await.unwrap();
        engine.sample(PreviewState::Loading);
        engine.apply(&settings(true));
        eventually("the voice is on", || engine.status().speech.is_some()).await;
        fakes.sound.go_on();
        eventually("the voice is generated", || fakes.script.spoken.lock().unwrap().len() == 1).await;
        engine.sample(PreviewState::Playing);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(fakes.sound.played.lock().unwrap().is_empty());
        engine.sample(PreviewState::Stopped);
        eventually("the voice continues", || fakes.sound.played.lock().unwrap().len() == 1).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_sample_is_not_dialogue() {
    let microphone = CaptureSource::Microphone { device_id: None };
    // Samples play on the default device, the speakers.
    let sources = [(microphone, 1), (device("speakers"), 1), (device("headphones"), 2), (CaptureSource::System, 2)];
    for (source, lines) in sources {
        let mut s = settings(false);
        s.audio.source = source.clone();
        let part = [Gate, Speech(1_600), Silence(1_600)];
        let (engine, fakes) = engine(&[part, part].concat(), s);
        // The meters are updated every 64 ms.
        let heard = |parts: usize| fakes.recorder.levels.load(Ordering::Relaxed) >= parts * 50;
        engine.start().await.unwrap();
        engine.sample(PreviewState::Playing);
        fakes.sound.go_on();
        eventually("the sample was heard", || heard(1)).await;
        engine.sample(PreviewState::Stopped);
        fakes.sound.go_on();
        eventually("the line after it was heard", || heard(2)).await;
        engine.stop().await;
        assert_eq!(engine.segments().len(), lines, "{source:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sample_from_before_the_start_is_not_dialogue_either() {
    let mut s = settings(false);
    s.audio.source = CaptureSource::Microphone { device_id: None };
    let (engine, fakes) = engine(&[Gate, Speech(1_600), Silence(1_600)], s);
    engine.sample(PreviewState::Playing);
    engine.start().await.unwrap();
    fakes.sound.go_on();
    eventually("the sample was heard", || fakes.recorder.levels.load(Ordering::Relaxed) >= 50).await;
    engine.stop().await;
    assert!(engine.segments().is_empty());
}

#[test]
fn events_are_not_sent_for_nothing() {
    let (engine, fakes) = engine(&[], settings(false));
    engine.apply(&settings(false));
    assert_eq!(fakes.recorder.count(), 0);
    engine.apply(&settings(true));
    assert!(matches!(fakes.recorder.statuses().as_slice(), [status] if status.features.voice));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrected_key_works_at_once() {
    let (engine, fakes) = engine(&[&LINE[..], &[Take::Gate], &LINE[..]].concat(), settings(false));
    fakes.script.translations.lock().unwrap().push_back(problem(ErrorCode::InvalidApiKey));
    engine.start().await.unwrap();
    eventually("a refused line", || {
        engine.segments().first().is_some_and(|l| l.translation_status == TranslationStatus::Failed)
    })
    .await;
    for id in ["another connection", "local"] {
        engine.renew(Renewal::Connection(id.into()));
    }
    // Without new services the provider would be left alone for half a minute.
    let loaded = || fakes.recorder.statuses().iter().filter(|s| s.translation.is_some()).count();
    eventually("the new services", || loaded() > 0).await;
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    fakes.sound.go_on();
    eventually("a translated line", || {
        engine.segments().get(1).is_some_and(|l| l.translation_status == TranslationStatus::Done)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_of_the_last_session_takes_a_later_translation() {
    let (engine, _) = engine(&LINE, settings(false));
    engine.start().await.unwrap();
    eventually("a line", || done(&engine, 1)).await;
    engine.stop().await;
    let line = engine.segments()[0].clone();
    assert!(engine.retranslate(&line.id).is_none());
    let changed = engine.set_translation(&line, "Better").unwrap();
    assert_eq!(changed.translated_text.as_deref(), Some("Better"));
    assert_eq!((changed.translation_status, changed.revision), (TranslationStatus::Done, line.revision + 1));

    // The user was faster than the translator.
    let by_hand = SegmentPatch { translated_text: Some("Mine".into()), ..Default::default() };
    let mine = engine.edit(&line.id, &by_hand).unwrap();
    assert_eq!(engine.set_translation(&changed, "Too late").unwrap(), mine);
}
