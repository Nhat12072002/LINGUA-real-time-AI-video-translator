//! Chooses the model for every line: the quick ones answer at once, the large one knows more.

use super::quick::{ENGLISH, connects};
use async_trait::async_trait;
use lingua_providers::{ShowDraft, TranslationRequest, Translator};
use lingua_types::{AppResult, Capabilities, LatencyMode};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// These languages are built differently from English. The quick models lose the meaning more often
/// when they translate from them or into them: in 12 of 39 lines of film dialogue into Chinese,
/// Japanese and Korean, the large model in 5.
const FAR_FROM_ENGLISH: [&str; 6] = ["zh-Hans", "zh-Hant", "ja", "ko", "th", "hi"];

/// Whether the quick translation is as good as the one of the large model. Compared with lines of film
/// dialogue: from English into Vietnamese both were wrong in 7 of 50, from French, German, Spanish and
/// Russian into Vietnamese in 3 and 5 of 24.
pub fn quick_is_good_enough(source: &str, target: &str) -> bool {
    let is_far = |language: &str| FAR_FROM_ENGLISH.contains(&language);
    // The model from Vietnamese is the smallest and oldest of all. It misses the meaning of every second
    // colloquial line, and the large model, which reads the dialogue, of every fourth.
    source != "vi" && !is_far(source) && !is_far(target)
}

/// Passes every line to the quick models or to the large one.
pub struct AutomaticTranslator {
    pub quick: Arc<dyn Translator>,
    /// The languages of the quick models. English is always one of them.
    pub packs: Vec<&'static str>,
    pub large: Arc<dyn Translator>,
    pub mode: LatencyMode,
    /// The language of the next lines, `None` when it is detected.
    pub source: Option<String>,
    pub target: String,
    /// The user has a glossary. A line with one of its terms goes to the large model.
    pub terms: bool,
}

impl AutomaticTranslator {
    fn prefers_quick(&self, source: &str, target: &str) -> bool {
        connects(&self.packs, source, target)
            && match self.mode {
                LatencyMode::LowLatency => true,
                LatencyMode::Balanced => quick_is_good_enough(source, target),
                LatencyMode::Accuracy => false,
            }
    }

    /// Whether the session can begin before the large model is loaded.
    pub fn starts_quickly(&self) -> bool {
        match &self.source {
            Some(source) => self.prefers_quick(source, &self.target),
            None => self.packs.iter().chain(&[ENGLISH]).any(|source| self.prefers_quick(source, &self.target)),
        }
    }

    fn choose(&self, request: &TranslationRequest) -> &Arc<dyn Translator> {
        let source = request.source_language.as_deref();
        // Only the large model can use the terms of the glossary.
        if request.glossary.is_empty()
            && source.is_some_and(|source| self.prefers_quick(source, &request.target_language))
        {
            &self.quick
        } else {
            &self.large
        }
    }
}

#[async_trait]
impl Translator for AutomaticTranslator {
    fn capabilities(&self) -> Capabilities {
        self.large.capabilities()
    }

    fn accepts_drafts(&self, request: &TranslationRequest) -> bool {
        self.choose(request).accepts_drafts(request)
    }

    async fn prepare(&self) -> AppResult<()> {
        if !self.starts_quickly() {
            return self.large.prepare().await;
        }
        self.quick.prepare().await?;
        if self.source.is_none() || self.terms {
            // A line may need the large model: it has a term of the glossary, or a language that only
            // this model knows well. Loading it takes many seconds, and nobody has to wait for that now.
            let large = self.large.clone();
            tokio::spawn(async move {
                if let Err(error) = large.prepare().await {
                    tracing::warn!(%error, "the large translation model is not ready");
                }
            });
        }
        Ok(())
    }

    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String> {
        self.choose(request).translate(request, cancel).await
    }

    async fn translate_live(
        &self,
        request: &TranslationRequest,
        cancel: &CancellationToken,
        show: ShowDraft,
    ) -> AppResult<String> {
        self.choose(request).translate_live(request, cancel, show).await
    }

