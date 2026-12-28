//! Models on this computer: the list, downloads and deletion.

use crate::{App, blocking};
use lingua_engine::Renewal;
use lingua_engine::ports::Events;
use lingua_local::{catalog, speech};
use lingua_types::{
    AppError, AppEvent, AppResult, DownloadState, EngineState, ErrorCode, LOCAL_CONNECTION_ID, LocalModel,
    LocalModelKind, ServiceKind, ServiceState, Settings, SetupStatus,
};
use std::sync::Arc;

impl App {
    /// Whether every job could be done right now, and what is missing.
    pub async fn setup_status(&self) -> SetupStatus {
        let settings = self.settings();
        let state = async |job| -> ServiceState { self.0.desk.state(&settings, job).await };
        SetupStatus {
            recognition: state(ServiceKind::Recognition).await,
            translation: state(ServiceKind::Translation).await,
            speech: state(ServiceKind::Speech).await,
        }
    }

    pub async fn list_local_models(&self) -> AppResult<Vec<LocalModel>> {
        let models = self.0.desk.runtime.models().clone();
        blocking(move || Ok(models.list())).await
    }

    /// Returns at once. The progress arrives as events.
    pub async fn download_models(&self, ids: Vec<String>) -> AppResult<()> {
        let app = self.clone();
        let progress = Arc::new(move |progress: lingua_types::DownloadProgress| {
            let installed = (progress.state == DownloadState::Installed).then(|| catalog::find(&progress.model_id));
            app.0.outbox.event(AppEvent::Download { progress });
            if let Some(model) = installed.flatten() {
                // A running session can use the new model at once.
                app.0.engine.renew(Renewal::Model(model.kind));
            }
        });
        self.0.desk.runtime.models().download(&ids, progress)
    }

    pub fn cancel_download(&self, id: &str) {
        self.0.desk.runtime.models().cancel(id);
    }

    /// Frees the disk space of a model, and returns the new list. A chosen model has to be installed,
    /// so without it LINGUA chooses again from what is left.
    pub async fn delete_model(&self, id: String) -> AppResult<Vec<LocalModel>> {
        let models = self.list_local_models().await?;
        let Some(model) = models.into_iter().find(|m| m.id == id) else {
            return Err(AppError::new(ErrorCode::NotFound, "LINGUA does not know this model."));
        };
        // What an interrupted download has left can always go, and nobody works with it.
        if model.installed {
            if self.is_in_use(&model) {
                return Err(AppError::new(ErrorCode::InvalidInput, format!("{} is in use.", model.name))
                    .with_hint("Stop the translation first."));
            }
            self.stop_preview();
            self.0.desk.runtime.close(&id).await;
        }
        let translates = |settings: &Settings| self.0.desk.obstacle(settings, ServiceKind::Translation).is_none();
        let translated = translates(&self.settings());
        let (store, deleted) = (self.0.desk.runtime.models().clone(), id.clone());
        let left = blocking(move || store.delete(&deleted).map(|()| store.list())).await?;
        // Not earlier, because a model whose files are in use stays.
        self.forget_model(&id).await?;
        self.change_settings(|settings| {
            // The quick translation needs a pack for the chosen languages.
            let was_last_pack = translated && !translates(settings);
            let (recognition, translation) = (&mut settings.recognition.service, &mut settings.translation.service);
            for (choice, is_lost) in [(recognition, false), (translation, was_last_pack)] {
                let is_here = choice.connection_id == LOCAL_CONNECTION_ID;
                if is_here && (is_lost || choice.model.as_deref() == Some(id.as_str())) {
                    choice.model = None;
                }
            }
        })
        .await?;
        Ok(left)
    }

    /// Takes the model out of the local connection, and out of the voices that were chosen for a language.
    async fn forget_model(&self, id: &str) -> AppResult<()> {
        let _change = self.0.changes.lock().await;
        if let Some(mut account) = self.0.desk.account(LOCAL_CONNECTION_ID) {
            let models = &mut account.connection.models;
            let before = models.clone();
            for model in [&mut models.recognition, &mut models.translation, &mut models.speech] {
                model.take_if(|model| model == id);
            }
            if *models != before {
                let connection = account.connection.clone();
                self.with_store(move |store| store.save_connection(&connection)).await?;
                self.0.desk.put(account);
                self.send_connections();
            }
        }
        let mut settings = self.settings();
        let is_of_model = |voice_id: &str| speech::Model::of_voice(voice_id).is_some_and(|model| model.id == id);
        let voices = &mut settings.dubbing.voices;
        voices.retain(|_, voice| voice.connection_id != LOCAL_CONNECTION_ID || !is_of_model(&voice.voice_id));
        self.adopt(settings).await.map(drop)
    }

    fn is_in_use(&self, model: &LocalModel) -> bool {
        let status = self.0.engine.status();
        if matches!(status.state, EngineState::Idle | EngineState::Failed) {
            return false;
        }
        let service = match model.kind {
            LocalModelKind::Recognition | LocalModelKind::InstantText => status.recognition,
            LocalModelKind::Translation | LocalModelKind::QuickTranslation => status.translation,
            LocalModelKind::Voice => status.speech,
            LocalModelKind::SpeakerIdentification => return true,
        };
        // Before a session has told what it uses, everything may be in use.
        status.state == EngineState::Starting || service.is_some_and(|s| s.connection_id == LOCAL_CONNECTION_ID)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestApp;
    use lingua_local::catalog::CATALOG;
    use std::fs::{self, File};

    /// Files with the right names and sizes count as an installed model.
    fn install(app: &App, id: &str) {
        let entry = CATALOG.iter().find(|e| e.id == id).unwrap();
        let folder = app.paths().models().join(id);
        fs::create_dir_all(&folder).unwrap();
        let mut files = vec![];
        for file in entry.files {
            File::create(folder.join(file.path)).unwrap().set_len(file.size).unwrap();
            files.push(format!(r#"{{"path":"{}","size":{},"sha256":"{}"}}"#, file.path, file.size, file.sha256));
        }
        let manifest = format!(r#"{{"revision":"{}","files":[{}]}}"#, entry.revision, files.join(","));
        fs::write(folder.join("model.json"), manifest).unwrap();
    }

    #[tokio::test]
    async fn without_the_chosen_model_lingua_chooses_again() {
        let test = TestApp::open();
        let app = &test.app;
        install(app, "quick-vi");
        app.change_settings(|settings| {
            settings.recognition.source_language = Some("en".into());
            settings.recognition.service.model = Some("whisper-small".into());
            settings.translation.target_language = "vi".into();
            settings.translation.service.model = Some("quick".into());
        })
        .await
        .unwrap();
        for (deleted, recognition, translation) in [
            ("quick-fr", Some("whisper-small"), Some("quick")),
            ("whisper-small", None, Some("quick")),
            ("quick-vi", None, None),
        ] {
            app.delete_model(deleted.into()).await.unwrap();
            let settings = app.settings();
            let chosen = (settings.recognition.service.model, settings.translation.service.model);
            assert_eq!((chosen.0.as_deref(), chosen.1.as_deref()), (recognition, translation), "without {deleted}");
        }
    }
}
