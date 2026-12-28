//! Accounts and servers: saving, testing and deleting them.

use crate::App;
use crate::desk::{Account, descriptor, permit, provider};
use crate::journal::unix_ms;
use lingua_engine::Renewal;
use lingua_engine::ports::Events;
use lingua_local::runtime;
use lingua_providers::ConnectionConfig;
use lingua_providers::network::{host_ip, is_loopback};
use lingua_store::{KeyStore, Store};
use lingua_types::{
    AppError, AppEvent, AppResult, Connection, ConnectionInput, ConnectionStatus, ConnectionTest, ErrorCode,
    LOCAL_CONNECTION_ID, ModelOption, ProviderKind, Secret, ServiceChoice, ServiceKind, ServiceModels, Settings,
    WINDOWS_CONNECTION_ID,
};
use reqwest::Url;
use std::net::IpAddr;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const TIMEOUT_MS: std::ops::RangeInclusive<u32> = 1_000..=120_000;
const MOST_RETRIES: u8 = 5;
const LONGEST_NAME: usize = 60;
/// The user waits for a test, so it ends earlier than a normal request may.
const TEST_LIMIT: Duration = Duration::from_secs(25);

/// Reads all connections with their keys. Adds the two that belong to every computer. The error is
/// about a key that could not be read, which must not keep LINGUA from starting.
pub(crate) fn load(store: &Store, keys: &dyn KeyStore) -> AppResult<(Vec<Account>, Option<AppError>)> {
    let mut connections = store.connections()?;
    for (id, kind, name) in [
        (LOCAL_CONNECTION_ID, ProviderKind::Local, runtime::NAME),
        (WINDOWS_CONNECTION_ID, ProviderKind::Windows, "Windows"),
    ] {
        if !connections.iter().any(|c| c.id == id) {
            let connection = builtin(id, kind, name);
            store.save_connection(&connection)?;
            connections.push(connection);
        }
    }
    let (mut accounts, mut problem) = (vec![], None);
    for mut connection in connections {
        let key = match keys.get(&connection.id) {
            _ if !connection.has_key => None,
            Ok(None) => {
                // Somebody removed it in the Credential Manager of Windows.
                connection.has_key = false;
                connection.status = ConnectionStatus::NeedsSetup;
                store.save_connection(&connection)?;
                None
            }
            Ok(key) => key,
            Err(error) => {
                // Windows may be able to read it at the next start, so the database is not told.
                connection.has_key = false;
                connection.status = ConnectionStatus::NeedsSetup;
                connection.status_message = Some(error.message.clone());
                problem = Some(error);
                None
            }
        };
        accounts.push(Account { connection, key });
    }
    Ok((accounts, problem))
}

fn builtin(id: &str, kind: ProviderKind, name: &str) -> Connection {
    Connection {
        id: id.into(),
        kind,
        name: name.into(),
        endpoint: None,
        region: None,
        timeout_ms: 30_000,
        max_retries: 0,
        models: ServiceModels::default(),
        has_key: false,
        builtin: true,
        status: ConnectionStatus::Ready,
        status_message: None,
        checked_at: None,
    }
}

impl App {
    /// Stores the connection and its key, and then tests it in the background.
    pub async fn save_connection(&self, input: ConnectionInput) -> AppResult<Connection> {
        let _change = self.0.changes.lock().await;
        let old = self.existing(&input)?;
        let mut account = checked(input, old.as_ref())?;
        if old.is_none() {
            account.connection.name = self.free_name(&account.connection.name);
        }
        let (keys, new) = (self.0.keys.clone(), account.clone());
        self.with_store(move |store| {
            let id = &new.connection.id;
            if old.as_ref().is_some_and(|old| !same_account(old, &new)) {
                // Another account has other voices.
                store.forget_voices(id)?;
            }
            let old_key = old.as_ref().and_then(|o| o.key.as_ref());
            change_key(keys.as_ref(), id, old_key, new.key.as_ref(), || store.save_connection(&new.connection))
        })
        .await?;
        self.0.desk.put(account.clone());
        self.send_connections();
        self.0.engine.renew(Renewal::Connection(account.connection.id.clone()));
        if account.connection.status == ConnectionStatus::Unknown {
            self.check_in_background(account.clone());
        }
        Ok(account.connection)
    }

