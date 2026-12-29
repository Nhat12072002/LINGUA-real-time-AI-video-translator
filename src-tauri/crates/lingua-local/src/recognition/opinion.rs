//! Asks a second model when the first one does not know the spoken language.

use super::{LocalRecognizer, RecognitionModel};
use lingua_audio::dsp::SPEECH_RATE;
use lingua_providers::{Recognition, RecognitionRequest, SpeechRecognizer};
use lingua_types::{AppResult, LANGUAGES, LanguageGuess};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

/// Shorter lines say too little about their language.
const LONG_LINE: usize = SPEECH_RATE as usize * 16 / 10;
/// Cohere is so sure of nine out of ten lines in the languages that it knows, with noise and music as well.
const SURE: f32 = 0.99;
/// So many doubtful lines in a row are no accident.
const DOUBTFUL_LINES: u32 = 2;
/// As much of a line as it takes to know it again.
const BEGINNING: usize = SPEECH_RATE as usize;
/// Out of so many lines that the second model takes, it is asked for the language of one. That costs half as
/// much as the line itself, and there is no hurry, because it knows the languages of the first model as well.
const ASKED: u32 = 3;

/// Two models for a language that is detected. The first one is better, and the second one knows more
/// languages. It takes a gigabyte of memory, so it is loaded only when the first one is in doubt.
pub struct SecondOpinion {
    first: Arc<LocalRecognizer>,
    second: Arc<LocalRecognizer>,
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    /// The first model was not sure about so many long lines in a row. This is the last one of them.
    doubtful: u32,
    last: Option<Arc<[f32]>>,
    /// The second model has heard a language that the first one does not know, so it takes the lines. So many
    /// long ones it has taken.
    second_leads: bool,
    taken: u32,
    /// Work beside the lines. It ends when the dialogue is over.
    loading: Option<AbortOnDropHandle<()>>,
    asking: Option<AbortOnDropHandle<()>>,
}

