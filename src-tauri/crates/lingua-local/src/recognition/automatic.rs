//! Chooses a model for every line.

use super::opinion::SecondOpinion;
use super::{LiveModel, LocalRecognizer, RecognitionModel, known};
use async_trait::async_trait;
use lingua_providers::{Listening, Live, Recognition, RecognitionRequest, SpeechRecognizer};
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio_util::sync::CancellationToken;

/// "Automatic": passes every line to the best installed model for its language.
pub struct AutomaticRecognizer {
    models: Vec<Arc<LocalRecognizer>>,
    /// Takes the lines while the language is detected, when one model knows languages that the other does not.
    opinion: Option<SecondOpinion>,
    /// Shows the words until the line is finished.
    live: Option<Arc<LiveModel>>,
    /// Why `prepare` could not load that model.
    failure: Mutex<Option<AppError>>,
    preferred: Mutex<Option<String>>,
}

impl AutomaticRecognizer {
    /// `models` are the installed ones, best first. [`RecognitionModel::ALL`] has a good order.
    pub fn new(models: Vec<Arc<LocalRecognizer>>, live: Option<Arc<LiveModel>>) -> Self {
        let opinion = SecondOpinion::new(&models);
        Self { models, opinion, live, failure: Mutex::default(), preferred: Mutex::default() }
    }

    /// The language the next session will ask for, `None` when it is detected. Call this before
    /// `prepare`, which then loads the right model. `capabilities` follows it as well.
    pub fn prefer(&self, language: Option<&str>) {
        *self.preferred.lock().unwrap_or_else(|e| e.into_inner()) = language.map(Into::into);
    }

    /// The model that would take the next line in the preferred language.
    pub fn model(&self) -> AppResult<RecognitionModel> {
        self.preferred().map(|m| m.model())
    }

    fn language(&self) -> Option<String> {
        self.preferred.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn failure(&self) -> MutexGuard<'_, Option<AppError>> {
        self.failure.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn preferred(&self) -> AppResult<&Arc<LocalRecognizer>> {
        self.choose(self.language().as_deref())
    }

    fn choose(&self, language: Option<&str>) -> AppResult<&Arc<LocalRecognizer>> {
        let Some(code) = language else {
            // Without a model that tells all its languages apart, any model is better than none.
            let detects = self.models.iter().find(|m| m.model().capabilities().language_detection);
            return detects.or(self.models.first()).ok_or_else(|| {
                not_installed("No speech recognition model is installed.", Some(RecognitionModel::ALL[0]))
            });
        };
        let name = known(code)?.name;
        self.models.iter().find(|m| m.model().supports(code)).ok_or_else(|| {
            not_installed(
                format!("No installed speech recognition model understands {name}."),
                RecognitionModel::best_for(code),
            )
        })
    }
}

fn not_installed(message: impl Into<String>, download: Option<RecognitionModel>) -> AppError {
    let error = AppError::new(ErrorCode::ModelNotInstalled, message);
    match download {
        Some(model) => error.with_hint(format!("Download {} in Settings, under Advanced.", model.name())),
        None => error.with_hint("Use an online service for this language."),
    }
}

#[async_trait]
impl SpeechRecognizer for AutomaticRecognizer {
    fn capabilities(&self) -> Capabilities {
        let detects = self.models.iter().any(|m| m.capabilities().language_detection);
        let chosen = self.preferred().map(|m| m.capabilities()).unwrap_or_default();
        Capabilities { language_detection: detects, ..chosen }
    }

    /// Loads the model for the preferred language.
    async fn prepare(&self) -> AppResult<()> {
        let chosen = self.preferred()?;
        if let Some(opinion) = &self.opinion {
            opinion.reset().await;
        }
        let writes_along = async {
            if let Some(live) = &self.live {
                let failure = live.prepare().await.err();
                *self.failure() = failure;
            }
        };
        tokio::join!(chosen.prepare(), writes_along).0
    }

    /// Frees the models for other languages, which can take a gigabyte each.
    async fn free_others(&self) {
        let Ok(chosen) = self.preferred() else { return };
        // The lines may have called for the second model already.
        let opinion = self.opinion.as_ref().filter(|_| self.language().is_none());
        let needed = [Some(chosen), opinion.and_then(SecondOpinion::asked)];
        let is_needed = |model| needed.iter().flatten().any(|needed| Arc::ptr_eq(needed, model));
        for other in self.models.iter().filter(|model| !is_needed(model)) {
            other.release().await;
        }
    }

