//! Knows the connections and creates the services that the settings ask for.

use crate::voices::Listed;
use async_trait::async_trait;
use lingua_engine::ports::{Service, Services};
use lingua_local::runtime::{self, LocalRuntime, TranslationJob};
use lingua_providers::network::is_loopback;
use lingua_providers::windows_voices::{self, WindowsVoices};
use lingua_providers::{
    ConnectionConfig, Provider, SoundJudge, SpeakerIdentifier, SpeechRecognizer, SpeechSynthesizer, Translator,
    VoiceDetector, registry,
};
use lingua_store::Store;
use lingua_types::{
    ActiveService, AppError, AppResult, Connection, ErrorCode, GlossaryEntry, LOCAL_CONNECTION_ID, ProviderDescriptor,
    ProviderKind, Secret, ServiceKind, ServiceState, Settings, find_language, same_language,
};
use reqwest::Url;
use std::sync::{Arc, RwLock};

/// A connection together with its key.
#[derive(Clone)]
pub(crate) struct Account {
    pub connection: Connection,
    pub key: Option<Secret>,
}

pub(crate) struct Desk {
    accounts: RwLock<Vec<Account>>,
    client: reqwest::Client,
    pub runtime: LocalRuntime,
    store: Arc<Store>,
}

impl Desk {
    pub fn new(accounts: Vec<Account>, client: reqwest::Client, runtime: LocalRuntime, store: Arc<Store>) -> Self {
        Self { accounts: RwLock::new(accounts), client, runtime, store }
    }

