//! Models on this computer: the list, downloads and deletion.

use crate::{App, blocking};
use lingua_engine::ports::Events;
use lingua_types::{
    AppError, AppEvent, AppResult, DownloadState, EngineState, ErrorCode, LOCAL_CONNECTION_ID, LocalModel,
    LocalModelKind, ServiceKind, ServiceState, SetupStatus,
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
            let installed = progress.state == DownloadState::Installed;
            app.0.outbox.event(AppEvent::Download { progress });
            if installed {
                // A running session can use the new model at once.
                app.0.engine.renew(LOCAL_CONNECTION_ID);
            }
        });
        self.0.desk.runtime.models().download(&ids, progress)
    }

    pub fn cancel_download(&self, id: &str) {
        self.0.desk.runtime.models().cancel(id);
    }

    /// Frees the disk space of a model, and returns the new list.
    pub async fn delete_model(&self, id: String) -> AppResult<Vec<LocalModel>> {
        let models = self.list_local_models().await?;
        let Some(model) = models.into_iter().find(|m| m.id == id) else {
            return Err(AppError::new(ErrorCode::NotFound, "LINGUA does not know this model."));
        };
        if self.is_in_use(&model) {
            return Err(AppError::new(ErrorCode::InvalidInput, format!("{} is in use.", model.name))
                .with_hint("Stop the translation first."));
        }
        self.stop_preview();
        self.0.desk.runtime.close(&id).await;
        let store = self.0.desk.runtime.models().clone();
        blocking(move || store.delete(&id).map(|()| store.list())).await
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