    /// Deletes the connection with its key. Everything that used it continues on this computer.
    pub async fn delete_connection(&self, id: String) -> AppResult<()> {
        let _change = self.0.changes.lock().await;
        let account = self.0.desk.account(&id).ok_or_else(gone)?;
        if account.connection.builtin {
            let message = format!("{} belongs to LINGUA and cannot be deleted.", account.connection.name);
            return Err(AppError::new(ErrorCode::InvalidInput, message));
        }
        // Where nothing on this computer can take over, the session would go on with the deleted key.
        let status = self.0.engine.status();
        let in_use = [status.recognition, status.translation, status.speech];
        if in_use.into_iter().flatten().any(|service| service.connection_id == id) {
            let message = format!("{} is in use.", account.connection.name);
            return Err(AppError::new(ErrorCode::InvalidInput, message).with_hint("Stop the translation first."));
        }
        let mut settings = self.settings();
        release(&mut settings, &id);
        self.adopt(settings).await?;
        let (keys, deleted) = (self.0.keys.clone(), id.clone());
        self.with_store(move |store| {
            keys.delete(&deleted)?;
            store.delete_connection(&deleted)
        })
        .await?;
        self.0.desk.remove(&id);
        self.send_connections();
        Ok(())
    }

    /// Works also before the connection is saved. Without a new key, the stored one is used if it
    /// was entered for the same address.
    pub async fn test_connection(&self, input: ConnectionInput) -> AppResult<ConnectionTest> {
        let old = self.existing(&input)?;
        let account = checked(input, old.as_ref())?;
        permit(&self.settings(), &account.connection)?;
        let test = self.check(&account).await;
        // The result belongs to the stored connection only when exactly that was tested.
        if old.is_some_and(|old| same_access(&old, &account)) {
            self.remember_test(&account, &test).await;
        }
        Ok(test)
    }

    /// The models that the account can use for a job.
    pub async fn list_service_models(
        &self,
        connection_id: String,
        service: ServiceKind,
    ) -> AppResult<Vec<ModelOption>> {
        let account = self.0.desk.account(&connection_id).ok_or_else(gone)?;
        let connection = &account.connection;
        if connection.kind == ProviderKind::Local {
            let services = runtime::descriptor().services;
            return Ok(services.into_iter().find(|s| s.service == service).map(|s| s.models).unwrap_or_default());
        }
        permit(&self.settings(), connection)?;
        let config = self.0.desk.config(&account);
        provider(connection.kind)?.models(&config, service, &CancellationToken::new()).await
    }

    /// The stored connection that is being changed. A built-in one keeps its kind.
    fn existing(&self, input: &ConnectionInput) -> AppResult<Option<Account>> {
        let Some(id) = &input.id else {
            return match input.kind {
                ProviderKind::Local | ProviderKind::Windows => {
                    Err(AppError::new(ErrorCode::InvalidInput, "This provider is already there."))
                }
                _ => Ok(None),
            };
        };
        let account = self.0.desk.account(id).ok_or_else(gone)?;
        if account.connection.kind != input.kind {
            return Err(AppError::new(ErrorCode::InvalidInput, "The provider of a connection cannot be changed.")
                .with_hint("Add a new connection instead."));
        }
        Ok(Some(account))
    }

    /// Two accounts at the same provider need different names.
    fn free_name(&self, wanted: &str) -> String {
        let taken: Vec<String> = self.0.desk.connections().into_iter().map(|c| c.name.to_lowercase()).collect();
        let is_free = |name: &String| !taken.contains(&name.to_lowercase());
        let numbered = (2..).map(|n| format!("{wanted} {n}"));
        std::iter::once(wanted.to_owned()).chain(numbered).find(is_free).unwrap_or_else(|| wanted.into())
    }

    pub(crate) fn send_connections(&self) {
        self.0.outbox.event(AppEvent::Connections { connections: self.0.desk.connections() });
    }

    fn check_in_background(&self, account: Account) {
        if permit(&self.settings(), &account.connection).is_err() {
            return;
        }
        let app = self.clone();
        tokio::spawn(async move {
            let test = app.check(&account).await;
            app.remember_test(&account, &test).await;
        });
    }

