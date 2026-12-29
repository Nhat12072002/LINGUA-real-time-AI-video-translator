//! Runs the translation model for the engine.

use super::DialogueTranslator;
use crate::onnx::{Failure, Graph};
use crate::worker::Worker;
use async_trait::async_trait;
use lingua_providers::{ShowDraft, TranslationRequest, Translator};
use lingua_types::{AppError, AppResult, Capabilities, ErrorCode, TranslationStyle};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use tokio_util::sync::CancellationToken;

/// Hy-MT3. It translates one line at a time, in the order of the calls, and
/// stops within one token when a call is cancelled.
pub struct LocalTranslator {
    model: Worker<DialogueTranslator>,
}

impl LocalTranslator {
    /// `folder` holds the files of the model. Nothing is read before the first use.
    pub fn new(folder: PathBuf, threads: usize) -> Self {
        let load = move || {
            let started = Instant::now();
            // An answer consists of many short runs. With threads that stay awake during a run, a line took
            // 8 % less time.
            let model = DialogueTranslator::load(&folder, &Graph::new(threads).eager()).map_err(not_loaded)?;
            tracing::info!(took_ms = started.elapsed().as_millis() as u64, "loaded the translation model");
            Ok(model)
        };
        Self { model: Worker::new(load) }
    }
}

#[async_trait]
impl Translator for LocalTranslator {
    fn capabilities(&self) -> Capabilities {
        Capabilities { streaming: true, context: true, glossary: true, ..Default::default() }
    }

    async fn prepare(&self) -> AppResult<()> {
        // The first run is slow because memory is reserved.
        let first = TranslationRequest {
            text: "Hello.".into(),
            source_language: None,
            target_language: "vi".into(),
            style: TranslationStyle::default(),
            speaker: None,
            context: vec![],
            glossary: vec![],
        };
        self.model.prepare(move |model| model.translate(&first, &|| false, &|_| ()).map(drop).map_err(broken)).await
    }

    async fn translate(&self, request: &TranslationRequest, cancel: &CancellationToken) -> AppResult<String> {
        self.translate_live(request, cancel, Arc::new(|_| ())).await
    }

    async fn translate_live(
        &self,
        request: &TranslationRequest,
        cancel: &CancellationToken,
        show: ShowDraft,
    ) -> AppResult<String> {
        if request.text.trim().is_empty() {
            return Ok(String::new());
        }
        let stop = cancel.child_token();
        // Also reached when the caller drops this future.
        let _stop_the_model = stop.clone().drop_guard();
        let request = request.clone();
        let work = self.model.run(move |model| {
            let started = Instant::now();
            let answer = model.translate(&request, &|| stop.is_cancelled(), &*show).map_err(broken)?;
            tracing::debug!(
                characters = request.text.chars().count(),
                took_ms = started.elapsed().as_millis() as u64,
                "translated a line"
            );
            answer.ok_or_else(AppError::cancelled)
        });
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(AppError::cancelled()),
            result = work => result,
        }
    }

    async fn release(&self) {
        self.model.release().await;
    }
}

fn not_loaded(Failure(reason): Failure) -> AppError {
    tracing::error!(reason, "the translation model could not be loaded");
    AppError::new(ErrorCode::ModelLoadFailed, "The translation model could not be loaded.").with_hint(
        "Close other programs if the memory is full. Otherwise delete the model in Settings, under Advanced, and \
         download it again.",
    )
}

fn broken(Failure(reason): Failure) -> AppError {
    tracing::error!(reason, "the translation model failed");
    AppError::new(ErrorCode::ProviderFailed, "The translation model could not translate the line.")
        .with_hint("Start the translation again. If this happens often, choose another translation service.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_providers::ContextLine;
    use std::time::Duration;

    fn request(text: &str, target: &str) -> TranslationRequest {
        TranslationRequest {
            text: text.into(),
            source_language: Some("en".into()),
            target_language: target.into(),
            style: TranslationStyle::Natural,
            speaker: None,
            context: vec![],
            glossary: vec![],
        }
    }

    #[tokio::test]
    async fn a_missing_model_is_explained() {
        let translator = LocalTranslator::new("no-such-folder".into(), 2);
        let error = translator.translate(&request("Hello.", "vi"), &CancellationToken::new()).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::ModelLoadFailed);
        assert!(error.hint.unwrap().contains("download it again"));
        assert_eq!(translator.translate(&request(" ", "vi"), &CancellationToken::new()).await.unwrap(), "");
    }

    /// Runs only when `LINGUA_TEST_MODELS` names a folder with one sub-folder for each model id.
    #[tokio::test]
    async fn the_real_model_translates_a_dialogue_and_can_be_stopped() {
        let Some(models) = std::env::var_os("LINGUA_TEST_MODELS") else { return };
        let translator = LocalTranslator::new(PathBuf::from(models).join("hy-mt3-1.8b"), 4);
        translator.prepare().await.unwrap();
        let started = Instant::now();
        translator.prepare().await.unwrap();
        assert!(started.elapsed() < Duration::from_millis(20), "it is in memory already");
        let never = CancellationToken::new();

        let mut line = request("Where is the train station?", "vi");
        let first = translator.translate(&line, &never).await.unwrap();
        assert!(first.to_lowercase().contains("ga"), "{first}");

        line.context.push(ContextLine { speaker: None, original: line.text.clone(), translation: Some(first) });
        line.text = "It is behind the old church, but it is closed today.".into();
        let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let show = {
            let seen = seen.clone();
            Arc::new(move |text: &str| seen.lock().unwrap().push(text.into()))
        };
        let second = translator.translate_live(&line, &never, show).await.unwrap();
        assert!(second.to_lowercase().contains("nhà thờ"), "{second}");
        {
            let seen = seen.lock().unwrap();
            assert!(seen.len() > 5, "{seen:?}");
            assert!(seen.iter().all(|text| second.starts_with(text.as_str())), "{seen:?}");
        }

        let cancel = CancellationToken::new();
        let mut long = request("She said that nobody had ever asked her that before. ".repeat(6).trim(), "vi");
        long.context = line.context.clone();
        let (stopped, ()) = tokio::join!(translator.translate(&long, &cancel), async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            cancel.cancel();
        });
        assert!(stopped.unwrap_err().is_cancelled());
        // The model is free again and still knows its task. The wording can differ a little.
        let again = translator.translate(&line, &never).await.unwrap();
        assert!(again.to_lowercase().contains("nhà thờ"), "{again}");
        translator.release().await;
    }
}
