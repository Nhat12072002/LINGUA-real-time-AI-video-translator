//! Everything that LINGUA can do without a cloud service, in one place.
//!
//! Knows which models are installed, creates the services that use them, and keeps the
//! services, so that a model is loaded once and not for every session.

use crate::catalog::{self, CATALOG, CatalogEntry};
use crate::download::ModelStore;
use crate::recognition::{AutomaticRecognizer, LiveModel, LocalRecognizer, RecognitionModel};
use crate::sound::SoundModel;
use crate::speech::{self, LocalVoices};
use crate::translation::{
    AutomaticTranslator, LocalTranslator, QuickTranslator, Students, connects, quick_is_good_enough,
};
use crate::vad::SileroDetector;
use crate::voice_print::VoicePrints;
use lingua_providers::{SoundJudge, SpeakerIdentifier, SpeechRecognizer, SpeechSynthesizer, Translator, VoiceDetector};
use lingua_types::{
    AppError, AppResult, Capabilities, ErrorCode, LANGUAGES, LatencyMode, LocalModelKind, ModelOption,
    ProviderDescriptor, ProviderKind, ServiceDescriptor, ServiceKind, find_language,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Name of this computer among the providers.
pub const NAME: &str = "This computer";
/// Uses the best installed model for every line.
pub const AUTOMATIC: &str = "automatic";
const TRANSLATION_MODEL: &str = "hy-mt3-1.8b";
/// All packs of the quick translation together, as one choice.
const QUICK: &str = "quick";
const QUICK_NAME: &str = "Quick translation";
const SPEAKER_MODEL: &str = "campplus";
const SPEAKER_FILE: &str = "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx";
/// The model that writes along works all the time, so it leaves the rest to the others.
const LIVE_THREADS: usize = 2;

pub struct LocalRuntime {
    models: Arc<ModelStore>,
    kept: Mutex<Kept>,
}

/// Services that already exist. The models inside may be loaded or not.
#[derive(Default, Clone)]
struct Kept {
    threads: usize,
    recognizers: HashMap<RecognitionModel, Arc<LocalRecognizer>>,
    live: Option<Arc<LiveModel>>,
    translator: Option<Arc<LocalTranslator>>,
    students: Option<Arc<Students>>,
    voices: Option<Arc<LocalVoices>>,
    voice_prints: Option<Arc<VoicePrints>>,
    sound: Arc<SoundModel>,
}

impl Kept {
    /// Frees the memory and closes the files. Waits for whoever works with a model.
    async fn release(self) {
        for recognizer in self.recognizers.into_values() {
            recognizer.release().await;
        }
        if let Some(live) = self.live {
            live.release().await;
        }
        if let Some(translator) = self.translator {
            translator.release().await;
        }
        if let Some(students) = self.students {
            students.release().await;
        }
        if let Some(voices) = self.voices {
            voices.release().await;
        }
        if let Some(voice_prints) = self.voice_prints {
            voice_prints.release().await;
        }
        self.sound.release().await;
    }
}

/// Lets go of services. Freeing a large model takes a moment, and nobody should have to wait for that.
fn let_go<T: Send + 'static>(services: impl IntoIterator<Item = T>) {
    for service in services {
        std::thread::spawn(move || drop(service));
    }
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

/// What a translation has to do.
#[derive(Debug, Clone, Copy)]
pub struct TranslationJob<'a> {
    /// The choice of the user, an id from [`descriptor`].
    pub model: Option<&'a str>,
    /// `None` when the language is detected.
    pub source: Option<&'a str>,
    pub target: &'a str,
    pub mode: LatencyMode,
    /// Whether the user has a glossary for the target language.
    pub terms: bool,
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
            let_go([std::mem::replace(&mut *kept, Kept { threads, ..Default::default() })]);
        }
    }

    /// `model` is an id from the catalogue. `language` is the spoken one, when it is known. With
    /// `live`, the words appear while they are spoken, as far as a model for it is installed.
    pub fn recognizer(
        &self,
        model: Option<&str>,
        language: Option<&str>,
        live: bool,
    ) -> AppResult<Local<dyn SpeechRecognizer>> {
        self.recognition_obstacle(model, language).map_or(Ok(()), |o| Err(o.error))?;
        let chosen = chosen_recognizer(model)?;
        let candidates: Vec<_> = match chosen {
            Some(model) => vec![model],
            None => RecognitionModel::ALL.into_iter().filter(|m| self.models.is_installed(m.id())).collect(),
        };
        let mut kept = self.kept();
        let threads = kept.threads;
        // A model that is not chosen any more must not stay in memory.
        let_go(kept.recognizers.extract_if(|m, _| !candidates.contains(m)));
        let mut recognizers = vec![];
        for model in candidates {
            let folder = self.models.folder(model.id())?;
            let recognizer =
                kept.recognizers.entry(model).or_insert_with(|| Arc::new(LocalRecognizer::new(model, folder, threads)));
            recognizers.push(recognizer.clone());
        }
        let folder = self.models.folder(LiveModel::ID).ok().filter(|_| live && LiveModel::supports(language));
        kept.live = folder.map(|folder| {
            kept.live.take().unwrap_or_else(|| Arc::new(LiveModel::new(folder, threads.min(LIVE_THREADS))))
        });
        let automatic = AutomaticRecognizer::new(recognizers, kept.live.clone());
        automatic.prefer(language);
        Ok(Local { model: automatic.model()?.name().into(), worker: Arc::new(automatic) })
    }

    pub fn translator(&self, job: &TranslationJob) -> AppResult<Local<dyn Translator>> {
        self.translation_obstacle(job).map_or(Ok(()), |o| Err(o.error))?;
        let chosen = chosen_translator(job.model)?;
        let students = self.students().filter(|s| chosen != Some(TRANSLATION_MODEL) && reaches(s.packs(), job));
        let large = if chosen == Some(QUICK) {
            // A model that is not chosen any more must not stay in memory.
            let_go(self.kept().translator.take());
            None
        } else {
            self.large_translator()
        };
        let name = name_of(TRANSLATION_MODEL);
        let quick = |students| Arc::new(QuickTranslator::new(students, job.source, job.target));
        Ok(match (students, large) {
            (Some(students), Some(large)) => {
                let automatic = AutomaticTranslator {
                    packs: students.packs().to_vec(),
                    quick: quick(students),
                    large,
                    mode: job.mode,
                    source: job.source.map(Into::into),
                    target: job.target.into(),
                    terms: job.terms,
                };
                let model = match (automatic.starts_quickly(), job.source) {
                    (true, Some(_)) => QUICK_NAME.into(),
                    (true, None) => format!("{QUICK_NAME} and {name}"),
                    (false, _) => name.into(),
                };
                Local { worker: Arc::new(automatic), model }
            }
            (Some(students), None) => Local { worker: quick(students), model: QUICK_NAME.into() },
            (None, Some(large)) => Local { worker: large, model: name.into() },
            (None, None) => return Err(missing("Translation", &[TRANSLATION_MODEL]).error),
        })
    }

    /// Translates while somebody is still speaking. `None` until a model for these languages is installed.
    pub fn quick_translator(&self, job: &TranslationJob) -> Option<Local<dyn Translator>> {
        let students = self.students().filter(|students| reaches(students.packs(), job))?;
        let worker = Arc::new(QuickTranslator::new(students, job.source, job.target));
        Some(Local { worker, model: QUICK_NAME.into() })
    }

    fn large_translator(&self) -> Option<Arc<LocalTranslator>> {
        let folder = self.models.folder(TRANSLATION_MODEL).ok()?;
        let mut kept = self.kept();
        let threads = kept.threads;
        Some(kept.translator.get_or_insert_with(|| Arc::new(LocalTranslator::new(folder, threads))).clone())
    }

    fn students(&self) -> Option<Arc<Students>> {
        let packs = || quick_packs().filter_map(|pack| Some((pack.languages[0], self.models.folder(pack.id).ok()?)));
        let mut kept = self.kept();
        // Packs come and go while LINGUA is running.
        if kept.students.as_ref().is_none_or(|s| !packs().map(|(language, _)| language).eq(s.packs().iter().copied())) {
            kept.students = Some(Arc::new(Students::new(packs())));
        }
        kept.students.clone().filter(|students| !students.packs().is_empty())
    }

    /// All local voices. The ones that are not installed say so in [`lingua_types::Voice::installed`].
    /// `voice_id` is the choice of the user for this language. Without one the `mode` decides, too.
    pub fn voices(&self, voice_id: Option<&str>, language: &str, mode: LatencyMode) -> Local<dyn SpeechSynthesizer> {
        let mut kept = self.kept();
        let threads = kept.threads;
        let worker = kept.voices.get_or_insert_with(|| Arc::new(LocalVoices::new(self.models.root(), threads))).clone();
        let model = speaking_model(&|id| self.models.is_installed(id), voice_id, language, mode);
        Local { worker, model: model.map_or(NAME, |m| name_of(m.id)).into() }
    }

    /// The one of these voices that speaks when the user has chosen none for the language.
    pub fn favorite_voice<'a>(
        &self,
        favorites: impl Iterator<Item = &'a str>,
        language: &str,
        mode: LatencyMode,
    ) -> Option<&'a str> {
        favorite_voice(&|id| self.models.is_installed(id), favorites, language, mode)
    }

    pub fn voice_detector(&self, threshold: f32) -> AppResult<Box<dyn VoiceDetector>> {
        Ok(Box::new(SileroDetector::new(threshold)?))
    }

    /// Its model is a part of the program.
    pub fn sound_judge(&self) -> Arc<dyn SoundJudge> {
        self.kept().sound.clone()
    }

    /// `None` until the model for it is installed.
    pub fn speaker_identifier(&self) -> Option<Arc<dyn SpeakerIdentifier>> {
        let file = self.models.folder(SPEAKER_MODEL).ok()?.join(SPEAKER_FILE);
        // A voice print takes a few milliseconds, more threads would only wait for each other.
        Some(self.kept().voice_prints.get_or_insert_with(|| Arc::new(VoicePrints::new(file, 1))).clone())
    }

    /// Says what is in the way of recognition. `model` is the choice of the user.
    pub fn recognition_obstacle(&self, model: Option<&str>, language: Option<&str>) -> Option<Obstacle> {
        recognition_obstacle(&|id| self.models.is_installed(id), model, language)
    }

    pub fn translation_obstacle(&self, job: &TranslationJob) -> Option<Obstacle> {
        translation_obstacle(&|id| self.models.is_installed(id), job)
    }

    pub fn speech_obstacle(&self, voice_id: Option<&str>, language: Option<&str>) -> Option<Obstacle> {
        speech_obstacle(&|id| self.models.is_installed(id), voice_id, language)
    }

    /// Ids of the packs that would show the translation while somebody is still speaking.
    pub fn missing_quick_models(&self, job: &TranslationJob) -> Vec<&'static str> {
        let packs = packs_for(job.source, job.target).unwrap_or_default();
        packs.into_iter().filter(|id| !self.models.is_installed(id)).collect()
    }

    /// Id of the model that would show the words while they are spoken, when it is not installed.
    pub fn missing_live_model(&self, language: Option<&str>) -> Option<&'static str> {
        (LiveModel::supports(language) && !self.models.is_installed(LiveModel::ID)).then_some(LiveModel::ID)
    }

    /// Id of a model that speaks the language nearly at once, when none of them is installed.
    pub fn missing_fast_voice(&self, language: &str) -> Option<&'static str> {
        missing_fast_voice(&|id| self.models.is_installed(id), language)
    }

    /// Id of the model that tells speakers apart, when it is not installed.
    pub fn missing_speaker_model(&self) -> Option<&'static str> {
        (!self.models.is_installed(SPEAKER_MODEL)).then_some(SPEAKER_MODEL)
    }

    /// Lets go of the services for the other jobs. A session that still uses one keeps it until it ends.
    pub fn keep_only(&self, jobs: &[ServiceKind]) {
        let mut kept = self.kept();
        if !jobs.contains(&ServiceKind::Recognition) {
            let_go(kept.recognizers.drain());
            let_go(kept.live.take());
        }
        // The quick models are small, and they also help a translator that is somewhere else.
        if !jobs.contains(&ServiceKind::Translation) {
            let_go(kept.translator.take());
        }
        if !jobs.contains(&ServiceKind::Speech) {
            let_go(kept.voices.take());
        }
    }

    /// Frees the memory of every model. The services stay, and load their model again when they are used.
    pub async fn release(&self) {
        let kept = self.kept().clone();
        kept.release().await;
    }

    /// Closes the files of a model, so that it can be deleted.
    pub async fn close(&self, model_id: &str) {
        let closed = {
            let mut kept = self.kept();
            let recognizer = RecognitionModel::from_id(model_id).and_then(|m| kept.recognizers.remove_entry(&m));
            let is = |kind| CATALOG.iter().any(|e| e.id == model_id && e.kind == kind);
            Kept {
                threads: kept.threads,
                recognizers: recognizer.into_iter().collect(),
                live: kept.live.take_if(|_| is(LocalModelKind::InstantText)),
                translator: kept.translator.take_if(|_| is(LocalModelKind::Translation)),
                students: kept.students.take_if(|_| is(LocalModelKind::QuickTranslation)),
                voices: kept.voices.take_if(|_| is(LocalModelKind::Voice)),
                voice_prints: kept.voice_prints.take_if(|_| is(LocalModelKind::SpeakerIdentification)),
                ..Default::default()
            }
        };
        closed.release().await;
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
    recognizers.extend(RecognitionModel::ALL.iter().filter_map(|m| catalog::find(m.id())).map(option));
    let mut translators = vec![ModelOption {
        id: AUTOMATIC.into(),
        name: "Automatic".into(),
        description: "Uses the quick models where they are good enough, and the large one for everything else.".into(),
    }];
    translators.extend(catalog::find(TRANSLATION_MODEL).map(option));
    translators.push(ModelOption {
        id: QUICK.into(),
        name: QUICK_NAME.into(),
        description: "Small models that translate at once. They know neither the conversation nor the glossary.".into(),
    });
    ProviderDescriptor {
        kind: ProviderKind::Local,
        name: NAME.into(),
        summary: "Models that run on your processor. They need a download, but no account and no internet connection."
            .into(),
        services: vec![
            ServiceDescriptor {
                service: ServiceKind::Recognition,
                capabilities: Capabilities { streaming: true, language_detection: true, ..Default::default() },
                models: recognizers,
                default_model: Some(AUTOMATIC.into()),
                languages: known_to(&|code| RecognitionModel::ALL.iter().any(|m| m.supports(code))),
            },
            ServiceDescriptor {
                service: ServiceKind::Translation,
                capabilities: Capabilities { streaming: true, context: true, glossary: true, ..Default::default() },
                models: translators,
                default_model: Some(AUTOMATIC.into()),
                languages: catalog::find(TRANSLATION_MODEL)
                    .map_or(vec![], |e| known_to(&|code| e.languages.contains(&code))),
            },
            ServiceDescriptor {
                service: ServiceKind::Speech,
                capabilities: Capabilities { streaming: true, speed: true, ..Default::default() },
                // The voice decides about the model.
                models: vec![],
                default_model: None,
                languages: known_to(&|code| speech::MODELS.iter().any(|m| m.speaks(code))),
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

fn name_of(id: &str) -> &'static str {
    catalog::find(id).map_or(NAME, |e| e.name)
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
                    .with_hint("Choose an online service for speech recognition.");
                return Some(nothing_helps(error));
            }
        },
    };
    (!installed(wanted.id())).then(|| missing("Speech recognition", &[wanted.id()]))
}