    async fn check(&self, account: &Account) -> ConnectionTest {
        let started = Instant::now();
        let config = self.0.desk.config(account);
        let outcome = match account.connection.kind {
            ProviderKind::Local => self.count_models().await,
            kind => {
                let limit = Duration::from_millis(account.connection.timeout_ms.into()).min(TEST_LIMIT);
                match tokio::time::timeout(limit, ask(kind, &config)).await {
                    Ok(outcome) => outcome,
                    Err(_) => {
                        let message = format!("{} did not answer in time.", account.connection.name);
                        Err(AppError::new(ErrorCode::Timeout, message)
                            .with_hint("Check the address and the internet connection."))
                    }
                }
            }
        };
        let latency_ms = started.elapsed().as_millis() as u32;
        // A server refuses a request without a key like one with a wrong key.
        let is_about_key = |error: &AppError| matches!(error.code, ErrorCode::InvalidApiKey | ErrorCode::MissingApiKey);
        let outcome = outcome.map_err(|error| match config.require_key() {
            Err(missing) if is_about_key(&error) => missing.with_hint(
                "Enter the key of this provider. LINGUA never sends a key that was entered for another address.",
            ),
            _ => error,
        });
        match outcome {
            Ok(message) => ConnectionTest { ok: true, latency_ms, message, error: None },
            Err(error) => ConnectionTest { ok: false, latency_ms, message: error.message.clone(), error: Some(error) },
        }
    }

    async fn count_models(&self) -> AppResult<String> {
        let models = self.list_local_models().await?;
        Ok(match models.iter().filter(|m| m.installed).count() {
            0 => "No model is installed yet.".into(),
            1 => "1 model is installed.".into(),
            n => format!("{n} models are installed."),
        })
    }

    async fn remember_test(&self, tested: &Account, test: &ConnectionTest) {
        let _change = self.0.changes.lock().await;
        // The connection may have been changed or deleted while the test ran.
        let Some(mut account) = self.0.desk.account(&tested.connection.id).filter(|now| same_access(now, tested))
        else {
            return;
        };
        if account.connection.builtin {
            return;
        }
        let connection = &mut account.connection;
        connection.status = match &test.error {
            None => ConnectionStatus::Ready,
            Some(e) if e.code == ErrorCode::MissingApiKey => ConnectionStatus::NeedsSetup,
            Some(_) => ConnectionStatus::Failed,
        };
        // The windows show this until the next test, so it also has to say why.
        let message = test.error.as_ref().map_or_else(|| test.message.clone(), AppError::full_text);
        connection.status_message = Some(message.clone());
        connection.checked_at = Some(unix_ms());
        let (id, status) = (connection.id.clone(), connection.status);
        let checked_at = unix_ms();
        let stored =
            self.with_store(move |store| store.set_connection_status(&id, status, Some(&message), checked_at)).await;
        if let Err(error) = stored {
            tracing::warn!(code = ?error.code, "the result of a connection test could not be stored");
        }
        self.0.desk.put(account);
        self.send_connections();
    }
}

async fn ask(kind: ProviderKind, config: &ConnectionConfig) -> AppResult<String> {
    provider(kind)?.test(config, &CancellationToken::new()).await
}

fn gone() -> AppError {
    AppError::new(ErrorCode::NotFound, "This connection no longer exists.")
}

/// Changes the key together with what `save` stores. When that fails, the key store has the old key
/// again. Otherwise a key could stay under an id that nobody knows, or go to an address it is not for.
fn change_key(
    keys: &dyn KeyStore,
    id: &str,
    old: Option<&Secret>,
    new: Option<&Secret>,
    save: impl FnOnce() -> AppResult<()>,
) -> AppResult<()> {
    if old.map(Secret::expose) == new.map(Secret::expose) {
        return save();
    }
    let put = |key: Option<&Secret>| key.map_or_else(|| keys.delete(id), |key| keys.set(id, key));
    put(new)?;
    save().inspect_err(|_| {
        if let Err(error) = put(old) {
            tracing::warn!(code = ?error.code, "the change of a key could not be taken back");
        }
    })
}

/// True when both reach the same account of a provider.
fn same_account(a: &Account, b: &Account) -> bool {
    a.connection.endpoint == b.connection.endpoint
        && a.connection.region == b.connection.region
        && a.key.as_ref().map(Secret::expose) == b.key.as_ref().map(Secret::expose)
}

fn same_access(a: &Account, b: &Account) -> bool {
    a.connection.id == b.connection.id && a.connection.models == b.connection.models && same_account(a, b)
}

