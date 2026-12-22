//! Everything that LINGUA can do without a cloud service, in one place.
//!
//! Knows which models are installed, creates the services that use them, and keeps the
//! services, so that a model is loaded once and not for every session.

use crate::catalog::{CATALOG, CatalogEntry};
use crate::download::ModelStore;
use crate::recognition::{AutomaticRecognizer, LocalRecognizer, RecognitionModel};
use crate::speech::{self, LocalVoices};
use crate::translation::LocalTranslator;
use crate::vad::SileroDetector;
use crate::voice_print::VoicePrints;
use lingua_providers::{SpeakerIdentifier, SpeechRecognizer, SpeechSynthesizer, Translator, VoiceDetector};
use lingua_types::{
    AppError, AppResult, Capabilities, ErrorCode, LANGUAGES, LocalModelKind, ModelOption, ProviderDescriptor,
    ProviderKind, ServiceDescriptor, ServiceKind, find_language,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Name of this computer among the providers.
pub const NAME: &str = "This computer";
/// Uses the best installed model for the language of every line.
pub const AUTOMATIC: &str = "automatic";
const TRANSLATION_MODEL: &str = "hy-mt3-1.8b";
const SPEAKER_MODEL: &str = "campplus";
const SPEAKER_FILE: &str = "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx";

pub struct LocalRuntime {
    models: Arc<ModelStore>,
    kept: Mutex<Kept>,
}

/// Services that already exist. The models inside may be loaded or not.
#[derive(Default)]
struct Kept {
    threads: usize,
    recognizers: HashMap<RecognitionModel, Arc<LocalRecognizer>>,
    translator: Option<Arc<LocalTranslator>>,
    voices: Option<Arc<LocalVoices>>,
    voice_prints: Option<Arc<VoicePrints>>,
}

/// A service together with the name of the model behind it.
pub struct Local<T: ?Sized> {
    pub worker: Arc<T>,
    pub model: String,
}

/// Why a job cannot be done here, and which downloads would change that.
#[derive(Debug, Clone, PartialEq)]
pub struct Obstacle {
    pub error: AppError,
    pub models: Vec<String>,
}

/// Half of the processor for each model, minus a core for the video. Recognition and translation
/// often run at the same time.
pub fn recommended_threads() -> usize {
    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    (logical / 2).saturating_sub(1).clamp(2, 8)
}

impl LocalRuntime {
    pub fn new(models: Arc<ModelStore>) -> Self {
        Self { models, kept: Mutex::new(Kept { threads: recommended_threads(), ..Default::default() }) }
    }

    pub fn models(&self) -> &Arc<ModelStore> {
        &self.models
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Services that are in use keep their number until they are requested again.
    pub fn set_threads(&self, threads: Option<u8>) {
        let threads = threads.map_or_else(recommended_threads, usize::from).max(1);
        let mut kept = self.kept();
        if kept.threads != threads {
            *kept = Kept { threads, ..Default::default() };
        }
    }

    /// `model` is an id from the catalogue. `language` is the spoken one, when it is known.
    pub fn recognizer(&self, model: Option<&str>, language: Option<&str>) -> AppResult<Local<dyn SpeechRecognizer>> {
        self.obstacle(ServiceKind::Recognition, model, language).map_or(Ok(()), |o| Err(o.error))?;
        let chosen = chosen_recognizer(model)?;
        let candidates: Vec<_> = match chosen {
            Some(model) => vec![model],
            None => RecognitionModel::ALL.into_iter().filter(|m| self.models.is_installed(m.id())).collect(),
        };
        let mut kept = self.kept();
        let threads = kept.threads;
        // A model that is not chosen any more must not stay in memory.
        kept.recognizers.retain(|m, _| candidates.contains(m));
        let mut recognizers = vec![];
        for model in candidates {
            let folder = self.models.folder(model.id())?;
            let recognizer =
                kept.recognizers.entry(model).or_insert_with(|| Arc::new(LocalRecognizer::new(model, folder, threads)));
            recognizers.push(recognizer.clone());
        }
        let automatic = AutomaticRecognizer::new(recognizers);
        automatic.prefer(language);
        Ok(Local { model: automatic.model()?.name().into(), worker: Arc::new(automatic) })
    }

    pub fn translator(&self) -> AppResult<Local<dyn Translator>> {
        let folder = self.models.folder(TRANSLATION_MODEL).map_err(|_| missing_translation().error)?;
        let mut kept = self.kept();
        let threads = kept.threads;
        let worker = kept.translator.get_or_insert_with(|| Arc::new(LocalTranslator::new(folder, threads))).clone();
        Ok(Local { worker, model: name_of(TRANSLATION_MODEL).into() })
    }

    /// All local voices. The ones that are not installed say so in [`lingua_types::Voice::installed`].
    pub fn voices(&self) -> Local<dyn SpeechSynthesizer> {
        let mut kept = self.kept();
        let threads = kept.threads;
        let worker = kept.voices.get_or_insert_with(|| Arc::new(LocalVoices::new(self.models.root(), threads))).clone();
        let installed = CATALOG.iter().find(|e| e.kind == LocalModelKind::Voice && self.models.is_installed(e.id));
        Local { worker, model: installed.map_or(NAME, |e| e.name).into() }
    }

    pub fn voice_detector(&self, threshold: f32) -> AppResult<Box<dyn VoiceDetector>> {
        Ok(Box::new(SileroDetector::new(threshold)?))
    }

    /// `None` until the model for it is installed.
    pub fn speaker_identifier(&self) -> Option<Arc<dyn SpeakerIdentifier>> {
        let file = self.models.folder(SPEAKER_MODEL).ok()?.join(SPEAKER_FILE);
        // A voice print takes a few milliseconds, more threads would only wait for each other.
        Some(self.kept().voice_prints.get_or_insert_with(|| Arc::new(VoicePrints::new(file, 1))).clone())
    }

    /// Says what is in the way of a job. `model` is the choice of the user, for voices the id of the voice.
    pub fn obstacle(&self, job: ServiceKind, model: Option<&str>, language: Option<&str>) -> Option<Obstacle> {
        let installed = |id: &str| self.models.is_installed(id);
        match job {
            ServiceKind::Recognition => recognition_obstacle(&installed, model, language),
            ServiceKind::Translation => (!installed(TRANSLATION_MODEL)).then(missing_translation),
            ServiceKind::Speech => speech_obstacle(&installed, model, language),
        }
    }

    /// Id of the model that tells speakers apart, when it is not installed.
    pub fn missing_speaker_model(&self) -> Option<&'static str> {
        (!self.models.is_installed(SPEAKER_MODEL)).then_some(SPEAKER_MODEL)
    }

    /// Lets go of the services for the other jobs. A session that still uses one keeps it until it ends.
    pub fn keep_only(&self, jobs: &[ServiceKind]) {
        let mut kept = self.kept();
        if !jobs.contains(&ServiceKind::Recognition) {
            kept.recognizers.clear();
        }
        if !jobs.contains(&ServiceKind::Translation) {
            kept.translator = None;
        }
        if !jobs.contains(&ServiceKind::Speech) {
            kept.voices = None;
        }
    }

    /// Closes the files of a model, so that it can be deleted.
    pub async fn close(&self, model_id: &str) {
        let (recognizer, translator, voices, prints) = {
            let mut kept = self.kept();
            let recognizer = RecognitionModel::from_id(model_id).and_then(|m| kept.recognizers.remove(&m));
            let is = |kind| CATALOG.iter().any(|e| e.id == model_id && e.kind == kind);
            (
                recognizer,
                kept.translator.take_if(|_| is(LocalModelKind::Translation)),
                kept.voices.take_if(|_| is(LocalModelKind::Voice)),
                kept.voice_prints.take_if(|_| is(LocalModelKind::SpeakerIdentification)),
            )
        };
        if let Some(r) = recognizer {
            r.release().await;
        }
        if let Some(t) = translator {
            t.release().await;
        }
        if let Some(v) = voices {
            v.release().await;
        }
        if let Some(p) = prints {
            p.release().await;
        }
    }
}

/// Description of this computer as a provider.
pub fn descriptor() -> ProviderDescriptor {
    let known_to = |knows: &dyn Fn(&str) -> bool| -> Vec<String> {
        LANGUAGES.iter().filter(|l| knows(l.code)).map(|l| l.code.into()).collect()
    };
    let option =
        |e: &CatalogEntry| ModelOption { id: e.id.into(), name: e.name.into(), description: e.description.into() };
    let mut recognizers = vec![ModelOption {
        id: AUTOMATIC.into(),
        name: "Automatic".into(),
        description: "Uses the best installed model for the language that is spoken.".into(),
    }];
    recognizers.extend(RecognitionModel::ALL.iter().filter_map(|m| entry(m.id())).map(option));
    ProviderDescriptor {
        kind: ProviderKind::Local,
        name: NAME.into(),
        summary: "Models that run on your processor. They need a download, but no account and no internet connection."
            .into(),
        services: vec![
            ServiceDescriptor {
                service: ServiceKind::Recognition,
                capabilities: Capabilities { language_detection: true, ..Default::default() },
                models: recognizers,
                default_model: Some(AUTOMATIC.into()),
                languages: known_to(&|code| RecognitionModel::ALL.iter().any(|m| m.supports(code))),
            },
            ServiceDescriptor {
                service: ServiceKind::Translation,
                capabilities: Capabilities { context: true, glossary: true, ..Default::default() },
                models: entry(TRANSLATION_MODEL).map(option).into_iter().collect(),
                default_model: Some(TRANSLATION_MODEL.into()),
                languages: entry(TRANSLATION_MODEL).map_or(vec![], |e| known_to(&|code| e.languages.contains(&code))),
            },
            ServiceDescriptor {
                service: ServiceKind::Speech,
                capabilities: Capabilities { streaming: true, speed: true, ..Default::default() },
                // The voice decides about the model.
                models: vec![],
                default_model: None,
                languages: known_to(&|code| speech::Model::ALL.iter().any(|m| m.speaks(code))),
            },
        ],
        needs_key: false,
        needs_region: false,
        custom_endpoint: false,
        default_endpoint: None,
        key_url: None,
        is_local: true,
        privacy_note: "Everything happens on this computer. Neither sound nor text leaves it.".into(),
    }
}

fn entry(id: &str) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|e| e.id == id)
}

