//! Runs one model for the engine: loading, order of the work, cancellation.

use super::RecognitionModel;
use super::engine::Engine;
use super::split::{MAX_PIECE, append, pieces};
use crate::onnx;
use crate::speech::icu;
use async_trait::async_trait;
use lingua_audio::dsp::{SPEECH_RATE, peak};
use lingua_providers::{Recognition, RecognitionRequest, Said, SpeechRecognizer};
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode, Language, LanguageGuess, find_language};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

type Load = dyn Fn() -> AppResult<Box<dyn Engine>> + Send + Sync;
type Slot = Option<Box<dyn Engine>>;

/// Shorter audio holds no word, and quieter audio nobody hears. Some models invent text for both.
const MIN_SAMPLES: usize = SPEECH_RATE as usize / 10;
const MIN_PEAK: f32 = 1e-4;

/// One model. Loads on first use or in `prepare`, frees its memory in `release`.
///
/// The model works on one line at a time, in the order of the calls. A finished line ends all
/// previews that wait or run: they return `Cancelled`. Cohere then stops within milliseconds.
/// The other models cannot be stopped, so the next line waits until the running call is over.
pub struct LocalRecognizer {
    model: RecognitionModel,
    load: Arc<Load>,
    slot: Arc<tokio::sync::Mutex<Slot>>,
    /// Parent of the stop signals of all current previews.
    previews: Mutex<CancellationToken>,
}

impl LocalRecognizer {
    /// `folder` holds the files of the model. Nothing is read before the first use.
    pub fn new(model: RecognitionModel, folder: PathBuf, threads: usize) -> Self {
        Self::with_loader(model, move || model.load(&folder, threads.max(1)))
    }

    pub(super) fn with_loader(
        model: RecognitionModel,
        load: impl Fn() -> AppResult<Box<dyn Engine>> + Send + Sync + 'static,
    ) -> Self {
        Self { model, load: Arc::new(load), slot: Arc::default(), previews: Mutex::default() }
    }

    pub fn model(&self) -> RecognitionModel {
        self.model
    }

    /// Whether the model could begin with a line right now.
    pub(super) fn is_ready(&self) -> bool {
        self.slot.try_lock().is_ok_and(|slot| slot.is_some())
    }

    /// Transcribes a line whose language is not certain. The request may name the one that was heard before.
    /// When the model does not know it, it finds out by itself.
    pub(super) async fn transcribe_with_hint(
        &self,
        mut request: RecognitionRequest,
        cancel: &CancellationToken,
    ) -> AppResult<Recognition> {
        request.language = request.language.filter(|code| self.model.supports(code));
        self.transcribe(request, cancel).await
    }

    /// The language of a line, without its text. `None` when the model cannot tell or is not loaded.
    pub(super) async fn language_of(
        &self,
        samples: Arc<[f32]>,
        cancel: &CancellationToken,
    ) -> AppResult<Option<LanguageGuess>> {
        let model = self.model;
        let work = self.with_slot(move |slot| {
            let Some(engine) = slot else { return Ok(None) };
            engine.language(&samples).map_err(|e| broken(model, e))
        });
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(AppError::cancelled()),
            result = work => result,
        }
    }

    fn previews(&self) -> MutexGuard<'_, CancellationToken> {
        self.previews.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn end_previews(&self) {
        std::mem::take(&mut *self.previews()).cancel();
    }

    /// The signal that stops this request.
    fn admit(&self, preview: bool) -> CancellationToken {
        if preview {
            self.previews().child_token()
        } else {
            self.end_previews();
            CancellationToken::new()
        }
    }

    /// Runs `job` as soon as the model is free. The job keeps the model until it returns, even when
    /// nobody waits for the result any more.
    async fn with_slot<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Slot) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let mut slot = self.slot.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || job(&mut slot)).await.map_err(|error| {
            tracing::error!(%error, "speech recognition ended unexpectedly");
            AppError::internal("Speech recognition stopped unexpectedly.").with_hint("Start the translation again.")
        })?
    }
}