/// Scheme, host and port of an address. `None` without one, because then the provider decides who gets the key.
fn origin(endpoint: Option<&str>) -> Option<String> {
    Url::parse(endpoint?).ok().map(|url| url.origin().ascii_serialization())
}

/// Turns what the user entered into a connection, or explains what is wrong with it.
fn checked(input: ConnectionInput, old: Option<&Account>) -> AppResult<Account> {
    let descriptor = descriptor(input.kind)?;
    let text = |value: Option<String>| value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let mut endpoint = text(input.endpoint).filter(|_| descriptor.custom_endpoint);
    let origin = |endpoint: &Option<String>| origin(endpoint.as_deref().or(descriptor.default_endpoint.as_deref()));
    // The stored key belongs to the address for which it was entered. No other one gets it.
    let moved = old.is_some_and(|o| origin(&o.connection.endpoint) != origin(&endpoint));
    let (key, lost_key) = match input.api_key {
        Some(typed) => (text(Some(typed)).map(Secret::new), false),
        None if moved => (None, old.is_some_and(|o| o.key.is_some())),
        None => (old.and_then(|o| o.key.clone()), false),
    };

    if descriptor.custom_endpoint {
        endpoint = endpoint.map(|e| check_endpoint(&e, key.is_some())).transpose()?;
        if endpoint.is_none() && descriptor.default_endpoint.is_none() && !descriptor.needs_region {
            return Err(AppError::new(ErrorCode::InvalidInput, "Enter the address of the server.")
                .with_hint("For example http://localhost:11434/v1 for a server on this computer."));
        }
    }
    let region = text(input.region).filter(|_| descriptor.needs_region).map(|r| r.to_lowercase());
    // It becomes a part of the host name.
    if region.as_ref().is_some_and(|r| !r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ' ')) {
        return Err(AppError::new(ErrorCode::InvalidInput, "A region has only letters and digits.")
            .with_hint("For example westeurope. The page of your resource shows it."));
    }
    let name: String = input.name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST_NAME).collect();
    let needs_setup =
        (descriptor.needs_key && key.is_none()) || (descriptor.needs_region && region.is_none() && endpoint.is_none());
    let known = old.map(|o| &o.connection);
    let mut account = Account {
        connection: Connection {
            id: known.map_or_else(|| uuid::Uuid::now_v7().to_string(), |c| c.id.clone()),
            kind: input.kind,
            name: if name.is_empty() || known.is_some_and(|c| c.builtin) {
                known.map_or(descriptor.name, |c| c.name.clone())
            } else {
                name
            },
            endpoint,
            region,
            timeout_ms: input.timeout_ms.clamp(*TIMEOUT_MS.start(), *TIMEOUT_MS.end()),
            max_retries: input.max_retries.min(MOST_RETRIES),
            models: ServiceModels {
                recognition: text(input.models.recognition),
                translation: text(input.models.translation),
                speech: text(input.models.speech),
            },
            has_key: key.is_some(),
            builtin: known.is_some_and(|c| c.builtin),
            status: if needs_setup { ConnectionStatus::NeedsSetup } else { ConnectionStatus::Unknown },
            status_message: lost_key.then(|| {
                "The stored key was removed, because it belongs to another address. Enter the key for this one.".into()
            }),
            checked_at: None,
        },
        key,
    };
    // A new name or timeout says nothing about the last test.
    if let Some(old) = old
        && (same_access(old, &account) || old.connection.builtin)
    {
        account.connection.status = old.connection.status;
        account.connection.status_message.clone_from(&old.connection.status_message);
        account.connection.checked_at = old.connection.checked_at;
    }
    Ok(account)
}

fn check_endpoint(text: &str, has_key: bool) -> AppResult<String> {
    let invalid = |message: &str, hint: &str| AppError::new(ErrorCode::InvalidInput, message).with_hint(hint);
    let example = "It looks like https://api.example.com/v1 or http://localhost:11434/v1.";
    let url = Url::parse(text).map_err(|_| invalid("This is not a valid address.", example))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(invalid("The address must start with https:// or http://.", example));
    }
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        let hint = "Leave out names, passwords and everything after a question mark. The key has a field of its own.";
        return Err(invalid("The address contains more than an address.", hint));
    }
    if url.scheme() == "http" && has_key && !is_private(&url) {
        let hint = "Use an address that starts with https://. Without encryption, others could read the key.";
        return Err(invalid("LINGUA does not send a key without encryption.", hint));
    }
    Ok(text.trim_end_matches('/').to_owned())
}