impl SecondOpinion {
    /// `None` when no other model knows more languages than the one that would take every line.
    /// `models` are the installed ones, best first.
    pub fn new(models: &[Arc<LocalRecognizer>]) -> Option<Self> {
        let mut detecting = models.iter().filter(|m| m.model().capabilities().language_detection);
        let first = detecting.next()?;
        let is_new = |model: RecognitionModel, code| model.supports(code) && !first.model().supports(code);
        let second = detecting.find(|m| LANGUAGES.iter().any(|l| is_new(m.model(), l.code)))?;
        Some(Self { first: first.clone(), second: second.clone(), state: Arc::default() })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub async fn transcribe(&self, request: RecognitionRequest, cancel: &CancellationToken) -> AppResult<Recognition> {
        // Only a whole line tells the language of the dialogue. A short one comes with the language of
        // the lines before.
        let tells = !request.preview && request.language.is_none() && request.samples.len() >= LONG_LINE;
        if self.second_takes(request.language.as_deref()) {
            match self.second.transcribe_with_hint(request.clone(), cancel).await {
                Ok(line) => {
                    if tells {
                        self.look_back(line.language.clone(), request.samples);
                    }
                    return Ok(line);
                }
                Err(error) if error.is_cancelled() => return Err(error),
                // The first model is still there.
                Err(_) => self.state().second_leads = false,
            }
        }
        let mut line = self.first.transcribe_with_hint(request.clone(), cancel).await?;
        let Some(guess) = line.language.clone().filter(|_| tells) else { return Ok(line) };
        if is_sure(&guess) {
            self.state().doubtful = 0;
            return Ok(line);
        }
        if !self.doubt(&request.samples) {
            return Ok(line);
        }
        if self.load() {
            // Nobody has to worry about the language as long as there is somebody else to ask.
            line.language = None;
            return Ok(line);
        }
        match self.foreign_line(request, cancel).await {
            Ok(Some(other)) => {
                self.state().second_leads = true;
                Ok(other)
            }
            Err(error) if error.is_cancelled() => Err(error),
            // The text of the first model is still there. The reason is in the log already.
            Ok(None) | Err(_) => {
                self.state().doubtful = 0;
                Ok(line)
            }
        }
    }

    /// Whether the second model takes a line that was spoken in this language, as far as it is known.
    fn second_takes(&self, language: Option<&str>) -> bool {
        let second_leads = self.state().second_leads;
        match language {
            Some(code) if self.first.model().supports(code) => false,
            Some(code) if self.second.model().supports(code) => second_leads || self.second.is_ready(),
            _ => second_leads,
        }
    }

    /// Takes note of a line whose language is in doubt. True when it is not the only one.
    fn doubt(&self, line: &Arc<[f32]>) -> bool {
        let mut state = self.state();
        // A line comes again when its speaker goes on after a pause. It counts once.
        let is_same = |last: &Arc<[f32]>| last[..BEGINNING] == line[..BEGINNING];
        if state.doubtful == 0 || !state.last.as_ref().is_some_and(is_same) {
            state.doubtful += 1;
        }
        state.last = Some(line.clone());
        state.doubtful >= DOUBTFUL_LINES
    }

    /// Loads the second model in the background, once. True until that is done.
    fn load(&self) -> bool {
        let mut state = self.state();
        let loading = state.loading.get_or_insert_with(|| {
            let second = self.second.clone();
            AbortOnDropHandle::new(tokio::spawn(async move {
                if let Err(error) = second.prepare().await {
                    tracing::warn!(%error, "there is no second opinion about the language");
                }
            }))
        });
        !loading.is_finished()
    }

    /// The line from the second model, when that hears a language that the first one does not know.
    async fn foreign_line(
        &self,
        request: RecognitionRequest,
        cancel: &CancellationToken,
    ) -> AppResult<Option<Recognition>> {
        let heard = certain(self.second.language_of(request.samples.clone(), cancel).await?);
        let Some(code) = heard.filter(|code| !self.first.model().supports(code)) else { return Ok(None) };
        let request = RecognitionRequest { language: Some(code), ..request };
        self.second.transcribe_with_hint(request, cancel).await.map(Some)
    }

    /// Finds out whether the second model still has to take the lines, after it has written one. A model that
    /// does not tell the language with the text is asked for it. Nobody waits for the answer, because the line
    /// is on its way already.
    fn look_back(&self, told: Option<LanguageGuess>, line: Arc<[f32]>) {
        let (first, second, shared) = (self.first.model(), self.second.clone(), self.state.clone());
        let judge = move |heard: Option<LanguageGuess>| {
            if certain(heard).is_some_and(|code| first.supports(&code)) {
                shared.lock().unwrap_or_else(|e| e.into_inner()).second_leads = false;
            }
        };
        if told.is_some() {
            return judge(told);
        }
        let mut state = self.state();
        state.taken += 1;
        if state.taken.is_multiple_of(ASKED) {
            state.asking = Some(AbortOnDropHandle::new(tokio::spawn(async move {
                judge(second.language_of(line, &CancellationToken::new()).await.ok().flatten());
            })));
        }
    }

    /// The second model, as soon as this dialogue has needed it. Nobody would load it again.
    pub fn asked(&self) -> Option<&Arc<LocalRecognizer>> {
        self.state().loading.is_some().then_some(&self.second)
    }

    /// Forgets the dialogue. Afterwards nobody loads the second model any more, so it can be released.
    pub async fn reset(&self) {
        let State { loading, asking, .. } = std::mem::take(&mut *self.state());
        for work in [loading, asking].into_iter().flatten() {
            work.abort();
            let _ = work.await;
        }
    }
}

/// Whether the first model knows the language that it hears.
fn is_sure(guess: &LanguageGuess) -> bool {
    guess.confidence.is_none_or(|confidence| confidence >= SURE)
}

/// The language of a guess that leaves no doubt.
fn certain(guess: Option<LanguageGuess>) -> Option<String> {
    guess.filter(LanguageGuess::is_certain).map(|guess| guess.code)
}

#[cfg(test)]
mod tests {
    use super::super::engine::Engine;
    use super::super::local::tests::{Log, request};
    use super::*;
    use crate::onnx;
    use RecognitionModel::*;
    use lingua_providers::Said;
    use lingua_types::{AppError, ErrorCode, Language};
    use std::sync::mpsc;
    use std::time::Duration;