#[async_trait]
impl SpeechRecognizer for LocalRecognizer {
    fn capabilities(&self) -> Capabilities {
        self.model.capabilities()
    }

    async fn prepare(&self) -> AppResult<()> {
        let (model, load) = (self.model, self.load.clone());
        self.with_slot(move |slot| {
            if slot.is_none() {
                let mut engine = open(model, &*load)?;
                // The first run is slow because memory is reserved. The sound is a faint hum, because
                // digital silence ends before it reaches the model.
                let hum: Vec<f32> = (0..SPEECH_RATE).map(|i| (i as f32 * 0.08).sin() * 0.001).collect();
                engine.transcribe(&hum, None, None, None, &CancellationToken::new()).map_err(|e| broken(model, e))?;
                *slot = Some(engine);
            }
            Ok(())
        })
        .await
    }

    async fn transcribe(&self, request: RecognitionRequest, cancel: &CancellationToken) -> AppResult<Recognition> {
        let model = self.model;
        let language = request.language.as_deref().map(|code| model.check(code)).transpose()?;
        let stop = self.admit(request.preview);
        // Also reached when the caller drops this future.
        let _stop_the_model = stop.clone().drop_guard();
        let (load, stopped) = (self.load.clone(), stop.clone());
        let work = self.with_slot(move |slot| {
            if stopped.is_cancelled() {
                return Err(AppError::cancelled());
            }
            let engine = match slot {
                Some(engine) => engine,
                None => slot.insert(open(model, &*load)?),
            };
            let started = Instant::now();
            let recognition = recognize(engine.as_mut(), &request, language, &stopped).map_err(|e| broken(model, e))?;
            if stopped.is_cancelled() {
                return Err(AppError::cancelled());
            }
            tracing::debug!(
                model = model.id(),
                audio_ms = request.samples.len() * 1000 / SPEECH_RATE as usize,
                took_ms = started.elapsed().as_millis() as u64,
                preview = request.preview,
                "recognised a line"
            );
            Ok(recognition)
        });
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(AppError::cancelled()),
            () = stop.cancelled() => Err(AppError::cancelled()),
            result = work => result,
        }
    }

    /// Waits for a running call, because the memory is in use until then.
    async fn release(&self) {
        self.end_previews();
        let freed = self
            .with_slot(|slot| {
                *slot = None;
                Ok(())
            })
            .await;
        if let Err(error) = freed {
            tracing::error!(model = self.model.id(), %error, "a model could not be released");
        }
    }
}

fn open(model: RecognitionModel, load: &Load) -> AppResult<Box<dyn Engine>> {
    let started = Instant::now();
    let engine = load()?;
    tracing::info!(model = model.id(), took_ms = started.elapsed().as_millis() as u64, "loaded a recognition model");
    Ok(engine)
}

fn broken(model: RecognitionModel, failure: onnx::Failure) -> AppError {
    tracing::error!(model = model.id(), reason = failure.0, "speech recognition failed");
    AppError::new(ErrorCode::ProviderFailed, format!("{} could not process the audio.", model.name()))
        .with_hint("Start the translation again. If this happens often, choose another recognition model.")
}