/// This computer or the network at home.
fn is_private(url: &Url) -> bool {
    match host_ip(url) {
        Some(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Some(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        // A name without a dot is only known inside the own network.
        None => is_loopback(url) || url.host_str().is_some_and(|h| !h.contains('.') || h.ends_with(".local")),
    }
}

/// Takes a connection out of the settings.
fn release(settings: &mut Settings, id: &str) {
    for choice in [&mut settings.recognition.service, &mut settings.translation.service, &mut settings.dubbing.service]
    {
        if choice.connection_id == id {
            *choice = ServiceChoice::local();
        }
    }
    settings.dubbing.voices.retain(|_, voice| voice.connection_id != id);
}

/// Repairs settings that name a connection which does not exist, for example from an old copy of the database.
pub(crate) fn release_unknown(settings: &mut Settings, accounts: &[Account]) {
    let used = [&settings.recognition.service, &settings.translation.service, &settings.dubbing.service];
    let used =
        used.into_iter().map(|c| &c.connection_id).chain(settings.dubbing.voices.values().map(|v| &v.connection_id));
    let unknown: Vec<String> = used.filter(|id| !accounts.iter().any(|a| a.connection.id == **id)).cloned().collect();
    unknown.iter().for_each(|id| release(settings, id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestApp;
    use lingua_store::MemoryKeyStore;

    fn input(kind: ProviderKind, endpoint: Option<&str>, api_key: Option<&str>) -> ConnectionInput {
        ConnectionInput {
            id: None,
            kind,
            name: "Mine".into(),
            endpoint: endpoint.map(Into::into),
            region: None,
            timeout_ms: 5_000,
            max_retries: 0,
            models: ServiceModels::default(),
            api_key: api_key.map(Into::into),
        }
    }

    #[test]
    fn a_stored_key_stays_with_its_address() {
        use ProviderKind::{AzureSpeech, OpenAi, OpenAiCompatible};
        let groq = Some("https://api.groq.com/openai/v1");
        for (kind, before, after, stays) in [
            (OpenAiCompatible, groq, groq, true),
            (OpenAiCompatible, groq, Some("https://API.groq.com:443/v2"), true),
            (OpenAiCompatible, groq, Some("https://api.example.com/openai/v1"), false),
            (OpenAiCompatible, groq, Some("https://api.groq.com:8443/openai/v1"), false),
            (OpenAiCompatible, Some("http://nas.local/v1"), Some("https://nas.local/v1"), false),
            (OpenAi, None, Some("https://api.openai.com/v1"), true),
            (OpenAi, None, Some("https://eu.example.com/v1"), false),
            (OpenAi, Some("https://eu.example.com/v1"), None, false),
            // Only the region has changed, or nothing at all.
            (AzureSpeech, None, None, true),
            (AzureSpeech, None, Some("https://mine.cognitiveservices.azure.com"), false),
        ] {
            let old = checked(input(kind, before, Some("sk-mine")), None).unwrap();
            let new = checked(input(kind, after, None), Some(&old)).unwrap();
            assert_eq!((new.key.is_some(), new.connection.has_key), (stays, stays), "{before:?} to {after:?}");
            assert_eq!(new.connection.status_message.is_none(), stays, "{before:?} to {after:?}");
            // A key that was typed for the new address is always the right one.
            let typed = checked(input(kind, after, Some("sk-new")), Some(&old)).unwrap();
            assert_eq!(typed.key.unwrap().expose(), "sk-new");
        }
    }

    #[test]
    fn an_empty_key_takes_the_stored_one_away() {
        let kind = ProviderKind::OpenAiCompatible;
        let open = Some("http://ai.example.com/v1");
        let old = checked(input(kind, Some("https://ai.example.com/v1"), Some("sk-mine")), None).unwrap();
        assert!(checked(input(kind, open, Some("sk-mine")), Some(&old)).is_err());
        // Without a key there is nothing that others could read on the way.
        let new = checked(input(kind, open, Some("")), Some(&old)).unwrap();
        assert!(new.key.is_none() && !new.connection.has_key);
        assert_eq!(new.connection.status_message, None);
    }

    #[test]
    fn a_connection_that_cannot_be_stored_changes_no_key() {
        let keys = MemoryKeyStore::default();
        let refuse = || Err(AppError::internal("The disk is full."));
        let (first, second) = (Secret::new("first"), Secret::new("second"));
        let stored = || keys.get("a").unwrap().map(|key| key.expose().to_owned());

        assert!(change_key(&keys, "a", None, Some(&first), refuse).is_err());
        assert_eq!(stored(), None);
        change_key(&keys, "a", None, Some(&first), || Ok(())).unwrap();
        for new in [None, Some(&second)] {
            assert!(change_key(&keys, "a", Some(&first), new, refuse).is_err());
            assert_eq!(stored().as_deref(), Some("first"));
        }
        change_key(&keys, "a", Some(&first), None, || Ok(())).unwrap();
        assert_eq!(stored(), None);
    }

    /// The Credential Manager after somebody has changed a key in it.
    struct Unreadable;

    impl KeyStore for Unreadable {
        fn get(&self, _: &str) -> AppResult<Option<Secret>> {
            Err(AppError::new(ErrorCode::CredentialStore, "The stored API key cannot be read."))
        }
        fn set(&self, _: &str, _: &Secret) -> AppResult<()> {
            Ok(())
        }
        fn delete(&self, _: &str) -> AppResult<()> {
            Ok(())
        }
    }

    #[test]
    fn a_connection_whose_key_cannot_be_read_asks_for_it() {
        let store = Store::in_memory().unwrap();
        let saved = checked(input(ProviderKind::OpenAi, None, Some("sk-mine")), None).unwrap().connection;
        store.save_connection(&Connection { status: ConnectionStatus::Ready, ..saved.clone() }).unwrap();
        let (accounts, problem) = load(&store, &Unreadable).unwrap();
        let now = accounts.into_iter().find(|a| a.connection.id == saved.id).unwrap().connection;
        assert_eq!((now.has_key, now.status), (false, ConnectionStatus::NeedsSetup));
        assert_eq!(now.status_message, problem.map(|error| error.message));
    }

    #[tokio::test]
    async fn the_result_of_a_test_does_not_bring_a_deleted_connection_back() {
        let test = TestApp::open();
        let app = &test.app;
        let account = checked(input(ProviderKind::OpenAi, None, Some("sk-mine")), None).unwrap();
        app.0.store.save_connection(&account.connection).unwrap();
        app.0.desk.put(account.clone());

        let deletion = app.0.changes.lock().await;
        let remembering = tokio::spawn({
            let (app, account) = (app.clone(), account.clone());
            let test = ConnectionTest { ok: true, latency_ms: 1, message: "Connected.".into(), error: None };
            async move { app.remember_test(&account, &test).await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!remembering.is_finished(), "it must wait until the deletion is done");
        app.0.desk.remove(&account.connection.id);
        drop(deletion);
        remembering.await.unwrap();
        assert!(app.0.desk.account(&account.connection.id).is_none());
    }

    #[test]
    fn a_key_never_leaves_the_own_network_without_encryption() {
        for fine in [
            "https://api.example.com/v1",
            "http://localhost:11434/v1",
            "http://127.0.0.1:8000",
            "http://[::1]:8000",
            "http://192.168.1.20:8080/v1",
            "http://workstation:8080/v1",
            "http://nas.local/v1",
        ] {
            assert!(check_endpoint(fine, true).is_ok(), "{fine}");
        }
        for risky in ["http://api.example.com/v1", "http://8.8.8.8/v1"] {
            assert_eq!(check_endpoint(risky, true).unwrap_err().code, ErrorCode::InvalidInput, "{risky}");
            assert!(check_endpoint(risky, false).is_ok(), "{risky}");
        }
    }

    #[test]
    fn an_address_is_only_an_address() {
        for wrong in [
            "localhost:11434",
            "ftp://example.com",
            "https://user:secret@example.com/v1",
            "https://example.com/v1?key=secret",
            "https://example.com/#x",
            "nonsense",
        ] {
            let error = check_endpoint(wrong, false).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput, "{wrong}");
            assert!(!format!("{error:?}").contains("secret"), "{wrong}");
        }
        assert_eq!(check_endpoint("https://example.com/v1/", false).unwrap(), "https://example.com/v1");
    }
}