fn speech_obstacle(
    installed: &dyn Fn(&str) -> bool,
    voice_id: Option<&str>,
    language: Option<&str>,
) -> Option<Obstacle> {
    let speaks = |m: &&speech::Model| language.is_none_or(|code| m.speaks(code));
    // Another voice stands in for the chosen one when its model is not there, see `speaking_model`.
    if speech::MODELS.iter().any(|m| installed(m.id) && speaks(&m)) {
        return None;
    }
    // The model of the chosen voice, as long as it speaks the language.
    let chosen = voice_id.and_then(speech::Model::of_voice).filter(speaks);
    Some(match chosen.or_else(|| speech::MODELS.iter().find(speaks)) {
        Some(model) => missing("The voice", &[model.id]),
        None => {
            let language = language_name(language.unwrap_or_default());
            let message = format!("No voice on this computer speaks {language}.");
            let error = AppError::new(ErrorCode::UnsupportedLanguage, message)
                .with_hint("Choose the voices of Windows or an online service for the translated voice.");
            Obstacle { error, models: vec![] }
        }
    })
}

fn missing_fast_voice(installed: &dyn Fn(&str) -> bool, language: &str) -> Option<&'static str> {
    let is_there = speech::fast_models(language).any(|m| installed(m.id));
    speech::fast_models(language).next().filter(|_| !is_there).map(|m| m.id)
}