    /// The value of a sound says what is spoken in it.
    const IN_ENGLISH: f32 = 0.1;
    const IN_POLISH: f32 = 0.2;
    const IN_RUSSIAN: f32 = 0.3;
    const IN_THAI: f32 = 0.4;
    const NOISE: f32 = 0.5;

    /// Stands for Cohere, which is the first model, or for one that knows Russian and Thai as well.
    struct Listener {
        model: RecognitionModel,
        log: Log,
    }

    impl Listener {
        fn hears(&self, sound: f32) -> Option<LanguageGuess> {
            let (code, confidence) = match (self.model, sound) {
                (_, IN_ENGLISH) => ("en", 0.999),
                (_, IN_POLISH) => ("pl", 0.9999),
                (Cohere, IN_RUSSIAN) => ("pl", 0.5),
                (Cohere, _) => ("vi", 0.9),
                (_, IN_RUSSIAN) => ("ru", 0.99),
                (_, IN_THAI) => ("th", 0.99),
                _ => return None,
            };
            Some(LanguageGuess { code: code.into(), confidence: Some(confidence) })
        }

        fn note(&self, what: &str) {
            self.log.lock().unwrap().push(format!("{} {what}", if self.model == Cohere { "first" } else { "second" }));
        }
    }

    impl Engine for Listener {
        fn transcribe(
            &mut self,
            samples: &[f32],
            language: Option<&'static Language>,
            _: Option<&str>,
            _: Option<&Said>,
            _: &CancellationToken,
        ) -> onnx::Result<Recognition> {
            self.note(language.map_or("writes", |l| l.code));
            // Qwen3-ASR does not say which language it writes.
            let guess = self.hears(samples[0]).filter(|_| language.is_none() && self.model != QwenAsr);
            Ok(Recognition { text: self.model.id().into(), language: guess, words: vec![] })
        }

        fn language(&mut self, samples: &[f32]) -> onnx::Result<Option<LanguageGuess>> {
            self.note("listens");
            Ok(self.hears(samples[0]))
        }
    }

    struct Scene {
        opinion: SecondOpinion,
        log: Log,
        /// Ends the loading of the second model.
        loaded: mpsc::Sender<AppResult<()>>,
    }

    impl Scene {
        fn new(second: RecognitionModel) -> Self {
            let log = Log::default();
            let (loaded, wait) = mpsc::channel::<AppResult<()>>();
            let wait = Mutex::new(wait);
            let listener = |model| {
                let log = log.clone();
                move || Box::new(Listener { model, log: log.clone() }) as Box<dyn Engine>
            };
            let (cohere, other) = (listener(Cohere), listener(second));
            let models = [
                Arc::new(LocalRecognizer::with_loader(Cohere, move || Ok(cohere()))),
                Arc::new(LocalRecognizer::with_loader(second, move || {
                    wait.lock().unwrap().recv().unwrap_or(Ok(()))?;
                    Ok(other())
                })),
            ];
            Self { opinion: SecondOpinion::new(&models).unwrap(), log, loaded }
        }

        /// The model that wrote the line, and the language that it reports.
        async fn write(&self, request: RecognitionRequest) -> (RecognitionModel, Option<String>) {
            let line = self.opinion.transcribe(request, &CancellationToken::new()).await.unwrap();
            (RecognitionModel::from_id(&line.text).unwrap(), line.language.map(|guess| guess.code))
        }

        /// What the models did since the last time.
        fn done(&self) -> Vec<String> {
            std::mem::take(&mut *self.log.lock().unwrap())
        }

        /// Waits for the work beside the lines.
        async fn rest(&self) {
            let is_busy = || {
                let state = self.opinion.state();
                [&state.loading, &state.asking].into_iter().flatten().any(|work| !work.is_finished())
            };
            let wait = async {
                while is_busy() {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            };
            tokio::time::timeout(Duration::from_secs(5), wait).await.expect("the work never ends");
        }

        /// The second model is there after two lines like this.
        async fn after_two(sound: f32, second: RecognitionModel) -> Self {
            let scene = Self::new(second);
            scene.write(line(sound, 1)).await;
            scene.write(line(sound, 2)).await;
            scene.loaded.send(Ok(())).unwrap();
            scene.rest().await;
            assert!(scene.opinion.second.is_ready());
            scene.done();
            scene
        }
    }