    async fn transcribe(&self, request: RecognitionRequest, cancel: &CancellationToken) -> AppResult<Recognition> {
        match &self.opinion {
            Some(opinion) if self.language().is_none() => opinion.transcribe(request, cancel).await,
            _ => self.preferred()?.transcribe_with_hint(request, cancel).await,
        }
    }

    /// Everything works without the model that writes along, only later. When `prepare` could not load it, a
    /// second attempt would only take time.
    async fn listen(&self) -> AppResult<Listening> {
        let Some(live) = &self.live else { return Ok(Listening::WholeLines) };
        let failure = self.failure().take();
        let writer = match failure {
            Some(error) => Err(error),
            None => live.listen().await,
        };
        Ok(match writer {
            Ok(writer) => Listening::Live(Live { writer, is_draft: true }),
            Err(error) => Listening::WithoutDraft(error),
        })
    }

    async fn release(&self) {
        if let Some(opinion) = &self.opinion {
            opinion.reset().await;
        }
        if let Some(live) = &self.live {
            live.release().await;
        }
        for model in &self.models {
            model.release().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::local::tests::{Fake, Log, request};
    use super::*;
    use RecognitionModel::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn automatic(models: &[RecognitionModel]) -> (AutomaticRecognizer, Log) {
        let log = Log::default();
        let models = models.iter().map(|&model| {
            let log = log.clone();
            Arc::new(LocalRecognizer::with_loader(model, move || {
                log.lock().unwrap().push(format!("load {}", model.id()));
                Ok(Box::new(Fake { name: model.id(), log: log.clone() }))
            }))
        });
        (AutomaticRecognizer::new(models.collect(), None), log)
    }

    fn chosen(models: &[RecognitionModel], language: Option<&str>) -> RecognitionModel {
        automatic(models).0.choose(language).unwrap().model()
    }

    #[test]
    fn the_first_model_that_knows_the_language_is_chosen() {
        let all = &RecognitionModel::ALL;
        assert_eq!(chosen(all, Some("vi")), Cohere);
        assert_eq!(chosen(all, Some("ru")), Parakeet);
        assert_eq!(chosen(all, Some("th")), QwenAsr);
        assert_eq!(chosen(all, Some("ta")), WhisperSmall);
        assert_eq!(chosen(&[WhisperSmall, Cohere], Some("vi")), WhisperSmall);
    }

    #[test]
    fn without_a_language_a_model_is_chosen_that_can_tell() {
        assert_eq!(chosen(&RecognitionModel::ALL, None), Cohere);
        assert_eq!(chosen(&[Parakeet, QwenAsr], None), QwenAsr);
        assert_eq!(chosen(&[Parakeet], None), Parakeet);
    }

    #[test]
    fn a_missing_model_is_named_in_the_error() {
        let error = automatic(&[Cohere]).0.choose(Some("th")).err().unwrap();
        assert_eq!(error.code, ErrorCode::ModelNotInstalled);
        assert_eq!(error.message, "No installed speech recognition model understands Thai.");
        assert!(error.hint.unwrap().contains("Qwen3-ASR 0.6B"));

        let error = automatic(&[]).0.choose(None).err().unwrap();
        assert_eq!(error.code, ErrorCode::ModelNotInstalled);
        assert!(error.hint.unwrap().contains("Cohere"));

        let error = automatic(&RecognitionModel::ALL).0.choose(Some("tlh")).err().unwrap();
        assert_eq!(error.code, ErrorCode::UnsupportedLanguage);
    }

    #[tokio::test]
    async fn only_the_model_for_the_preferred_language_is_loaded() {
        let (automatic, log) = automatic(&RecognitionModel::ALL);
        automatic.prefer(Some("th"));
        automatic.prepare().await.unwrap();
        let line = automatic.transcribe(request(2, Some("th")), &CancellationToken::new()).await.unwrap();
        assert_eq!(line.text, "th.");
        assert_eq!(*log.lock().unwrap(), ["load qwen3-asr-0.6b", "qwen3-asr-0.6b auto 1", "qwen3-asr-0.6b th 2"]);
    }

    #[tokio::test]
    async fn a_model_stays_until_nobody_needs_it_any_more() {
        let (automatic, log) = automatic(&[Cohere, QwenAsr]);
        let loads = || std::mem::take(&mut *log.lock().unwrap()).into_iter().filter(|l| l.starts_with("load")).count();
        for language in [None, Some("th")] {
            automatic.prefer(language);
            automatic.prepare().await.unwrap();
            assert_eq!(loads(), 1);
        }
        // Whoever got the lines until now can go on with the first model.
        automatic.models[0].transcribe(request(2, None), &CancellationToken::new()).await.unwrap();
        assert_eq!(loads(), 0);
        // After that it gives its memory back.
        automatic.free_others().await;
        automatic.models[1].transcribe(request(2, None), &CancellationToken::new()).await.unwrap();
        assert_eq!(loads(), 0);
        automatic.models[0].transcribe(request(2, None), &CancellationToken::new()).await.unwrap();
        assert_eq!(loads(), 1);
    }

    #[tokio::test]
    async fn the_second_model_stays_as_long_as_the_dialogue_needs_it() {
        let (automatic, _) = automatic(&[Cohere, QwenAsr]);
        automatic.prepare().await.unwrap();
        // Nobody is sure about the language of these two lines.
        for sound in [0.2, 0.3] {
            let line = RecognitionRequest { samples: vec![sound; 32_000].into(), ..request(2, None) };
            automatic.transcribe(line, &CancellationToken::new()).await.unwrap();
        }
        automatic.free_others().await;
        let is_loaded = async {
            while !automatic.models[1].is_ready() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), is_loaded).await.expect("the second model is not there");
        automatic.free_others().await;
        assert!(automatic.models[1].is_ready());

        automatic.prefer(Some("en"));
        automatic.free_others().await;
        assert!(!automatic.models[1].is_ready());
    }

    #[tokio::test]
    async fn the_language_of_the_line_before_is_only_a_hint() {
        let (automatic, log) = automatic(&[Cohere, QwenAsr]);
        let mut texts = vec![];
        for language in [Some("en"), Some("th"), Some("da"), None] {
            let line = automatic.transcribe(request(2, language), &CancellationToken::new()).await.unwrap();
            texts.push(line.text);
        }
        assert_eq!(texts, ["en.", "auto.", "auto.", "auto."]);
        let loads = log.lock().unwrap().iter().filter(|l| l.starts_with("load")).count();
        assert_eq!(loads, 1, "Qwen3-ASR knows Thai, but nobody has chosen it");
    }

    #[tokio::test]
    async fn the_lines_do_not_depend_on_the_model_that_writes_along() {
        let (mut automatic, _) = automatic(&[Cohere]);
        assert!(matches!(automatic.listen().await, Ok(Listening::WholeLines)), "nobody wants to write along");

        let loads = Arc::new(AtomicUsize::new(0));
        let counter = loads.clone();
        automatic.live = Some(Arc::new(LiveModel::with_loader(move || {
            counter.fetch_add(1, Ordering::Relaxed);
            Err(crate::onnx::failed("no memory"))
        })));
        for start in 1..=2 {
            automatic.prepare().await.unwrap();
            let Listening::WithoutDraft(error) = automatic.listen().await.unwrap() else { panic!("somebody listens") };
            assert_eq!(error.code, ErrorCode::ModelLoadFailed);
            assert_eq!(loads.load(Ordering::Relaxed), start, "every start tries it once");
        }
        let line = automatic.transcribe(request(2, Some("en")), &CancellationToken::new()).await.unwrap();
        assert_eq!(line.text, "en.");
        // Also when nobody has prepared anything.
        assert!(matches!(automatic.listen().await, Ok(Listening::WithoutDraft(_))));
    }

    #[test]
    fn capabilities_follow_the_preferred_language() {
        let (automatic, _) = automatic(&RecognitionModel::ALL);
        automatic.prefer(Some("ru"));
        let abilities = automatic.capabilities();
        assert!(abilities.word_timestamps && abilities.language_detection);
        automatic.prefer(Some("vi"));
        assert!(!automatic.capabilities().word_timestamps);
        assert_eq!(super::tests::automatic(&[]).0.capabilities(), Capabilities::default());
    }
}