fn name_of(id: &str) -> &'static str {
    entry(id).map_or(NAME, |e| e.name)
}

fn language_name(code: &str) -> &str {
    find_language(code).map_or(code, |l| l.name)
}

/// `None` is the automatic choice.
fn chosen_recognizer(id: Option<&str>) -> AppResult<Option<RecognitionModel>> {
    match id.filter(|id| *id != AUTOMATIC) {
        None => Ok(None),
        Some(id) => RecognitionModel::from_id(id).map(Some).ok_or_else(|| {
            AppError::new(ErrorCode::NotFound, "The selected speech recognition model does not exist any more.")
                .with_hint("Choose another model in Settings, under Speech recognition.")
        }),
    }
}

fn recognition_obstacle(
    installed: &dyn Fn(&str) -> bool,
    model: Option<&str>,
    language: Option<&str>,
) -> Option<Obstacle> {
    let nothing_helps = |error: AppError| Obstacle { error, models: vec![] };
    let chosen = match chosen_recognizer(model) {
        Ok(chosen) => chosen,
        Err(error) => return Some(nothing_helps(error)),
    };
    let knows = |m: &RecognitionModel| language.is_none_or(|code| m.supports(code));
    let wanted = match chosen {
        Some(model) if !knows(&model) => {
            let language = language_name(language.unwrap_or_default());
            let message = format!("{} does not understand {language}.", model.name());
            let error = AppError::new(ErrorCode::UnsupportedLanguage, message)
                .with_hint("Let LINGUA choose the model automatically, or select another one.");
            return Some(nothing_helps(error));
        }
        Some(model) => model,
        None if RecognitionModel::ALL.iter().any(|m| installed(m.id()) && knows(m)) => return None,
        None => match RecognitionModel::ALL.iter().find(|m| knows(m)) {
            Some(model) => *model,
            None => {
                let language = language_name(language.unwrap_or_default());
                let message = format!("No model on this computer understands {language}.");
                let error = AppError::new(ErrorCode::UnsupportedLanguage, message)
                    .with_hint("Choose a cloud service for speech recognition.");
                return Some(nothing_helps(error));
            }
        },
    };
    (!installed(wanted.id())).then(|| missing("Speech recognition", wanted.id()))
}