    /// A finished line of two seconds. The number makes it different from all others.
    fn line(sound: f32, number: u16) -> RecognitionRequest {
        let mut samples = vec![sound; 2 * SPEECH_RATE as usize];
        samples[1] = f32::from(number) / 1_000.0;
        RecognitionRequest { samples: samples.into(), ..request(2, None) }
    }

    fn told(code: &str) -> Option<String> {
        Some(code.into())
    }

    #[tokio::test]
    async fn a_language_that_the_first_model_does_not_know_goes_to_the_second() {
        let scene = Scene::new(QwenAsr);
        assert_eq!(scene.write(line(IN_THAI, 1)).await, (Cohere, told("vi")));
        // Now the second model is being loaded, and nobody waits for it.
        assert_eq!(scene.write(line(IN_THAI, 2)).await, (Cohere, None));
        assert_eq!(scene.write(line(IN_THAI, 3)).await, (Cohere, None));
        scene.loaded.send(Ok(())).unwrap();
        scene.rest().await;
        scene.done();
        assert_eq!(scene.write(line(IN_THAI, 4)).await, (QwenAsr, told("th")));
        assert_eq!(scene.done(), ["first writes", "second listens", "second th"]);

        // From now on it takes the lines at once, and the ones that are still being spoken.
        assert_eq!(scene.write(line(IN_THAI, 5)).await.0, QwenAsr);
        assert_eq!(scene.write(RecognitionRequest { preview: true, ..line(IN_THAI, 6) }).await.0, QwenAsr);
        assert_eq!(scene.write(request(1, Some("th"))).await, (QwenAsr, told("th")));
        assert_eq!(scene.done(), ["second writes", "second writes", "second th"]);
        assert_eq!(scene.write(request(1, Some("en"))).await, (Cohere, told("en")));
    }

    #[tokio::test]
    async fn the_first_model_gets_the_lines_back() {
        let scene = Scene::after_two(IN_THAI, QwenAsr).await;
        for number in 3..9 {
            assert_eq!(scene.write(line(IN_THAI, number)).await.0, QwenAsr);
            scene.rest().await;
        }
        let questions = scene.done().iter().filter(|work| *work == "second listens").count();
        assert_eq!(questions, 2, "it is not asked each time");
        let mut lines = 9..12;
        while scene.write(line(IN_ENGLISH, lines.next().unwrap())).await.0 == QwenAsr {
            scene.rest().await;
        }
        scene.done();
        assert_eq!(scene.write(line(IN_THAI, 12)).await, (Cohere, told("vi")));
        // The second model is still there.
        assert_eq!(scene.write(line(IN_THAI, 13)).await, (QwenAsr, told("th")));
        assert_eq!(scene.done(), ["first writes", "first writes", "second listens", "second th"]);
    }

    #[tokio::test]
    async fn a_model_that_tells_the_language_with_the_text_is_not_asked() {
        let scene = Scene::after_two(IN_THAI, WhisperSmall).await;
        for number in 3..9 {
            assert_eq!(scene.write(line(IN_THAI, number)).await, (WhisperSmall, told("th")));
        }
        assert_eq!(scene.write(line(IN_ENGLISH, 9)).await, (WhisperSmall, told("en")));
        assert_eq!(scene.done().iter().filter(|work| *work == "second listens").count(), 1);
        assert_eq!(scene.write(line(IN_ENGLISH, 10)).await, (Cohere, told("en")));
    }

    #[tokio::test]
    async fn russian_is_not_taken_for_polish() {
        let scene = Scene::after_two(IN_RUSSIAN, QwenAsr).await;
        assert_eq!(scene.write(line(IN_RUSSIAN, 3)).await, (QwenAsr, told("ru")));

        let scene = Scene::new(QwenAsr);
        for number in 1..9 {
            assert_eq!(scene.write(line(IN_POLISH, number)).await, (Cohere, told("pl")));
        }
        assert!(scene.opinion.state().loading.is_none(), "real Polish leaves no doubt");
    }