/// The model that speaks this language. That is the one of the chosen voice, as long as it can. The automatic choice
/// prefers a voice that speaks nearly at once, unless accuracy comes first.
fn speaking_model(
    installed: &dyn Fn(&str) -> bool,
    voice_id: Option<&str>,
    language: &str,
    mode: LatencyMode,
) -> Option<&'static speech::Model> {
    let can_speak = |m: &&'static speech::Model| installed(m.id) && m.speaks(language);
    let chosen = voice_id.and_then(speech::Model::of_voice).filter(can_speak);
    let fast = || speech::fast_models(language).find(|m| mode.prefers_fast_voices() && installed(m.id));
    chosen.or_else(fast).or_else(|| speech::MODELS.iter().find(can_speak))
}

/// `pick_voice` in the engine follows the same rule: a quick voice first, unless accuracy counts most, and then the
/// order of the list.
fn favorite_voice<'a>(
    installed: &dyn Fn(&str) -> bool,
    favorites: impl Iterator<Item = &'a str>,
    language: &str,
    mode: LatencyMode,
) -> Option<&'a str> {
    let can_speak = |m: &&'static speech::Model| installed(m.id) && m.speaks(language);
    let is_slow =
        |m: &speech::Model| mode.prefers_fast_voices() && !speech::fast_models(language).any(|f| f.id == m.id);
    let place = |m: &speech::Model| speech::MODELS.iter().position(|other| other.id == m.id);
    favorites
        .filter_map(|voice_id| Some((voice_id, speech::Model::of_voice(voice_id).filter(can_speak)?)))
        .min_by_key(|(_, model)| (is_slow(model), place(model)))
        .map(|(voice_id, _)| voice_id)
}