    pub fn accounts(&self) -> Vec<Account> {
        self.accounts.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn connections(&self) -> Vec<Connection> {
        self.accounts().into_iter().map(|a| a.connection).collect()
    }

    pub fn account(&self, id: &str) -> Option<Account> {
        self.accounts().into_iter().find(|a| a.connection.id == id)
    }

    /// Adds the account, or replaces the one with the same id.
    pub fn put(&self, account: Account) {
        let mut accounts = self.accounts.write().unwrap_or_else(|e| e.into_inner());
        match accounts.iter_mut().find(|a| a.connection.id == account.connection.id) {
            Some(known) => *known = account,
            None => accounts.push(account),
        }
    }

    pub fn remove(&self, id: &str) {
        self.accounts.write().unwrap_or_else(|e| e.into_inner()).retain(|a| a.connection.id != id);
    }

    pub fn config(&self, account: &Account) -> ConnectionConfig {
        ConnectionConfig {
            connection: account.connection.clone(),
            key: account.key.clone(),
            client: self.client.clone(),
        }
    }

    /// The account for a job, if the user allows it to be used.
    fn chosen(&self, settings: &Settings, id: &str, job: ServiceKind) -> AppResult<Account> {
        let account = self.account(id).ok_or_else(|| {
            AppError::new(ErrorCode::ProviderNotConfigured, format!("No provider is selected for {}.", name_of(job)))
                .with_hint("Choose one in the settings.")
        })?;
        permit(settings, &account.connection)?;
        Ok(account)
    }

    /// A service of a provider that is reached over the network, or of Windows.
    fn remote<T: ?Sized>(
        &self,
        account: &Account,
        job: ServiceKind,
        model: Option<&str>,
        languages: &[Option<&str>],
        create: impl Fn(&dyn Provider, &ConnectionConfig, Option<&str>) -> AppResult<Arc<T>>,
    ) -> AppResult<Service<T>> {
        let provider = provider(account.connection.kind)?;
        let descriptor = provider.descriptor();
        for language in languages.iter().copied().flatten() {
            check_language(&descriptor, &account.connection.name, job, language)?;
        }
        let worker = create(provider, &self.config(account), model)?;
        Ok(Service { worker, info: describe(&account.connection, job, model, &descriptor) })
    }

    /// The connection that speaks. The provider of the voice comes first that the user has chosen for
    /// this language. When it cannot be used, the general choice counts.
    fn speaking(&self, settings: &Settings) -> AppResult<Account> {
        let voice = settings.dubbing.voices.get(&settings.translation.target_language);
        let own = voice.and_then(|v| self.chosen(settings, &v.connection_id, ServiceKind::Speech).ok());
        own.map_or_else(|| self.chosen(settings, &settings.dubbing.service.connection_id, ServiceKind::Speech), Ok)
    }

    /// The voice of this computer that the user has chosen for the target language, else a favourite. Without both
    /// the automatic choice decides.
    fn chosen_voice(&self, settings: &Settings) -> Option<String> {
        let language = &settings.translation.target_language;
        if let Some(voice) = settings.dubbing.voices.get(language) {
            return Some(voice.voice_id.clone());
        }
        let favorites = self.store.favorite_voices().unwrap_or_default();
        let here = favorites.iter().filter(|v| v.connection_id == LOCAL_CONNECTION_ID).map(|v| v.voice_id.as_str());
        self.runtime.favorite_voice(here, language, settings.recognition.latency_mode).map(str::to_owned)
    }

    /// The voices of one connection.
    pub fn voices(&self, settings: &Settings, account: &Account) -> AppResult<(Listed, ActiveService)> {
        let connection = &account.connection;
        let choice = &settings.dubbing.service;
        let model = choice.model.as_deref().filter(|_| choice.connection_id == connection.id);
        let Service { worker, info } = if connection.kind == ProviderKind::Local {
            let target = &settings.translation.target_language;
            let chosen = self.chosen_voice(settings);
            let local = self.runtime.voices(chosen.as_deref(), target, settings.recognition.latency_mode);
            Service { worker: local.worker, info: here(connection, local.model) }
        } else {
            self.remote(account, ServiceKind::Speech, model, &[], |p, config, model| p.synthesizer(config, model))?
        };
        let typed = settings.dubbing.voices.values().filter(|v| v.connection_id == connection.id);
        let typed = typed.map(|v| v.voice_id.clone()).collect();
        Ok((Listed::new(worker, connection.clone(), info.model.clone(), typed, self.store.clone()), info))
    }

    /// What the job needs, for the setup screens. `speech` also looks for a voice.
    pub async fn state(&self, settings: &Settings, job: ServiceKind) -> ServiceState {
        let outcome = match job {
            ServiceKind::Recognition => self.recognizer(settings).map(|s| s.info),
            ServiceKind::Translation => self.translator(settings).map(|s| s.info),
            ServiceKind::Speech => self.can_speak(settings).await,
        };
        let connection_id = match job {
            ServiceKind::Recognition => &settings.recognition.service.connection_id,
            ServiceKind::Translation => &settings.translation.service.connection_id,
            ServiceKind::Speech => &self
                .speaking(settings)
                .map_or_else(|_| settings.dubbing.service.connection_id.clone(), |account| account.connection.id),
        };
        let account = self.account(connection_id);
        let is_local = account.as_ref().is_some_and(|a| a.connection.kind == ProviderKind::Local);
        let obstacle = if is_local { self.obstacle(settings, job) } else { None };
        let missing_models = obstacle.map_or_else(Vec::new, |o| o.models);
        let mut optional_models = self.optional_models(settings, job, is_local);
        optional_models.retain(|id| !missing_models.contains(id));
        let provider = match &outcome {
            Ok(info) => Some(info.clone()),
            Err(_) => account.map(|a| ActiveService {
                is_local: on_this_computer(&a.connection),
                connection_id: a.connection.id,
                name: a.connection.name,
                model: None,
            }),
        };
        let (ready, problem) = (outcome.is_ok(), outcome.err());
        ServiceState { service: job, ready, provider, problem, missing_models, optional_models }
    }

    /// Models that tell speakers apart, that show the words and the translation of a line while it is
    /// still being spoken, or whose voice speaks nearly at once.
    fn optional_models(&self, settings: &Settings, job: ServiceKind, is_local: bool) -> Vec<String> {
        let shows_words = is_local && settings.recognition.live_preview;
        let ids: Vec<&str> = match job {
            ServiceKind::Recognition => {
                let speakers =
                    settings.recognition.identify_speakers.then(|| self.runtime.missing_speaker_model()).flatten();
                let has_room = shows_words && crate::memory_bytes() >= crate::ENOUGH_FOR_INSTANT_TEXT;
                let language = settings.recognition.source_language.as_deref();
                let instant = has_room.then(|| self.runtime.missing_live_model(language)).flatten();
                speakers.into_iter().chain(instant).collect()
            }
            ServiceKind::Translation if shows_words => {
                self.runtime.missing_quick_models(&self.translation_job(settings, None))
            }
            ServiceKind::Speech => {
                let language = &settings.translation.target_language;
                let is_automatic = is_local && self.chosen_voice(settings).is_none();
                let is_wanted = is_automatic && settings.recognition.latency_mode.prefers_fast_voices();
                is_wanted.then(|| self.runtime.missing_fast_voice(language)).flatten().into_iter().collect()
            }
            ServiceKind::Translation => vec![],
        };
        ids.into_iter().map(str::to_owned).collect()
    }

    fn translation_job<'a>(&self, settings: &'a Settings, model: Option<&'a str>) -> TranslationJob<'a> {
        let target = settings.translation.target_language.as_str();
        let is_for_target = |entry: &GlossaryEntry| entry.target_language.as_deref().is_none_or(|l| l == target);
        TranslationJob {
            model,
            source: settings.recognition.source_language.as_deref(),
            target,
            mode: settings.recognition.latency_mode,
            terms: settings.translation.use_glossary
                && self.store.glossary().is_ok_and(|all| all.iter().any(|e| e.enabled && is_for_target(e))),
        }
    }

    pub fn obstacle(&self, settings: &Settings, job: ServiceKind) -> Option<runtime::Obstacle> {
        let local = self.account(LOCAL_CONNECTION_ID);
        let general = local.as_ref().and_then(|a| a.connection.models.get(job));
        match job {
            ServiceKind::Recognition => {
                let model = settings.recognition.service.model.as_deref().or(general);
                self.runtime.recognition_obstacle(model, settings.recognition.source_language.as_deref())
            }
            ServiceKind::Translation => {
                let model = settings.translation.service.model.as_deref().or(general);
                self.runtime.translation_obstacle(&self.translation_job(settings, model))
            }
            ServiceKind::Speech => {
                let target = &settings.translation.target_language;
                let voice = settings.dubbing.voices.get(target).map(|v| v.voice_id.as_str());
                self.runtime.speech_obstacle(voice, Some(target))
            }
        }
    }

    /// Creating the service is not enough here, because it may have no voice for the language.
    async fn can_speak(&self, settings: &Settings) -> AppResult<ActiveService> {
        let service = self.synthesizer(settings)?;
        let target = &settings.translation.target_language;
        // Voices of an online provider are only read from memory: a check must not wait for the internet.
        let account = self.speaking(settings)?;
        let (listed, _) = self.voices(settings, &account)?;
        match listed.known().await? {
            Some(voices) if !voices.iter().any(|v| v.installed && v.speaks(target)) => {
                Err(no_voice(&service.info, target))
            }
            _ => Ok(service.info),
        }
    }
}

#[async_trait]
impl Services for Desk {
    fn recognizer(&self, settings: &Settings) -> AppResult<Service<dyn SpeechRecognizer>> {
        let choice = &settings.recognition.service;
        let language = settings.recognition.source_language.as_deref();
        let account = self.chosen(settings, &choice.connection_id, ServiceKind::Recognition)?;
        if account.connection.kind == ProviderKind::Local {
            let model = choice.model.as_deref().or(account.connection.models.get(ServiceKind::Recognition));
            let local = self.runtime.recognizer(model, language, settings.recognition.live_preview)?;
            return Ok(Service { worker: local.worker, info: here(&account.connection, local.model) });
        }
        let model = choice.model.as_deref();
        self.remote(&account, ServiceKind::Recognition, model, &[language], |p, config, model| {
            p.recognizer(config, model)
        })
    }