    #[tokio::test]
    async fn a_doubtful_line_now_and_then_is_no_reason_to_load_a_model() {
        let scene = Scene::new(QwenAsr);
        let grown = |times| {
            let samples = line(NOISE, 4).samples.repeat(times);
            RecognitionRequest { samples: samples.into(), ..line(NOISE, 4) }
        };
        let short = RecognitionRequest { samples: vec![NOISE; LONG_LINE - 1].into(), ..request(1, None) };
        let preview = RecognitionRequest { preview: true, ..line(NOISE, 5) };
        // The last line comes again and again, because its speaker goes on after each pause.
        for request in [line(NOISE, 1), line(IN_ENGLISH, 2), short, preview, grown(1), grown(2), grown(3)] {
            scene.write(request).await;
        }
        assert!(scene.opinion.state().loading.is_none());
        scene.write(line(NOISE, 6)).await;
        assert!(scene.opinion.state().loading.is_some());
    }

    #[tokio::test]
    async fn the_first_text_stays_when_the_second_model_knows_no_better() {
        let scene = Scene::after_two(NOISE, QwenAsr).await;
        assert_eq!(scene.write(line(NOISE, 3)).await, (Cohere, told("vi")));
        assert_eq!(scene.done(), ["first writes", "second listens"]);
        // It is not asked about every noise.
        assert_eq!(scene.write(line(NOISE, 4)).await, (Cohere, told("vi")));
        assert_eq!(scene.done(), ["first writes"]);
    }

    #[tokio::test]
    async fn a_second_model_that_cannot_be_loaded_changes_nothing() {
        let scene = Scene::new(QwenAsr);
        scene.loaded.send(Err(AppError::new(ErrorCode::ModelLoadFailed, "No memory."))).unwrap();
        scene.write(line(IN_THAI, 1)).await;
        scene.write(line(IN_THAI, 2)).await;
        scene.rest().await;
        // The session hears of the doubt again, and nobody tries to load it a second time.
        scene.loaded.send(Ok(())).unwrap();
        assert_eq!(scene.write(line(IN_THAI, 3)).await, (Cohere, told("vi")));
        scene.rest().await;
        assert!(!scene.opinion.second.is_ready());
    }

    #[tokio::test]
    async fn only_a_dialogue_that_needs_the_second_model_names_it() {
        let scene = Scene::new(QwenAsr);
        scene.write(line(IN_THAI, 1)).await;
        assert!(scene.opinion.asked().is_none());
        scene.write(line(IN_THAI, 2)).await;
        let asked = scene.opinion.asked().map(|model| model.model());
        assert_eq!(asked, Some(QwenAsr), "it is still being loaded");
        scene.loaded.send(Ok(())).unwrap();
        scene.opinion.reset().await;
        assert!(scene.opinion.asked().is_none());
    }

    #[tokio::test]
    async fn nothing_is_loaded_after_the_dialogue() {
        let scene = Scene::new(QwenAsr);
        scene.write(line(IN_THAI, 1)).await;
        scene.write(line(IN_THAI, 2)).await;
        assert!(scene.opinion.state().loading.is_some());
        scene.loaded.send(Ok(())).unwrap();
        scene.opinion.reset().await;
        scene.opinion.second.release().await;
        assert!(!scene.opinion.second.is_ready());
        // Everything starts from the beginning.
        assert_eq!(scene.write(line(IN_THAI, 3)).await, (Cohere, told("vi")));
        assert!(scene.opinion.state().loading.is_none());
    }

    #[test]
    fn only_a_model_that_knows_more_languages_is_asked() {
        let second = |models: &[RecognitionModel]| {
            let load = || Err(AppError::cancelled());
            let models: Vec<_> = models.iter().map(|m| Arc::new(LocalRecognizer::with_loader(*m, load))).collect();
            SecondOpinion::new(&models).map(|opinion| opinion.second.model())
        };
        assert_eq!(second(&[]), None);
        assert_eq!(second(&[Cohere]), None);
        assert_eq!(second(&[Cohere, Parakeet]), None, "Parakeet does not tell languages apart");
        assert_eq!(second(&RecognitionModel::ALL), Some(QwenAsr));
        assert_eq!(second(&[Cohere, WhisperSmall]), Some(WhisperSmall));
        assert_eq!(second(&[WhisperSmall, Cohere]), None);
    }
}