/// `None` is the automatic choice.
fn chosen_translator(id: Option<&str>) -> AppResult<Option<&'static str>> {
    match id {
        None | Some(AUTOMATIC) => Ok(None),
        Some(TRANSLATION_MODEL) => Ok(Some(TRANSLATION_MODEL)),
        Some(QUICK) => Ok(Some(QUICK)),
        Some(_) => Err(AppError::new(ErrorCode::NotFound, "The selected translation model does not exist any more.")
            .with_hint("Choose another model in Settings, under Translation providers.")),
    }
}

fn quick_packs() -> impl Iterator<Item = &'static CatalogEntry> {
    CATALOG.iter().filter(|e| e.kind == LocalModelKind::QuickTranslation)
}

/// Whether the packs can do something for this job. When the language is detected, one language is enough.
fn reaches(packs: &[&str], job: &TranslationJob) -> bool {
    match job.source {
        Some(source) => connects(packs, source, job.target),
        None => packs.iter().chain(&["en"]).any(|source| connects(packs, source, job.target)),
    }
}

/// Ids of the quick packs that these languages need, `None` when there is no pack for one of them.
fn packs_for(source: Option<&str>, target: &str) -> Option<Vec<&'static str>> {
    let all: Vec<_> = quick_packs().map(|pack| pack.languages[0]).collect();
    // For a detected language, English is the best guess.
    let source = source.unwrap_or(if target == "en" { return Some(vec![]) } else { "en" });
    connects(&all, source, target)
        .then(|| quick_packs().filter(|p| [source, target].contains(&p.languages[0])).map(|p| p.id).collect())
}