    fn translator(&self, settings: &Settings) -> AppResult<Service<dyn Translator>> {
        let choice = &settings.translation.service;
        let account = self.chosen(settings, &choice.connection_id, ServiceKind::Translation)?;
        if account.connection.kind == ProviderKind::Local {
            let model = choice.model.as_deref().or(account.connection.models.get(ServiceKind::Translation));
            let local = self.runtime.translator(&self.translation_job(settings, model))?;
            return Ok(Service { worker: local.worker, info: here(&account.connection, local.model) });
        }
        let languages =
            [Some(settings.translation.target_language.as_str()), settings.recognition.source_language.as_deref()];
        self.remote(&account, ServiceKind::Translation, choice.model.as_deref(), &languages, |p, config, model| {
            p.translator(config, model)
        })
    }

    fn quick_translator(&self, settings: &Settings) -> Option<Service<dyn Translator>> {
        let connection = self.account(LOCAL_CONNECTION_ID)?.connection;
        let local = self.runtime.quick_translator(&self.translation_job(settings, None))?;
        Some(Service { worker: local.worker, info: here(&connection, local.model) })
    }

    fn synthesizer(&self, settings: &Settings) -> AppResult<Service<dyn SpeechSynthesizer>> {
        let target = &settings.translation.target_language;
        let account = self.speaking(settings)?;
        let connection = &account.connection;
        if connection.kind == ProviderKind::Local {
            if let Some(obstacle) = self.obstacle(settings, ServiceKind::Speech) {
                return Err(obstacle.error);
            }
        } else {
            check_language(&descriptor(connection.kind)?, &connection.name, ServiceKind::Speech, target)?;
        }
        let (listed, info) = self.voices(settings, &account)?;
        Ok(Service { worker: Arc::new(listed), info })
    }