    async fn release(&self) {
        self.quick.release().await;
        self.large.release().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::{GlossaryEntry, GlossaryKind};
    use std::sync::Mutex;

    type Log = Arc<Mutex<Vec<&'static str>>>;

    /// Answers with its own name.
    struct Fake {
        name: &'static str,
        log: Log,
    }

    #[async_trait]
    impl Translator for Fake {
        fn capabilities(&self) -> Capabilities {
            Capabilities::default()
        }

        fn accepts_drafts(&self, _: &TranslationRequest) -> bool {
            self.name == "quick"
        }

        async fn prepare(&self) -> AppResult<()> {
            self.log.lock().unwrap().push(self.name);
            Ok(())
        }

        async fn translate(&self, _: &TranslationRequest, _: &CancellationToken) -> AppResult<String> {
            Ok(self.name.into())
        }
    }

    fn automatic(mode: LatencyMode, source: Option<&str>, target: &str) -> (AutomaticTranslator, Log) {
        let log = Log::default();
        let fake = |name| -> Arc<dyn Translator> { Arc::new(Fake { name, log: log.clone() }) };
        let translator = AutomaticTranslator {
            quick: fake("quick"),
            packs: vec!["vi", "ja", "fr"],
            large: fake("large"),
            mode,
            source: source.map(Into::into),
            target: target.into(),
            terms: false,
        };
        (translator, log)
    }

    fn request(source: Option<&str>, target: &str) -> TranslationRequest {
        TranslationRequest {
            text: "Hello.".into(),
            source_language: source.map(Into::into),
            target_language: target.into(),
            style: Default::default(),
            speaker: None,
            context: vec![],
            glossary: vec![],
        }
    }

    #[tokio::test]
    async fn the_mode_decides_about_speed_and_care() {
        use LatencyMode::{Accuracy, Balanced, LowLatency};
        for (source, target, expected) in [
            (Some("en"), "vi", ["quick", "quick", "large"]),
            (Some("fr"), "vi", ["quick", "quick", "large"]),
            (Some("en"), "ja", ["quick", "large", "large"]),
            (Some("vi"), "en", ["quick", "large", "large"]),
            (Some("vi"), "ja", ["quick", "large", "large"]),
            (Some("ja"), "vi", ["quick", "large", "large"]),
            // There is no pack for Korean, and nobody knows the last language.
            (Some("ko"), "vi", ["large"; 3]),
            (None, "vi", ["large"; 3]),
        ] {
            for (mode, expected) in [LowLatency, Balanced, Accuracy].into_iter().zip(expected) {
                let (translator, _) = automatic(mode, source, target);
                let request = request(source, target);
                let answer = translator.translate(&request, &CancellationToken::new()).await.unwrap();
                assert_eq!(answer, expected, "{source:?} to {target}, {mode:?}");
                assert_eq!(translator.accepts_drafts(&request), expected == "quick");
            }
        }
    }

    #[tokio::test]
    async fn only_the_large_model_knows_the_glossary() {
        let (translator, _) = automatic(LatencyMode::LowLatency, Some("en"), "vi");
        let never = CancellationToken::new();
        let mut line = request(Some("en"), "vi");
        assert_eq!(translator.translate(&line, &never).await.unwrap(), "quick");
        line.glossary.push(GlossaryEntry {
            id: "1".into(),
            source_term: "Hello".into(),
            target_term: "Xin chào".into(),
            source_language: None,
            target_language: None,
            kind: GlossaryKind::Term,
            case_sensitive: false,
            note: None,
            enabled: true,
            created_at: 0,
            updated_at: 0,
        });
        assert_eq!(translator.translate(&line, &never).await.unwrap(), "large");
        assert!(!translator.accepts_drafts(&line));
    }

    #[tokio::test]
    async fn a_session_does_not_wait_for_a_model_that_it_may_never_need() {
        let prepare = async |translator: AutomaticTranslator, log: Log| {
            translator.prepare().await.unwrap();
            let first = log.lock().unwrap().clone();
            tokio::task::yield_now().await;
            let all = log.lock().unwrap().clone();
            (first, all)
        };
        let prepared = async |mode, source, target| {
            let (translator, log) = automatic(mode, source, target);
            prepare(translator, log).await
        };
        let (quick, large) = (vec!["quick"], vec!["large"]);
        assert_eq!(prepared(LatencyMode::Balanced, Some("en"), "vi").await, (quick.clone(), quick.clone()));
        // The language is detected: it may be one for the large model.
        assert_eq!(prepared(LatencyMode::Balanced, None, "vi").await, (quick.clone(), vec!["quick", "large"]));
        let (translator, log) = automatic(LatencyMode::Balanced, Some("en"), "vi");
        let with_glossary = AutomaticTranslator { terms: true, ..translator };
        assert_eq!(prepare(with_glossary, log).await, (quick, vec!["quick", "large"]));
        assert_eq!(prepared(LatencyMode::Balanced, Some("ja"), "vi").await, (large.clone(), large.clone()));
        assert_eq!(prepared(LatencyMode::Accuracy, None, "vi").await, (large.clone(), large.clone()));
        assert_eq!(prepared(LatencyMode::Balanced, None, "ko").await, (large.clone(), large));
    }
}