fn translation_obstacle(installed: &dyn Fn(&str) -> bool, job: &TranslationJob) -> Option<Obstacle> {
    let chosen = match chosen_translator(job.model) {
        Ok(chosen) => chosen,
        Err(error) => return Some(Obstacle { error, models: vec![] }),
    };
    let have: Vec<_> = quick_packs().filter(|p| installed(p.id)).map(|p| p.languages[0]).collect();
    let is_quick = reaches(&have, job);
    let packs = || packs_for(job.source, job.target).filter(|packs| !packs.is_empty());
    let missing_packs = |packs: Vec<&'static str>| {
        let open: Vec<_> = packs.into_iter().filter(|id| !installed(id)).collect();
        missing("Translation", &open)
    };
    match chosen {
        Some(QUICK) if is_quick => None,
        Some(QUICK) => Some(match packs() {
            Some(packs) => missing_packs(packs),
            None => {
                let target = language_name(job.target);
                let message = match job.source.map(language_name) {
                    Some(source) => format!("The quick translation cannot translate {source} into {target}."),
                    None => format!("The quick translation cannot translate into {target}."),
                };
                let error = AppError::new(ErrorCode::UnsupportedLanguage, message)
                    .with_hint("Let LINGUA choose the model automatically, or choose an online service.");
                Obstacle { error, models: vec![] }
            }
        }),
        Some(_) => (!installed(TRANSLATION_MODEL)).then(|| missing("Translation", &[TRANSLATION_MODEL])),
        None if is_quick || installed(TRANSLATION_MODEL) => None,
        None => {
            // The large model is thirty times as large, so it is only asked for when it is needed.
            let is_enough = job.mode == LatencyMode::LowLatency
                || job.mode == LatencyMode::Balanced
                    && job.source.is_some_and(|source| quick_is_good_enough(source, job.target));
            Some(match packs().filter(|_| is_enough && job.source.is_some()) {
                Some(packs) => missing_packs(packs),
                None => missing("Translation", &[TRANSLATION_MODEL]),
            })
        }
    }
}