    fn voice_detector(&self, settings: &Settings) -> AppResult<Box<dyn VoiceDetector>> {
        self.runtime.voice_detector(settings.recognition.voice_threshold)
    }

    fn sound_judge(&self) -> Arc<dyn SoundJudge> {
        self.runtime.sound_judge()
    }

    fn speaker_identifier(&self, _: &Settings) -> Option<Arc<dyn SpeakerIdentifier>> {
        self.runtime.speaker_identifier()
    }

    /// Everything else is in memory only as long as somebody uses it.
    async fn release(&self) {
        self.runtime.release().await;
        windows_voices::release().await;
    }
}

/// Every provider, in the order of the setup screens. What needs no account comes first.
pub(crate) fn descriptors() -> Vec<ProviderDescriptor> {
    let mut all = vec![runtime::descriptor(), WindowsVoices.descriptor()];
    all.extend(registry::providers().iter().map(|p| p.descriptor()));
    all
}

pub(crate) fn descriptor(kind: ProviderKind) -> AppResult<ProviderDescriptor> {
    if kind == ProviderKind::Local { Ok(runtime::descriptor()) } else { Ok(provider(kind)?.descriptor()) }
}

/// Everything but the models of LINGUA itself, which have no [`Provider`].
pub(crate) fn provider(kind: ProviderKind) -> AppResult<&'static dyn Provider> {
    match kind {
        ProviderKind::Windows => Ok(&WindowsVoices),
        kind => registry::find(kind).ok_or_else(|| AppError::internal("LINGUA does not know this provider.")),
    }
}

/// Refuses a connection that would send something to the internet when the user does not want that.
pub(crate) fn permit(settings: &Settings, connection: &Connection) -> AppResult<()> {
    if !settings.privacy.local_only || on_this_computer(connection) {
        return Ok(());
    }
    let message = format!("{} is an online service, and you have switched those off.", connection.name);
    Err(AppError::new(ErrorCode::ProviderNotConfigured, message)
        .with_hint("Choose a service on this computer, or allow online services in Settings, under Privacy."))
}

/// True when nothing leaves this computer.
pub(crate) fn on_this_computer(connection: &Connection) -> bool {
    match connection.kind {
        ProviderKind::Local | ProviderKind::Windows => true,
        _ => connection.endpoint.as_deref().and_then(|e| Url::parse(e).ok()).is_some_and(|url| is_loopback(&url)),
    }
}

pub(crate) fn no_voice(service: &ActiveService, language: &str) -> AppError {
    let language = find_language(language).map_or(language, |l| l.name);
    // The languages of an online provider depend on its model.
    let choice = if service.model.is_some() && !service.is_local {
        "another model for the voice, another provider"
    } else {
        "another provider for the voice"
    };
    AppError::new(ErrorCode::UnsupportedLanguage, format!("{} has no voice for {language}.", service.name))
        .with_hint(format!("Choose {choice}, or another language."))
}

