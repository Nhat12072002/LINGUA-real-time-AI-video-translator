//! The cloud providers that LINGUA knows.

use crate::Provider;
use crate::azure::AzureSpeech;
use crate::deepl::DeepL;
use crate::elevenlabs::ElevenLabs;
use crate::google::GoogleCloud;
use crate::openai::{OpenAi, OpenAiCompatible};
use lingua_types::ProviderKind;

/// In the order of the setup screens.
static PROVIDERS: [&dyn Provider; 6] = [&OpenAi, &DeepL, &GoogleCloud, &ElevenLabs, &AzureSpeech, &OpenAiCompatible];

pub fn providers() -> &'static [&'static dyn Provider] {
    &PROVIDERS
}

/// `None` for the providers that belong to this computer.
pub fn find(kind: ProviderKind) -> Option<&'static dyn Provider> {
    PROVIDERS.iter().copied().find(|p| p.descriptor().kind == kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::shared_client;
    use crate::{ConnectionConfig, TranslationRequest};
    use lingua_types::{
        Connection, ConnectionStatus, ErrorCode, Secret, ServiceKind, ServiceModels, TranslationStyle, find_language,
    };
    use std::collections::HashSet;
    use tokio_util::sync::CancellationToken;

    fn config(kind: ProviderKind, key: Option<&str>) -> ConnectionConfig {
        ConnectionConfig {
            connection: Connection {
                id: "c".into(),
                kind,
                name: "My account".into(),
                endpoint: (kind == ProviderKind::OpenAiCompatible).then(|| "http://127.0.0.1:9/v1".into()),
                region: Some("westeurope".into()),
                timeout_ms: 1_000,
                max_retries: 0,
                models: ServiceModels {
                    recognition: Some("scribe_v3".into()),
                    translation: Some("nmt".into()),
                    speech: Some("eleven_flash_v2_5".into()),
                },
                has_key: key.is_some(),
                builtin: false,
                status: ConnectionStatus::Unknown,
                status_message: None,
                checked_at: None,
            },
            key: key.map(Secret::new),
            client: shared_client().unwrap(),
        }
    }

    #[test]
    fn every_description_is_complete() {
        let mut kinds = HashSet::new();
        for provider in providers() {
            let d = provider.descriptor();
            assert!(kinds.insert(d.kind), "{} is listed twice", d.name);
            assert_eq!(find(d.kind).unwrap().descriptor(), d);
            assert!(!d.is_local && !d.privacy_note.is_empty() && !d.summary.is_empty(), "{}", d.name);
            assert!(d.key_url.as_ref().is_none_or(|url| url.starts_with("https://")), "{}", d.name);
            assert!(d.needs_key || d.custom_endpoint, "{} has nothing to set up", d.name);
            for service in &d.services {
                let unknown: Vec<_> = service.languages.iter().filter(|l| find_language(l).is_none()).collect();
                assert!(unknown.is_empty(), "{}: {unknown:?}", d.name);
                let ids: Vec<_> = service.models.iter().map(|m| m.id.as_str()).collect();
                let default = service.default_model.as_deref();
                assert!(default.is_none_or(|id| ids.contains(&id)), "{}: {default:?} is not in {ids:?}", d.name);
            }
        }
        assert!(find(ProviderKind::Local).is_none() && find(ProviderKind::Windows).is_none());
    }

    #[test]
    fn a_provider_does_exactly_what_it_describes() {
        for provider in providers() {
            let d = provider.descriptor();
            let config = config(d.kind, Some("key"));
            for (service, error) in [
                (ServiceKind::Recognition, provider.recognizer(&config, None).err()),
                (ServiceKind::Translation, provider.translator(&config, None).err()),
                (ServiceKind::Speech, provider.synthesizer(&config, None).err()),
            ] {
                let described = d.services.iter().any(|s| s.service == service);
                let expected = (!described).then_some(ErrorCode::UnsupportedFeature);
                assert_eq!(error.map(|e| e.code), expected, "{} {service:?}", d.name);
            }
        }
    }

    #[tokio::test]
    async fn a_missing_key_is_noticed_before_anything_is_sent() {
        for provider in providers() {
            let d = provider.descriptor();
            let config = config(d.kind, None);
            if !d.needs_key {
                continue;
            }
            let error = provider.test(&config, &CancellationToken::new()).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::MissingApiKey, "{}", d.name);
        }
    }

    #[tokio::test]
    async fn an_unreachable_server_is_reported_as_offline() {
        let config = config(ProviderKind::OpenAiCompatible, None);
        let translator = find(ProviderKind::OpenAiCompatible).unwrap().translator(&config, None).unwrap();
        let request = TranslationRequest {
            text: "Hello.".into(),
            source_language: None,
            target_language: "vi".into(),
            style: TranslationStyle::Natural,
            speaker: None,
            context: vec![],
            glossary: vec![],
        };
        let error = translator.translate(&request, &CancellationToken::new()).await.unwrap_err();
        // Windows needs about two seconds to report a closed port, so the timeout can come first.
        assert!(matches!(error.code, ErrorCode::Offline | ErrorCode::Timeout), "{error:?}");
    }
}
