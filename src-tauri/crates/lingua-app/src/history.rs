//! Sessions of the past and corrections of their lines.

use crate::App;
use crate::journal::{from_memory, unix_ms};
use lingua_engine::context::{Conversation, matching_glossary};
use lingua_engine::ports::Services;
use lingua_providers::TranslationRequest;
use lingua_store::export;
use lingua_types::{
    AppError, AppResult, EngineState, ErrorCode, ExportOptions, GlossaryEntry, GlossaryInput, SegmentPatch, Session,
    SessionDetail, SessionPage, SessionQuery, Settings, SpeakerPatch, SpeakerProfile, TranscriptSegment,
    UsageStatistics,
};
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

impl App {
    pub async fn list_sessions(&self, query: SessionQuery) -> AppResult<SessionPage> {
        self.0.journal.flush().await;
        self.with_store(move |store| store.sessions(&query)).await
    }

    /// Also finds the last session when no history is kept, as long as LINGUA is open.
    pub async fn get_session(&self, id: String) -> AppResult<SessionDetail> {
        self.0.journal.flush().await;
        let wanted = id.clone();
        match self.with_store(move |store| store.session(&wanted)).await {
            Err(error) if error.code == ErrorCode::NotFound => {
                let latest = self.0.journal.latest().filter(|s| s.id == id).ok_or(error)?;
                Ok(from_memory(latest, self.0.engine.segments(), self.0.engine.speakers()))
            }
            answer => answer,
        }
    }

    pub async fn rename_session(&self, id: String, title: String) -> AppResult<Session> {
        self.0.journal.flush().await;
        self.with_store(move |store| store.rename_session(&id, &title)).await
    }

    pub async fn delete_session(&self, id: String) -> AppResult<()> {
        if self.is_running(Some(&id)) {
            return Err(still_running());
        }
        self.0.journal.forget(Some(&id)).await;
        self.0.engine.forget(Some(&id));
        self.with_store(move |store| store.delete_session(&id)).await
    }

    pub async fn delete_all_sessions(&self) -> AppResult<()> {
        if self.is_running(None) {
            return Err(still_running());
        }
        self.0.journal.forget(None).await;
        self.0.engine.forget(None);
        self.with_store(|store| store.delete_all_sessions()).await
    }

    fn is_running(&self, id: Option<&str>) -> bool {
        let status = self.0.engine.status();
        !matches!(status.state, EngineState::Idle | EngineState::Failed)
            && id.is_none_or(|id| status.session_id.as_deref() == Some(id))
    }

    pub async fn statistics(&self) -> AppResult<UsageStatistics> {
        self.0.journal.flush().await;
        self.with_store(|store| store.statistics(unix_ms())).await
    }

    pub async fn render_export(&self, session_id: String, options: ExportOptions) -> AppResult<String> {
        Ok(export::render(&self.get_session(session_id).await?, &options))
    }

    /// A good name for the file of an export. The title comes from the page, which has it in the language of LINGUA.
    pub async fn export_name(&self, session_id: String, title: &str, options: &ExportOptions) -> AppResult<String> {
        Ok(export::file_name(title, self.get_session(session_id).await?.session.started_at, options.format))
    }

    /// Writes an export to the place the user has chosen.
    pub async fn write_export(&self, session_id: String, options: ExportOptions, file: PathBuf) -> AppResult<()> {
        let text = self.render_export(session_id, options).await?;
        crate::blocking(move || {
            std::fs::write(&file, text).map_err(|error| {
                tracing::warn!(kind = ?error.kind(), "an export could not be written");
                AppError::new(ErrorCode::InvalidInput, "The file could not be saved.").with_hint(
                    "Check that the folder exists, that it is not read-only and that no program uses the file.",
                )
            })
        })
        .await
    }

    /// A line of the current session or of the history.
    pub(crate) async fn line(&self, id: &str) -> AppResult<TranscriptSegment> {
        if let Some(line) = self.0.engine.segment(id) {
            return Ok(line);
        }
        self.0.journal.flush().await;
        let id = id.to_owned();
        self.with_store(move |store| store.segment(&id)).await
    }

    pub(crate) async fn speaker_profile(&self, id: &str) -> AppResult<SpeakerProfile> {
        if let Some(speaker) = self.0.engine.speakers().into_iter().find(|s| s.id == id) {
            return Ok(speaker);
        }
        self.0.journal.flush().await;
        let id = id.to_owned();
        self.with_store(move |store| store.speaker(&id)).await
    }