fn check_language(descriptor: &ProviderDescriptor, name: &str, job: ServiceKind, language: &str) -> AppResult<()> {
    let known =
        descriptor.services.iter().find(|s| s.service == job).map(|s| s.languages.as_slice()).unwrap_or_default();
    // An empty list means that it depends on the model.
    if known.is_empty() || known.iter().any(|l| same_language(l, language)) {
        return Ok(());
    }
    let language_name = find_language(language).map_or(language, |l| l.name);
    let message = match job {
        ServiceKind::Recognition => format!("{name} does not understand {language_name}."),
        ServiceKind::Translation => format!("{name} does not translate {language_name}."),
        ServiceKind::Speech => format!("{name} has no voice for {language_name}."),
    };
    Err(AppError::new(ErrorCode::UnsupportedLanguage, message)
        .with_hint("Choose another provider or another language."))
}

fn describe(
    connection: &Connection,
    job: ServiceKind,
    model: Option<&str>,
    descriptor: &ProviderDescriptor,
) -> ActiveService {
    let default = descriptor.services.iter().find(|s| s.service == job).and_then(|s| s.default_model.as_deref());
    ActiveService {
        connection_id: connection.id.clone(),
        name: connection.name.clone(),
        model: model.or(connection.models.get(job)).or(default).map(str::to_owned),
        is_local: on_this_computer(connection),
    }
}

fn here(connection: &Connection, model: String) -> ActiveService {
    ActiveService {
        connection_id: connection.id.clone(),
        name: connection.name.clone(),
        model: Some(model),
        is_local: true,
    }
}

fn name_of(job: ServiceKind) -> &'static str {
    match job {
        ServiceKind::Recognition => "speech recognition",
        ServiceKind::Translation => "translation",
        ServiceKind::Speech => "the translated voice",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestApp, account, voice};
    use lingua_types::{ServiceChoice, Voice};

    #[tokio::test]
    async fn the_remembered_voices_are_those_of_the_chosen_model() {
        let test = TestApp::open();
        let desk = &test.app.0.desk;
        let with_model = |speech: Option<&str>| {
            let mut account = account("mine", ProviderKind::OpenAi);
            account.connection.models.speech = speech.map(Into::into);
            account
        };
        let settings = |model: Option<&str>| {
            let mut settings = Settings::default();
            settings.dubbing.service = ServiceChoice { connection_id: "mine".into(), model: model.map(Into::into) };
            settings
        };
        // OpenAI has the voice "Marin" only for its newer models. The list is a part of LINGUA.
        for (model, of_connection, has_marin) in
            [(None, None, true), (Some("tts-1"), None, false), (None, None, true), (None, Some("tts-1"), false)]
        {
            let (listed, _) = desk.voices(&settings(model), &with_model(of_connection)).unwrap();
            assert!(listed.known().await.unwrap().is_none(), "nothing is known about the voices of another model");
            let voices = listed.list(false).await.unwrap().voices;
            assert_eq!(voices.iter().any(|v| v.voice_id == "marin"), has_marin, "{model:?} {of_connection:?}");
            assert!(listed.known().await.unwrap().is_some());
        }
    }

    #[tokio::test]
    async fn a_language_without_a_voice_may_only_need_another_model() {
        let test = TestApp::open();
        let desk = &test.app.0.desk;
        let mut settings = Settings::default();
        settings.translation.target_language = "th".into();
        let french = Voice { languages: vec!["fr".into()], ..voice("mine", "anna") };
        for (kind, model, choice) in [
            (ProviderKind::ElevenLabs, Some("eleven_flash_v2_5"), "another model for the voice, another provider"),
            (ProviderKind::AzureSpeech, None, "another provider for the voice"),
        ] {
            desk.put(account("mine", kind));
            settings.dubbing.service = ServiceChoice { connection_id: "mine".into(), model: model.map(Into::into) };
            test.app.0.store.cache_voices("mine", model, std::slice::from_ref(&french), 1).unwrap();
            let problem = desk.state(&settings, ServiceKind::Speech).await.problem.unwrap();
            assert_eq!(problem.message, "Online has no voice for Thai.");
            assert_eq!(problem.hint.unwrap(), format!("Choose {choice}, or another language."));
        }
    }
}