fn recognize(
    engine: &mut dyn Engine,
    request: &RecognitionRequest,
    language: Option<&'static Language>,
    stop: &CancellationToken,
) -> onnx::Result<Recognition> {
    let requested = |l: &Language| LanguageGuess { code: l.code.to_owned(), confidence: None };
    let mut whole = Recognition { language: language.map(requested), ..Default::default() };
    let samples = &request.samples[..];
    if samples.len() < MIN_SAMPLES || peak(samples) < MIN_PEAK {
        return Ok(whole);
    }
    // Both kinds of Chinese sound the same, and the models read and write the simplified letters.
    let is_traditional = language.is_some_and(|l| l.code == "zh-Hant");
    let own = |text: &str| if is_traditional { icu::simplify(text) } else { text.to_owned() };
    let draft = request.draft.as_deref().map(own);
    let mut before = request.before.clone().map(|said| Said { text: own(&said.text), ..said });
    for piece in pieces(samples, MAX_PIECE) {
        if stop.is_cancelled() {
            break;
        }
        // A piece that tells its language decides for the rest, so that one line is not written in two.
        let known = whole.language.as_ref().and_then(|guess| find_language(&guess.code));
        let part = engine.transcribe(&samples[piece.clone()], known, draft.as_deref(), before.take().as_ref(), stop)?;
        append(&mut whole.text, &part.text);
        whole.language = whole.language.filter(LanguageGuess::is_certain).or(part.language);
        if request.words {
            let offset = (piece.start * 1000 / SPEECH_RATE as usize) as i64;
            whole.words.extend(part.words.into_iter().map(|mut word| {
                word.start_ms += offset;
                word.end_ms += offset;
                word
            }));
        }
    }
    if is_traditional {
        whole.text = icu::traditional(&whole.text);
        whole.words.iter_mut().for_each(|word| word.text = icu::traditional(&word.text));
    }
    Ok(whole)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use lingua_types::Word;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    /// What the stand-in models did, in order.
    pub type Log = Arc<Mutex<Vec<String>>>;

    /// Answers with the name of the language it was asked for.
    pub struct Fake {
        pub name: &'static str,
        pub log: Log,
    }

    impl Engine for Fake {
        fn transcribe(
            &mut self,
            samples: &[f32],
            language: Option<&'static Language>,
            _: Option<&str>,
            before: Option<&Said>,
            _stop: &CancellationToken,
        ) -> onnx::Result<Recognition> {
            let code = language.map_or("auto", |l| l.code);
            let before = before.map_or(String::new(), |said| format!(" after {}", said.text));
            let seconds = samples.len() / SPEECH_RATE as usize;
            self.log.lock().unwrap().push(format!("{} {code} {seconds}{before}", self.name));
            Ok(Recognition {
                text: format!(" {code}. "),
                language: language.is_none().then(|| LanguageGuess { code: "ja".into(), confidence: Some(0.9) }),
                words: vec![Word { text: code.into(), start_ms: 100, end_ms: 200 }],
            })
        }
    }

    /// Reports when a line starts and works until it is stopped, or until the test lets it go.
    struct Slow {
        started: mpsc::Sender<()>,
        go: mpsc::Receiver<()>,
        stoppable: bool,
    }

    impl Engine for Slow {
        fn transcribe(
            &mut self,
            _: &[f32],
            _: Option<&'static Language>,
            _: Option<&str>,
            _: Option<&Said>,
            stop: &CancellationToken,
        ) -> onnx::Result<Recognition> {
            self.started.send(()).unwrap();
            while !(self.stoppable && stop.is_cancelled()) {
                match self.go.recv_timeout(Duration::from_millis(2)) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
            }
            Ok(Recognition { text: "done".into(), ..Default::default() })
        }
    }

    fn slow(stoppable: bool) -> (Arc<LocalRecognizer>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (started, starts) = mpsc::channel();
        let (go, gate) = mpsc::channel();
        let engine = Mutex::new(Some(Slow { started, go: gate, stoppable }));
        let load = move || Ok(Box::new(engine.lock().unwrap().take().unwrap()) as Box<dyn Engine>);
        (Arc::new(LocalRecognizer::with_loader(RecognitionModel::Cohere, load)), starts, go)
    }

    pub fn request(seconds: usize, language: Option<&str>) -> RecognitionRequest {
        RecognitionRequest {
            samples: vec![0.1; seconds * SPEECH_RATE as usize].into(),
            language: language.map(Into::into),
            prompt: None,
            words: true,
            preview: false,
            draft: None,
            before: None,
        }
    }

    fn spawn(
        recognizer: &Arc<LocalRecognizer>,
        preview: bool,
        cancel: &CancellationToken,
    ) -> tokio::task::JoinHandle<AppResult<Recognition>> {
        let (recognizer, cancel) = (recognizer.clone(), cancel.clone());
        tokio::spawn(
            async move { recognizer.transcribe(RecognitionRequest { preview, ..request(1, None) }, &cancel).await },
        )
    }

    async fn wait_for(starts: mpsc::Receiver<()>) -> mpsc::Receiver<()> {
        tokio::task::spawn_blocking(move || {
            starts.recv_timeout(Duration::from_secs(5)).expect("the model did not start");
            starts
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn two_calls_at_the_same_time_load_once() {
        let (loads, log) = (Arc::new(AtomicUsize::new(0)), Log::default());
        let recognizer = LocalRecognizer::with_loader(RecognitionModel::Cohere, {
            let (loads, log) = (loads.clone(), log.clone());
            move || {
                std::thread::sleep(Duration::from_millis(20));
                loads.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(Fake { name: "cohere", log: log.clone() }))
            }
        });
        let cancel = CancellationToken::new();
        let (a, b, c) =
            tokio::join!(recognizer.prepare(), recognizer.prepare(), recognizer.transcribe(request(3, None), &cancel));
        a.and(b).unwrap();
        c.unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
        // One warm-up and one line.
        assert_eq!(*log.lock().unwrap(), ["cohere auto 1", "cohere auto 3"]);

        recognizer.release().await;
        recognizer.prepare().await.unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_failed_load_can_be_tried_again() {
        let attempts = AtomicUsize::new(0);
        let recognizer = LocalRecognizer::with_loader(RecognitionModel::Cohere, move || {
            if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(AppError::new(ErrorCode::ModelLoadFailed, "No memory."));
            }
            Ok(Box::new(Fake { name: "cohere", log: Log::default() }))
        });
        assert_eq!(recognizer.prepare().await.unwrap_err().code, ErrorCode::ModelLoadFailed);
        recognizer.prepare().await.unwrap();
    }

    #[tokio::test]
    async fn a_cancelled_line_returns_while_the_model_still_works() {
        let (recognizer, starts, go) = slow(false);
        let cancel = CancellationToken::new();
        let line = spawn(&recognizer, true, &cancel);
        let starts = wait_for(starts).await;
        cancel.cancel();
        assert!(line.await.unwrap().unwrap_err().is_cancelled());

        // The next line waits for the running call and then gets the model.
        let next = spawn(&recognizer, false, &CancellationToken::new());
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(starts.try_recv().is_err());
        go.send(()).unwrap();
        wait_for(starts).await;
        go.send(()).unwrap();
        assert_eq!(next.await.unwrap().unwrap().text, "done");
    }

    #[tokio::test]
    async fn a_finished_line_ends_running_and_waiting_previews() {
        let (recognizer, starts, go) = slow(true);
        let cancel = CancellationToken::new();
        let running = spawn(&recognizer, true, &cancel);
        let starts = wait_for(starts).await;
        let waiting = spawn(&recognizer, true, &cancel);
        tokio::task::yield_now().await;

        let finished = spawn(&recognizer, false, &cancel);
        assert!(running.await.unwrap().unwrap_err().is_cancelled());
        assert!(waiting.await.unwrap().unwrap_err().is_cancelled());
        let starts = wait_for(starts).await;
        go.send(()).unwrap();
        assert_eq!(finished.await.unwrap().unwrap().text, "done");

        // Later previews work again.
        let later = spawn(&recognizer, true, &cancel);
        wait_for(starts).await;
        go.send(()).unwrap();
        assert_eq!(later.await.unwrap().unwrap().text, "done");
    }

    #[tokio::test]
    async fn a_dropped_call_stops_the_model() {
        let (recognizer, starts, _go) = slow(true);
        let line = spawn(&recognizer, false, &CancellationToken::new());
        wait_for(starts).await;
        line.abort();
        // Only possible after the model is free again.
        tokio::time::timeout(Duration::from_secs(5), recognizer.release()).await.unwrap();
    }

    fn fake(model: RecognitionModel) -> (LocalRecognizer, Log) {
        let log = Log::default();
        let engine_log = log.clone();
        let load = move || Ok(Box::new(Fake { name: "fake", log: engine_log.clone() }) as Box<dyn Engine>);
        (LocalRecognizer::with_loader(model, load), log)
    }

    #[tokio::test]
    async fn the_requested_language_is_reported_back() {
        let (recognizer, _) = fake(RecognitionModel::Cohere);
        let cancel = CancellationToken::new();
        let line = recognizer.transcribe(request(1, Some("zh-Hant")), &cancel).await.unwrap();
        assert_eq!(line.text, "zh-Hant.");
        assert_eq!(line.language, Some(LanguageGuess { code: "zh-Hant".into(), confidence: None }));

        let error = recognizer.transcribe(request(1, Some("th")), &cancel).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
    }

    #[tokio::test]
    async fn chinese_comes_in_the_letters_that_were_asked_for() {
        /// Reads and writes simplified letters.
        struct Chinese(Log);
        impl Engine for Chinese {
            fn transcribe(
                &mut self,
                _: &[f32],
                _: Option<&'static Language>,
                draft: Option<&str>,
                before: Option<&Said>,
                _: &CancellationToken,
            ) -> onnx::Result<Recognition> {
                self.0.lock().unwrap().push(format!("{} {}", before.unwrap().text, draft.unwrap()));
                let words = vec![Word { text: "头发".into(), start_ms: 0, end_ms: 100 }];
                Ok(Recognition { text: "她的头发很长".into(), language: None, words })
            }
        }
        for (code, before, draft, text, word) in [
            ("zh-Hant", "我們發現", "她的頭髮", "她的頭髮很長", "頭髮"),
            ("zh-Hans", "我们发现", "她的头发", "她的头发很长", "头发"),
        ] {
            let log = Log::default();
            let notes = log.clone();
            let load = move || Ok(Box::new(Chinese(notes.clone())) as Box<dyn Engine>);
            let recognizer = LocalRecognizer::with_loader(RecognitionModel::Cohere, load);
            let line = RecognitionRequest {
                draft: Some(draft.into()),
                before: Some(Said { samples: vec![].into(), text: before.into() }),
                ..request(1, Some(code))
            };
            let line = recognizer.transcribe(line, &CancellationToken::new()).await.unwrap();
            assert_eq!((line.text.as_str(), line.words[0].text.as_str()), (text, word));
            assert_eq!(*log.lock().unwrap(), ["我们发现 她的头发"]);
        }
    }

    #[tokio::test]
    async fn a_long_line_is_recognised_in_pieces() {
        let (recognizer, log) = fake(RecognitionModel::WhisperSmall);
        let mut long = request(30, None);
        let line = recognizer.transcribe(long.clone(), &CancellationToken::new()).await.unwrap();
        // The language of the first piece holds for the rest.
        assert_eq!(line.text, "auto. ja.");
        assert_eq!(line.language.unwrap().confidence, Some(0.9));
        assert_eq!(line.words.len(), 2);
        assert_eq!(line.words[0].start_ms, 100);
        assert!((10_100..=20_100).contains(&line.words[1].start_ms), "{:?}", line.words);
        assert_eq!(line.words[1].end_ms - line.words[1].start_ms, 100);
        assert_eq!(log.lock().unwrap().len(), 2);

        // Only the first piece goes on from the line before.
        log.lock().unwrap().clear();
        long.before = Some(Said { samples: vec![0.1; 16_000].into(), text: "Hello".into() });
        recognizer.transcribe(long.clone(), &CancellationToken::new()).await.unwrap();
        let pieces: Vec<_> = log.lock().unwrap().iter().map(|piece| piece.ends_with(" after Hello")).collect();
        assert_eq!(pieces, [true, false]);

        long.words = false;
        assert!(recognizer.transcribe(long, &CancellationToken::new()).await.unwrap().words.is_empty());
    }

    #[tokio::test]
    async fn silence_never_reaches_the_model() {
        let (recognizer, log) = fake(RecognitionModel::QwenAsr);
        for samples in [vec![], vec![0.1; 500], vec![0.0; 16_000]] {
            let quiet = RecognitionRequest { samples: samples.into(), ..request(1, None) };
            let line = recognizer.transcribe(quiet, &CancellationToken::new()).await.unwrap();
            assert_eq!(line, Recognition::default());
        }
        assert!(log.lock().unwrap().is_empty());
    }
}