    /// Corrects a line. The current session reports the change itself.
    pub async fn update_segment(&self, id: String, patch: SegmentPatch) -> AppResult<TranscriptSegment> {
        let patch = SegmentPatch {
            original_text: patch.original_text.map(|t| t.trim().to_owned()),
            translated_text: patch.translated_text.map(|t| t.trim().to_owned()),
            ..patch
        };
        if patch.original_text.as_deref() == Some("") {
            return Err(AppError::new(ErrorCode::InvalidInput, "The original text cannot be empty."));
        }
        let line = self.line(&id).await?;
        if let Some(speaker) = &patch.speaker_id
            && self.speaker_profile(speaker).await?.session_id != line.session_id
        {
            return Err(AppError::new(ErrorCode::InvalidInput, "This speaker belongs to another session."));
        }
        if let Some(line) = self.0.engine.edit(&id, &patch) {
            return Ok(line);
        }
        self.change_stored(id, move |line| patch.apply(line)).await
    }

    async fn change_stored(
        &self,
        id: String,
        edit: impl FnOnce(&mut TranscriptSegment) + Send + 'static,
    ) -> AppResult<TranscriptSegment> {
        self.0.journal.flush().await;
        let (before, line) = self
            .with_store(move |store| {
                let mut before = None;
                let line = store.change_segment(&id, |line| {
                    before = Some(line.clone());
                    edit(line);
                })?;
                Ok((before, line))
            })
            .await?;
        if let Some(before) = before {
            self.0.engine.recordings().line_changed(&before, &line);
        }
        Ok(line)
    }

    /// Translates a line again. In a running session the result arrives as an event.
    pub async fn retranslate_segment(&self, id: String) -> AppResult<TranscriptSegment> {
        if let Some(line) = self.0.engine.retranslate(&id) {
            return Ok(line);
        }
        let asked = self.line(&id).await?;
        let translation = self.translate_again(&asked).await?;
        if let Some(line) = self.0.engine.set_translation(&asked, &translation) {
            return Ok(line);
        }
        self.change_stored(id, move |line| {
            line.accept_translation(&asked, &translation);
        })
        .await
    }

    /// Uses the lines before this one as context, like in a running session.
    async fn translate_again(&self, line: &TranscriptSegment) -> AppResult<String> {
        let online = self.online();
        let mut settings: Settings = self.settings();
        settings.translation.target_language.clone_from(&line.target_language);
        settings.recognition.source_language.clone_from(&line.source_language);
        let service = self.0.desk.translator(&settings)?;
        let cancel = if service.info.is_local { CancellationToken::new() } else { online };

        let detail = self.get_session(line.session_id.clone()).await?;
        let name = |id: Option<&String>| {
            let speaker = detail.speakers.iter().find(|s| Some(&s.id) == id)?;
            Some(speaker.name.clone().unwrap_or_else(|| format!("Speaker {}", speaker.number)))
        };
        let mut conversation = Conversation::default();
        for before in detail.segments.iter().filter(|l| l.sequence < line.sequence) {
            conversation.add(before.sequence, before.end_ms, name(before.speaker_id.as_ref()), &before.original_text);
            if let Some(text) =
                before.translated_text.as_ref().filter(|_| before.target_language == line.target_language)
            {
                conversation.set_translation(before.sequence, text);
            }
        }
        let glossary = if settings.translation.use_glossary {
            let entries = self.list_glossary().await?;
            matching_glossary(&entries, &line.original_text, line.source_language.as_deref(), &line.target_language)
        } else {
            vec![]
        };
        let count = settings.recognition.latency_mode.context_lines(settings.translation.context_lines);
        let request = TranslationRequest {
            text: line.original_text.clone(),
            source_language: line.source_language.clone(),
            target_language: line.target_language.clone(),
            style: settings.translation.style,
            speaker: name(line.speaker_id.as_ref()),
            context: conversation.before(line.sequence, line.start_ms, count),
            glossary,
        };
        let work = async {
            service.worker.prepare().await?;
            service.worker.translate(&request, &cancel).await
        };
        let translation = work.await;
        self.0.engine.free_memory();
        Some(translation?.trim().to_owned())
            .filter(|t| !t.is_empty())
            .ok_or_else(|| AppError::new(ErrorCode::InvalidResponse, "The provider returned an empty translation."))
    }

    pub async fn update_speaker(&self, id: String, patch: SpeakerPatch) -> AppResult<SpeakerProfile> {
        if let Some(speaker) = self.0.engine.edit_speaker(&id, &patch) {
            return Ok(speaker);
        }
        self.0.journal.flush().await;
        let (speaker, outdated) = self
            .with_store(move |store| {
                let mut speaker = store.speaker(&id)?;
                let voice = speaker.voice.clone();
                patch.apply(&mut speaker);
                store.save_speaker(&speaker)?;
                let lines = if speaker.voice == voice { vec![] } else { store.session(&speaker.session_id)?.segments };
                Ok((speaker, lines))
            })
            .await?;
        for line in outdated.iter().filter(|l| l.speaker_id.as_ref() == Some(&speaker.id)) {
            self.0.engine.recordings().forget(&line.id);
        }
        Ok(speaker)
    }