fn speech_obstacle(
    installed: &dyn Fn(&str) -> bool,
    voice_id: Option<&str>,
    language: Option<&str>,
) -> Option<Obstacle> {
    let speaks = |m: &speech::Model| language.is_none_or(|code| m.speaks(code));
    // The model of the chosen voice, as long as it speaks the language.
    let chosen = voice_id.and_then(speech::Model::of_voice).filter(speaks);
    if let Some(model) = chosen {
        return (!installed(model.id())).then(|| missing("The voice", model.id()));
    }
    if speech::Model::ALL.iter().any(|m| installed(m.id()) && speaks(m)) {
        return None;
    }
    Some(match speech::Model::ALL.iter().find(|m| speaks(m)) {
        Some(model) => missing("The voice", model.id()),
        None => {
            let language = language_name(language.unwrap_or_default());
            let message = format!("No voice on this computer speaks {language}.");
            let error = AppError::new(ErrorCode::UnsupportedLanguage, message)
                .with_hint("Choose the voices of Windows or a cloud service for the translated voice.");
            Obstacle { error, models: vec![] }
        }
    })
}

fn missing_translation() -> Obstacle {
    missing("Translation", TRANSLATION_MODEL)
}

fn missing(job: &str, id: &str) -> Obstacle {
    let megabytes = entry(id).map_or(0, |e| e.download_bytes() / 1_000_000);
    let size =
        if megabytes >= 1000 { format!("{:.1} GB", megabytes as f32 / 1000.0) } else { format!("{megabytes} MB") };
    let message = format!("{job} on this computer needs a model that is not installed yet.");
    let error = AppError::new(ErrorCode::ModelNotInstalled, message)
        .with_hint(format!("Download {} ({size}), or choose a cloud service.", name_of(id)));
    Obstacle { error, models: vec![id.into()] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::download_client;

    fn runtime() -> LocalRuntime {
        let nowhere = std::env::temp_dir().join("lingua-no-models");
        LocalRuntime::new(ModelStore::new(nowhere, download_client().unwrap()))
    }

    /// What has to be downloaded when only `have` is installed.
    fn needed(job: ServiceKind, have: &[&str], model: Option<&str>, language: Option<&str>) -> Option<Obstacle> {
        let installed = |id: &str| have.contains(&id);
        match job {
            ServiceKind::Recognition => recognition_obstacle(&installed, model, language),
            ServiceKind::Speech => speech_obstacle(&installed, model, language),
            ServiceKind::Translation => unreachable!("does not depend on anything"),
        }
    }

    #[test]
    fn without_models_every_job_names_its_download() {
        let runtime = runtime();
        let models = |job, language| runtime.obstacle(job, None, language).unwrap().models;
        assert_eq!(models(ServiceKind::Recognition, None), ["cohere-transcribe-2-nano"]);
        assert_eq!(models(ServiceKind::Recognition, Some("th")), ["qwen3-asr-0.6b"]);
        assert_eq!(models(ServiceKind::Translation, Some("vi")), ["hy-mt3-1.8b"]);
        assert_eq!(models(ServiceKind::Speech, Some("vi")), ["supertonic-3"]);
        assert_eq!(runtime.missing_speaker_model(), Some("campplus"));

        let error = runtime.translator().err().unwrap();
        assert_eq!(error.code, ErrorCode::ModelNotInstalled);
        assert_eq!(error.hint.unwrap(), "Download Hy-MT3 1.8B (1.3 GB), or choose a cloud service.");
        assert_eq!(runtime.recognizer(None, None).err().unwrap().code, ErrorCode::ModelNotInstalled);
        assert!(runtime.speaker_identifier().is_none());
    }

    #[test]
    fn any_installed_model_that_knows_the_language_is_enough() {
        use ServiceKind::Recognition;
        assert_eq!(needed(Recognition, &["whisper-small"], None, Some("th")), None);
        assert_eq!(needed(Recognition, &["whisper-small"], Some(AUTOMATIC), None), None);
        let more = needed(Recognition, &["parakeet-tdt-0.6b-v3"], None, Some("vi")).unwrap();
        assert_eq!(more.models, ["cohere-transcribe-2-nano"]);
    }

    #[test]
    fn a_chosen_model_must_be_installed_and_know_the_language() {
        use ServiceKind::Recognition;
        let have = ["cohere-transcribe-2-nano"];
        let missing = needed(Recognition, &have, Some("whisper-small"), Some("vi")).unwrap();
        assert_eq!(missing.models, ["whisper-small"]);
        let wrong = needed(Recognition, &have, Some("cohere-transcribe-2-nano"), Some("th")).unwrap();
        assert_eq!((wrong.error.code, wrong.models.len()), (ErrorCode::UnsupportedLanguage, 0));
        assert_eq!(wrong.error.message, "Cohere Transcribe 2 Nano does not understand Thai.");
        assert_eq!(needed(Recognition, &have, Some("gone"), None).unwrap().error.code, ErrorCode::NotFound);
    }

    #[test]
    fn voices_depend_on_the_language_and_the_chosen_voice() {
        use ServiceKind::Speech;
        assert_eq!(needed(Speech, &["piper-vi-vais1000"], None, Some("vi")), None);
        assert_eq!(needed(Speech, &["piper-vi-vais1000"], None, Some("en")).unwrap().models, ["supertonic-3"]);
        let chosen = needed(Speech, &["supertonic-3"], Some("piper-vi-vais1000/vais1000"), Some("vi")).unwrap();
        assert_eq!(chosen.models, ["piper-vi-vais1000"]);
        // The voice cannot speak this language, so LINGUA takes another one.
        assert_eq!(needed(Speech, &["supertonic-3"], Some("piper-vi-vais1000/vais1000"), Some("en")), None);
        let thai = needed(Speech, &["supertonic-3"], None, Some("th")).unwrap();
        assert_eq!(thai.error.message, "No voice on this computer speaks Thai.");
        assert!(thai.models.is_empty());
    }

    #[test]
    fn the_description_matches_the_models() {
        let descriptor = descriptor();
        let languages = |job| {
            let service = descriptor.services.iter().find(|s| s.service == job).unwrap();
            service.languages.clone()
        };
        assert_eq!(languages(ServiceKind::Recognition).len(), LANGUAGES.len());
        assert_eq!(languages(ServiceKind::Translation).len(), LANGUAGES.len());
        assert!(!languages(ServiceKind::Speech).contains(&"th".to_owned()));
        assert_eq!(descriptor.services[0].models.len(), 1 + RecognitionModel::ALL.len());
        assert_eq!(descriptor.services[1].models.len(), 1);
    }

    #[tokio::test]
    async fn local_voices_are_listed_before_they_are_installed() {
        let voices = runtime().voices().worker.voices().await.unwrap();
        assert_eq!(voices.len(), 11);
        assert!(voices.iter().all(|v| !v.installed && v.model_id.is_some()));
    }

    #[test]
    fn a_service_is_created_once() {
        let runtime = runtime();
        let first = runtime.voices().worker;
        assert!(Arc::ptr_eq(&first, &runtime.voices().worker));
        runtime.set_threads(None);
        assert!(Arc::ptr_eq(&first, &runtime.voices().worker));
        runtime.set_threads(Some(1));
        assert!(!Arc::ptr_eq(&first, &runtime.voices().worker));
    }
}