fn missing(job: &str, ids: &[&str]) -> Obstacle {
    let megabytes = ids.iter().filter_map(|id| catalog::find(id)).map(|e| e.download_bytes()).sum::<u64>() / 1_000_000;
    let size =
        if megabytes >= 1000 { format!("{:.1} GB", megabytes as f32 / 1000.0) } else { format!("{megabytes} MB") };
    let (what, are) = if ids.len() == 1 { ("a model", "is") } else { ("models", "are") };
    let names = ids.iter().map(|id| name_of(id)).collect::<Vec<_>>().join(" and ");
    let message = format!("{job} on this computer needs {what} that {are} not installed yet.");
    let error = AppError::new(ErrorCode::ModelNotInstalled, message)
        .with_hint(format!("Download {names} ({size}), or choose an online service."));
    Obstacle { error, models: ids.iter().map(|id| (*id).into()).collect() }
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
            ServiceKind::Translation => unreachable!("has its own tests"),
        }
    }

    fn job(source: Option<&'static str>, target: &'static str, mode: LatencyMode) -> TranslationJob<'static> {
        TranslationJob { model: None, source, target, mode, terms: false }
    }

    /// The downloads that a translation asks for.
    fn needed_for(have: &[&str], job: &TranslationJob) -> Vec<String> {
        translation_obstacle(&|id| have.contains(&id), job).map(|obstacle| obstacle.models).unwrap_or_default()
    }

    #[test]
    fn without_models_every_job_names_its_download() {
        let runtime = runtime();
        let heard = |language| runtime.recognition_obstacle(None, language).unwrap().models;
        assert_eq!(heard(None), ["cohere-transcribe-2-nano"]);
        assert_eq!(heard(Some("th")), ["qwen3-asr-0.6b"]);
        assert_eq!(runtime.speech_obstacle(None, Some("vi")).unwrap().models, ["supertonic-3"]);
        assert_eq!(runtime.missing_speaker_model(), Some("campplus"));
        let live = [None, Some("vi"), Some("th")].map(|language| runtime.missing_live_model(language));
        assert_eq!(live, [Some("nemotron-streaming-0.6b"), Some("nemotron-streaming-0.6b"), None]);

        let detected = job(None, "vi", LatencyMode::Balanced);
        assert_eq!(runtime.translation_obstacle(&detected).unwrap().models, ["hy-mt3-1.8b"]);
        assert_eq!(runtime.missing_quick_models(&detected), ["quick-vi"]);
        assert!(runtime.quick_translator(&detected).is_none());
        let error = runtime.translator(&detected).err().unwrap();
        assert_eq!(error.code, ErrorCode::ModelNotInstalled);
        assert_eq!(error.hint.unwrap(), "Download Hy-MT3 1.8B (1.3 GB), or choose an online service.");
        assert_eq!(runtime.recognizer(None, None, true).err().unwrap().code, ErrorCode::ModelNotInstalled);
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
    fn one_voice_that_speaks_at_once_is_enough() {
        assert_eq!(missing_fast_voice(&|_| false, "vi"), Some("piper-vi-vais1000"));
        assert_eq!(missing_fast_voice(&|id| id == "supertonic-3", "vi"), Some("piper-vi-vais1000"));
        assert_eq!(missing_fast_voice(&|id| id == "piper-vi-vais1000", "vi"), None);
        // There are two for German.
        let kerstin = |id: &str| id == "piper-de-kerstin";
        assert!(missing_fast_voice(&|_| false, "de").is_some() && missing_fast_voice(&kerstin, "de").is_none());
        assert_eq!(missing_fast_voice(&|_| false, "ja"), None, "there is none");
    }

    #[test]
    fn a_favourite_speaks_and_a_quick_one_first() {
        use LatencyMode::{Accuracy, Balanced};
        let (calm, quick, german) = ("supertonic-3/F1", "piper-vi-vais1000/vais1000", "piper-de-thorsten/thorsten");
        let favorite = |installed: &[&str], voices: &[&'static str], language: &str, mode: LatencyMode| {
            favorite_voice(&|id| installed.contains(&id), voices.iter().copied(), language, mode)
        };
        let both = ["supertonic-3", "piper-vi-vais1000"];
        assert_eq!(favorite(&both, &[calm, quick], "vi", Balanced), Some(quick));
        assert_eq!(favorite(&both, &[quick, calm], "vi", Accuracy), Some(calm));
        assert_eq!(favorite(&both, &[calm, quick], "ja", Balanced), Some(calm));
        assert_eq!(favorite(&both, &[german, "nobody"], "vi", Balanced), None);
        assert_eq!(favorite(&["supertonic-3"], &[quick], "vi", Balanced), None, "its model is not there");
    }

    #[test]
    fn a_small_download_is_enough_where_the_quick_models_are_good() {
        use LatencyMode::{Accuracy, Balanced, LowLatency};
        assert_eq!(needed_for(&[], &job(Some("en"), "vi", Balanced)), ["quick-vi"]);
        assert_eq!(needed_for(&[], &job(Some("fr"), "vi", Balanced)), ["quick-vi", "quick-fr"]);
        assert_eq!(needed_for(&[], &job(Some("ja"), "vi", Balanced)), ["hy-mt3-1.8b"]);
        assert_eq!(needed_for(&[], &job(Some("ja"), "vi", LowLatency)), ["quick-vi", "quick-ja"]);
        assert_eq!(needed_for(&["quick-vi"], &job(Some("ja"), "vi", LowLatency)), ["quick-ja"]);
        assert_eq!(needed_for(&[], &job(Some("en"), "vi", Accuracy)), ["hy-mt3-1.8b"]);
        // There is no pack for Malay.
        assert_eq!(needed_for(&[], &job(Some("en"), "ms", LowLatency)), ["hy-mt3-1.8b"]);
        let error = translation_obstacle(&|_| false, &job(Some("fr"), "vi", Balanced)).unwrap().error;
        assert_eq!(error.message, "Translation on this computer needs models that are not installed yet.");
        assert!(
            error.hint.unwrap().starts_with("Download Quick Vietnamese translation and Quick French translation (")
        );
    }

    #[test]
    fn every_installed_translator_can_be_used() {
        for mode in [LatencyMode::LowLatency, LatencyMode::Balanced, LatencyMode::Accuracy] {
            assert!(needed_for(&["hy-mt3-1.8b"], &job(Some("ja"), "vi", mode)).is_empty());
            assert!(needed_for(&["quick-vi"], &job(Some("en"), "vi", mode)).is_empty());
            // A detected language may be one that the pack knows.
            assert!(needed_for(&["quick-vi"], &job(None, "vi", mode)).is_empty());
            assert!(needed_for(&["quick-vi"], &job(None, "en", mode)).is_empty());
            assert_eq!(needed_for(&["quick-vi"], &job(None, "ja", mode)), ["hy-mt3-1.8b"]);
        }
    }

    #[test]
    fn a_chosen_translator_must_be_installed_and_know_the_languages() {
        let choose =
            |model, source, target| TranslationJob { model: Some(model), ..job(source, target, LatencyMode::Balanced) };
        assert_eq!(needed_for(&["quick-vi"], &choose("hy-mt3-1.8b", Some("en"), "vi")), ["hy-mt3-1.8b"]);
        assert_eq!(needed_for(&["hy-mt3-1.8b"], &choose("quick", Some("en"), "vi")), ["quick-vi"]);
        assert_eq!(needed_for(&["hy-mt3-1.8b"], &choose("quick", None, "vi")), ["quick-vi"]);
        let code = |job: &TranslationJob| translation_obstacle(&|_| false, job).unwrap().error.code;
        assert_eq!(code(&choose("quick", Some("en"), "ms")), ErrorCode::UnsupportedLanguage);
        assert_eq!(code(&choose("quick", None, "en")), ErrorCode::UnsupportedLanguage);
        assert_eq!(code(&choose("gone", Some("en"), "vi")), ErrorCode::NotFound);
    }

    #[test]
    fn voices_depend_on_the_language_and_the_chosen_voice() {
        use ServiceKind::Speech;
        assert_eq!(needed(Speech, &["piper-vi-vais1000"], None, Some("vi")), None);
        assert_eq!(needed(Speech, &["piper-vi-vais1000"], None, Some("en")).unwrap().models, ["supertonic-3"]);
        let chosen = Some("piper-vi-vais1000/vais1000");
        assert_eq!(needed(Speech, &[], chosen, Some("vi")).unwrap().models, ["piper-vi-vais1000"]);
        assert_eq!(needed(Speech, &[], chosen, Some("en")).unwrap().models, ["supertonic-3"]);
        // LINGUA takes another voice when this one is not there or cannot speak the language.
        assert_eq!(needed(Speech, &["supertonic-3"], chosen, Some("vi")), None);
        assert_eq!(needed(Speech, &["supertonic-3"], chosen, Some("en")), None);
        let thai = needed(Speech, &["supertonic-3"], None, Some("th")).unwrap();
        assert_eq!(thai.error.message, "No voice on this computer speaks Thai.");
        assert!(thai.models.is_empty());
    }

    #[test]
    fn the_model_of_the_chosen_voice_speaks() {
        let speaks_in = |mode, have: &[&str], voice_id, language| {
            speaking_model(&|id| have.contains(&id), voice_id, language, mode).map_or("", |m| m.id)
        };
        let speaks = |have: &[&str], voice_id, language| speaks_in(LatencyMode::Accuracy, have, voice_id, language);
        let (both, piper) = (["supertonic-3", "piper-vi-vais1000"], Some("piper-vi-vais1000/vais1000"));
        assert_eq!(speaks(&both, piper, "vi"), "piper-vi-vais1000");
        assert_eq!(speaks(&both, None, "vi"), "supertonic-3");
        for mode in [LatencyMode::LowLatency, LatencyMode::Balanced] {
            assert_eq!(speaks_in(mode, &both, None, "vi"), "piper-vi-vais1000", "it speaks nearly at once");
            assert_eq!(speaks_in(mode, &["supertonic-3"], None, "vi"), "supertonic-3");
            assert_eq!(speaks_in(mode, &both, Some("supertonic-3/F1"), "vi"), "supertonic-3", "the user has chosen it");
        }
        assert_eq!(speaks(&both, piper, "en"), "supertonic-3", "the chosen voice speaks only Vietnamese");
        assert_eq!(speaks(&["supertonic-3"], piper, "vi"), "supertonic-3");
        assert_eq!(speaks(&["supertonic-3", "paradee-zh"], None, "zh-Hans"), "paradee-zh");
        assert_eq!(speaks(&both, None, "th"), "");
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
        let translators: Vec<_> = descriptor.services[1].models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(translators, ["automatic", "hy-mt3-1.8b", "quick"]);
    }

    #[tokio::test]
    async fn local_voices_are_listed_before_they_are_installed() {
        let voices = runtime().voices(None, "vi", LatencyMode::Balanced).worker.voices().await.unwrap();
        assert!(!voices.is_empty() && voices.iter().all(|v| !v.installed && v.model_id.is_some()));
    }

    #[tokio::test]
    async fn a_service_outlives_its_memory() {
        let runtime = runtime();
        let voices = || runtime.voices(None, "vi", LatencyMode::Balanced).worker;
        let before = voices();
        runtime.release().await;
        assert!(Arc::ptr_eq(&before, &voices()));
        runtime.close("supertonic-3").await;
        assert!(!Arc::ptr_eq(&before, &voices()));
    }

    #[test]
    fn nothing_is_kept_for_a_job_that_is_done_elsewhere() {
        let runtime = runtime();
        let voices = Arc::downgrade(&runtime.voices(None, "vi", LatencyMode::Balanced).worker);
        runtime.keep_only(&[ServiceKind::Speech]);
        assert!(voices.upgrade().is_some());
        runtime.keep_only(&[ServiceKind::Recognition]);
        let started = std::time::Instant::now();
        while voices.upgrade().is_some() {
            assert!(started.elapsed().as_secs() < 5, "the voices are still in memory");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    #[test]
    fn a_service_is_created_once() {
        let runtime = runtime();
        let voices = || runtime.voices(None, "vi", LatencyMode::Balanced).worker;
        let first = voices();
        assert!(Arc::ptr_eq(&first, &voices()));
        runtime.set_threads(None);
        assert!(Arc::ptr_eq(&first, &voices()));
        runtime.set_threads(Some(1));
        assert!(!Arc::ptr_eq(&first, &voices()));
    }
}