    /// Adds a speaker that LINGUA has not noticed.
    pub async fn add_speaker(&self, session_id: String, name: String) -> AppResult<SpeakerProfile> {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidInput, "Enter a name for the speaker."));
        }
        if let Some(speaker) = self.0.engine.add_speaker(&session_id, name.clone()) {
            return Ok(speaker);
        }
        self.0.journal.flush().await;
        self.with_store(move |store| {
            let known = store.session(&session_id)?.speakers;
            let speaker = SpeakerProfile {
                id: uuid::Uuid::now_v7().to_string(),
                session_id,
                number: known.iter().map(|s| s.number).max().unwrap_or(0) + 1,
                name: Some(name),
                voice_type: lingua_types::Gender::Unknown,
                voice: None,
                voice_locked: false,
                speech_ms: 0,
            };
            store.save_speaker(&speaker).map(|()| speaker)
        })
        .await
    }

    pub async fn list_glossary(&self) -> AppResult<Vec<GlossaryEntry>> {
        self.with_store(|store| store.glossary()).await
    }

    pub async fn save_glossary_entry(&self, input: GlossaryInput) -> AppResult<GlossaryEntry> {
        let entry = self.with_store(move |store| store.save_glossary_entry(input)).await?;
        self.0.engine.set_glossary(self.list_glossary().await?);
        Ok(entry)
    }

    pub async fn delete_glossary_entry(&self, id: String) -> AppResult<()> {
        self.with_store(move |store| store.delete_glossary_entry(&id)).await?;
        self.0.engine.set_glossary(self.list_glossary().await?);
        Ok(())
    }
}

fn still_running() -> AppError {
    AppError::new(ErrorCode::InvalidInput, "This session is still running.").with_hint("Stop the translation first.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestApp, line, session, speaker};
    use lingua_types::{ConnectionInput, ProviderKind, ServiceChoice, ServiceModels, TranslationStatus};
    use tokio::runtime::Handle;
    use wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::method};

    const ANSWER: &str =
        r#"{"choices":[{"message":{"role":"assistant","content":"Tàu đến muộn."},"finish_reason":"stop"}]}"#;

    /// Translates a stored line again. The user changes it while the translator works.
    async fn translated_again_during(patch: SegmentPatch) -> TranscriptSegment {
        let (test, server) = (TestApp::open(), MockServer::start().await);
        let (app, store) = (&test.app, &test.app.0.store);
        let connection = ConnectionInput {
            id: None,
            kind: ProviderKind::OpenAiCompatible,
            name: "My server".into(),
            endpoint: Some(server.uri()),
            region: None,
            timeout_ms: 5_000,
            max_retries: 0,
            models: ServiceModels::default(),
            api_key: None,
        };
        let connection_id = app.save_connection(connection).await.unwrap().id;
        let service = ServiceChoice { connection_id, model: Some("llama".into()) };
        app.change_settings(|s| s.translation.service = service).await.unwrap();

        let line = TranscriptSegment { translated_text: Some("Old".into()), ..line("s", 1, "The ship is late.") };
        store.save_session(&session("s")).unwrap();
        store.save_speaker(&speaker("s", "Lan")).unwrap();
        store.save_segment(&line).unwrap();
        let (user, runtime, id) = (app.clone(), Handle::current(), line.id.clone());
        let translator = move |_: &Request| {
            let change = || runtime.block_on(user.update_segment(id.clone(), patch.clone())).unwrap();
            std::thread::scope(|threads| threads.spawn(change).join().unwrap());
            ResponseTemplate::new(200).set_body_raw(ANSWER, "application/json")
        };
        Mock::given(method("POST")).respond_with(translator).mount(&server).await;

        let shown = app.retranslate_segment(line.id).await.unwrap();
        assert_eq!(store.segment(&shown.id).unwrap(), shown);
        shown
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_translator_does_not_replace_what_the_user_writes_meanwhile() {
        let text = |text: &str| Some(text.to_owned());
        let line = translated_again_during(SegmentPatch { speaker_id: text("s/speaker"), ..Default::default() }).await;
        assert_eq!((line.translated_text, line.speaker_id), (text("Tàu đến muộn."), text("s/speaker")));

        let line = translated_again_during(SegmentPatch { original_text: text("No."), ..Default::default() }).await;
        assert_eq!((line.original_text.as_str(), line.translated_text), ("No.", text("Old")));

        let line = translated_again_during(SegmentPatch { translated_text: text("Mine"), ..Default::default() }).await;
        assert_eq!((line.translated_text, line.translation_status), (text("Mine"), TranslationStatus::Edited));
    }
}
