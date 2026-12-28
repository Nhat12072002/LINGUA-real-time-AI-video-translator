//! The voices of all providers, and what LINGUA remembers about them.

use crate::desk::{Account, descriptor, permit};
use crate::journal::unix_ms;
use crate::{App, blocking};
use async_trait::async_trait;
use lingua_providers::{SpeechRequest, SpeechStream, SpeechSynthesizer};
use lingua_store::Store;
use lingua_types::{
    AppError, AppResult, Capabilities, Connection, ConnectionStatus, Gender, ProviderKind, ServiceKind, Voice, VoiceRef,
};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

/// An online provider rarely changes its voices. The user can ask for a new list at any time.
const REMEMBER_MS: i64 = 7 * 24 * 3_600_000;

/// Speaks like the service behind it, but knows its voices from memory.
pub(crate) struct Listed {
    worker: Arc<dyn SpeechSynthesizer>,
    connection: Connection,
    /// Other models have other voices, which speak other languages.
    model: Option<String>,
    /// Ids the user has entered. The provider may accept a voice that it does not list.
    typed: Vec<String>,
    store: Arc<Store>,
}

pub(crate) struct List {
    pub voices: Vec<Voice>,
    /// Why the list may be out of date.
    pub problem: Option<AppError>,
}

impl Listed {
    pub fn new(
        worker: Arc<dyn SpeechSynthesizer>,
        connection: Connection,
        model: Option<String>,
        typed: Vec<String>,
        store: Arc<Store>,
    ) -> Self {
        Self { worker, connection, model, typed, store }
    }

    /// The voices of this computer are asked for every time, because that costs nothing.
    fn is_here(&self) -> bool {
        matches!(self.connection.kind, ProviderKind::Local | ProviderKind::Windows)
    }

    async fn remembered(&self) -> AppResult<Option<(Vec<Voice>, i64)>> {
        let (store, id, model) = (self.store.clone(), self.connection.id.clone(), self.model.clone());
        let list = blocking(move || store.cached_voices(&id, model.as_deref())).await?;
        Ok(list.filter(|(voices, _)| !voices.is_empty()))
    }

    /// Asks the provider and remembers the answer.
    async fn ask(&self) -> AppResult<Vec<Voice>> {
        let mut voices = self.worker.voices().await?;
        let (store, id, model) = (self.store.clone(), self.connection.id.clone(), self.model.clone());
        let remember = !self.is_here();
        blocking(move || {
            if remember {
                store.cache_voices(&id, model.as_deref(), &voices, unix_ms())?;
            }
            let favorites: HashSet<VoiceRef> = store.favorite_voices()?.into_iter().collect();
            for voice in &mut voices {
                voice.favorite = favorites.contains(&voice.reference());
            }
            Ok(voices)
        })
        .await
    }

    pub async fn list(&self, refresh: bool) -> AppResult<List> {
        let remembered = if self.is_here() { None } else { self.remembered().await? };
        let is_fresh = |at: i64| unix_ms().saturating_sub(at) < REMEMBER_MS;
        let mut list = match remembered {
            Some((voices, at)) if !refresh && is_fresh(at) => List { voices, problem: None },
            old => match (self.ask().await, old) {
                (Ok(voices), _) => List { voices, problem: None },
                (Err(error), Some((voices, _))) => List { voices, problem: Some(error) },
                // A server without a list of voices can still speak with the one that was entered.
                (Err(error), None) if !self.typed.is_empty() => List { voices: vec![], problem: Some(error) },
                (Err(error), None) => return Err(error),
            },
        };
        self.add_typed(&mut list.voices);
        Ok(list)
    }

    /// The voices as far as they are known without the internet. `None` when nothing is known.
    pub async fn known(&self) -> AppResult<Option<Vec<Voice>>> {
        if self.is_here() {
            return self.list(false).await.map(|l| Some(l.voices));
        }
        let mut voices = self.remembered().await?.map(|(voices, _)| voices);
        if let Some(voices) = &mut voices {
            self.add_typed(voices);
        }
        Ok(voices)
    }

    fn add_typed(&self, voices: &mut Vec<Voice>) {
        if self.is_here() {
            return;
        }
        for id in &self.typed {
            if !voices.iter().any(|v| v.voice_id == *id) {
                voices.push(self.unlisted(id));
            }
        }
    }

    fn unlisted(&self, id: &str) -> Voice {
        Voice {
            connection_id: self.connection.id.clone(),
            voice_id: id.into(),
            name: id.into(),
            provider_name: self.connection.name.clone(),
            languages: vec![],
            accent: None,
            gender: Gender::Unknown,
            age: None,
            description: None,
            tags: vec![],
            styles: vec![],
            installed: true,
            model_id: None,
            license: None,
            favorite: false,
        }
    }
}

#[async_trait]
impl SpeechSynthesizer for Listed {
    fn capabilities(&self) -> Capabilities {
        self.worker.capabilities()
    }

    async fn voices(&self) -> AppResult<Vec<Voice>> {
        Ok(self.list(false).await?.voices)
    }

    async fn prepare(&self, voice_id: &str) -> AppResult<()> {
        self.worker.prepare(voice_id).await
    }

    async fn synthesize(&self, request: &SpeechRequest, cancel: &CancellationToken) -> AppResult<SpeechStream> {
        self.worker.synthesize(request, cancel).await
    }

    async fn release(&self) {
        self.worker.release().await;
    }
}

impl App {
    /// The voices of every provider that is ready. One that fails does not hide the others.
    pub async fn list_voices(&self, refresh: bool) -> AppResult<Vec<Voice>> {
        let settings = self.settings();
        let mut lists = JoinSet::new();
        for (place, account) in self.0.desk.accounts().into_iter().enumerate() {
            if !can_speak(&account) || permit(&settings, &account.connection).is_err() {
                continue;
            }
            let Ok((listed, _)) = self.0.desk.voices(&settings, &account) else { continue };
            // A provider that did not answer the last time would hold up the whole list.
            let ask = refresh || account.connection.status != ConnectionStatus::Failed;
            lists.spawn(async move {
                let answer = if ask {
                    listed.list(refresh).await
                } else {
                    listed.known().await.map(|v| List { voices: v.unwrap_or_default(), problem: None })
                };
                (place, account.connection.name, answer)
            });
        }
        let mut answers = vec![];
        while let Some(answer) = lists.join_next().await {
            answers.extend(answer.ok());
        }
        // The order of the connections, not of the answers.
        answers.sort_by_key(|(place, ..)| *place);
        let mut voices = vec![];
        for (_, name, answer) in answers {
            let problem = match answer {
                Ok(list) => {
                    voices.extend(list.voices);
                    list.problem
                }
                Err(error) => Some(error),
            };
            if let Some(error) = problem {
                tracing::warn!(code = ?error.code, "the voices of a provider could not be loaded");
                self.0.outbox.problem(&format!("The voices of {name} could not be loaded"), &error);
            }
        }
        Ok(voices)
    }

    pub async fn set_favorite_voice(&self, voice: VoiceRef, favorite: bool) -> AppResult<()> {
        self.with_store(move |store| store.set_favorite_voice(&voice, favorite)).await
    }
}

/// Without a key there is no point in asking, and the list of providers already says what is missing.
fn can_speak(account: &Account) -> bool {
    let Ok(descriptor) = descriptor(account.connection.kind) else { return false };
    let speaks = descriptor.services.iter().any(|s| s.service == ServiceKind::Speech);
    speaks && (!descriptor.needs_key || account.key.is_some())
}
