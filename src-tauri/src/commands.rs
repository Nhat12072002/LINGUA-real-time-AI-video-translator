//! What the windows may ask for. `ARCHITECTURE.md` describes every command.
//!
//! A new command also needs its name in `build.rs` and in a file in `capabilities`.

use crate::explorer;
use crate::overlay::{self, MouseArea, Overlay};
use crate::shortcuts;
use crate::tray::{Tray, TrayTexts};
use lingua_app::App;
use lingua_types::{
    AppError, AppResult, AudioApp, AudioDevice, Bootstrap, Connection, ConnectionInput, ConnectionTest, EngineStatus,
    ErrorCode, ExportFormat, ExportOptions, GlossaryEntry, GlossaryInput, LocalModel, ModelOption, SegmentPatch,
    ServiceKind, Session, SessionDetail, SessionPage, SessionQuery, Settings, SettingsPatch, SetupStatus, SpeakerPatch,
    SpeakerProfile, TranscriptSegment, UsageStatistics, Voice, VoiceRef,
};
use serde::Deserialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Folder {
    Data,
    Models,
    Logs,
}

#[tauri::command]
pub async fn bootstrap(app: State<'_, App>, window: WebviewWindow) -> AppResult<Bootstrap> {
    let state = app.bootstrap();
    if window.label() != overlay::LABEL {
        app.catch_up();
    }
    Ok(state)
}

#[tauri::command]
pub async fn update_settings(
    app: State<'_, App>,
    window: WebviewWindow,
    handle: AppHandle,
    patch: SettingsPatch,
) -> AppResult<Settings> {
    if window.label() == overlay::LABEL {
        // The subtitle window changes the size of its text and nothing else.
        return app.update_settings(SettingsPatch { subtitles: patch.subtitles, ..Default::default() }).await;
    }
    if patch.shortcuts.is_none() {
        return app.update_settings(patch).await;
    }
    let wanted = app.check_settings(|settings| patch.clone().apply(settings))?.shortcuts;
    shortcuts::save(&handle, &wanted, app.update_settings(patch)).await
}

#[tauri::command]
pub async fn reset_settings(app: State<'_, App>, handle: AppHandle) -> AppResult<Settings> {
    let settings = app.reset_settings().await?;
    // Another program may use one of the default shortcuts. The user hears of it, but has the defaults all the same.
    shortcuts::start(&handle, &app);
    app.catch_up();
    Ok(settings)
}

#[tauri::command]
pub async fn setup_status(app: State<'_, App>) -> AppResult<SetupStatus> {
    Ok(app.setup_status().await)
}

#[tauri::command]
pub async fn list_audio_devices(app: State<'_, App>) -> AppResult<Vec<AudioDevice>> {
    app.list_audio_devices().await
}

#[tauri::command]
pub async fn list_audio_apps(app: State<'_, App>) -> AppResult<Vec<AudioApp>> {
    app.list_audio_apps().await
}

#[tauri::command]
pub async fn start_session(app: State<'_, App>) -> AppResult<EngineStatus> {
    app.start_session().await
}

#[tauri::command]
pub async fn stop_session(app: State<'_, App>) -> AppResult<EngineStatus> {
    Ok(app.stop_session().await)
}

#[tauri::command]
pub async fn save_connection(app: State<'_, App>, input: ConnectionInput) -> AppResult<Connection> {
    app.save_connection(input).await
}

#[tauri::command]
pub async fn delete_connection(app: State<'_, App>, id: String) -> AppResult<()> {
    app.delete_connection(id).await
}

#[tauri::command]
pub async fn test_connection(app: State<'_, App>, input: ConnectionInput) -> AppResult<ConnectionTest> {
    app.test_connection(input).await
}

#[tauri::command]
pub async fn list_service_models(
    app: State<'_, App>,
    connection_id: String,
    service: ServiceKind,
) -> AppResult<Vec<ModelOption>> {
    app.list_service_models(connection_id, service).await
}

#[tauri::command]
pub async fn list_local_models(app: State<'_, App>) -> AppResult<Vec<LocalModel>> {
    app.list_local_models().await
}

#[tauri::command]
pub async fn download_models(app: State<'_, App>, ids: Vec<String>) -> AppResult<()> {
    app.download_models(ids).await
}

#[tauri::command]
pub async fn cancel_download(app: State<'_, App>, id: String) -> AppResult<()> {
    app.cancel_download(&id);
    Ok(())
}

#[tauri::command]
pub async fn delete_model(app: State<'_, App>, id: String) -> AppResult<Vec<LocalModel>> {
    app.delete_model(id).await
}

#[tauri::command]
pub async fn list_voices(app: State<'_, App>, refresh: bool) -> AppResult<Vec<Voice>> {
    app.list_voices(refresh).await
}

#[tauri::command]
pub async fn set_favorite_voice(app: State<'_, App>, voice: VoiceRef, favorite: bool) -> AppResult<()> {
    app.set_favorite_voice(voice, favorite).await
}

#[tauri::command]
pub async fn preview_voice(
    app: State<'_, App>,
    voice: VoiceRef,
    language: String,
    text: Option<String>,
) -> AppResult<()> {
    app.preview_voice(voice, language, text).await
}

#[tauri::command]
pub async fn stop_preview(app: State<'_, App>) -> AppResult<()> {
    app.stop_preview();
    Ok(())
}

#[tauri::command]
pub async fn list_sessions(app: State<'_, App>, query: SessionQuery) -> AppResult<SessionPage> {
    app.list_sessions(query).await
}

#[tauri::command]
pub async fn get_session(app: State<'_, App>, id: String) -> AppResult<SessionDetail> {
    app.get_session(id).await
}

#[tauri::command]
pub async fn rename_session(app: State<'_, App>, id: String, title: String) -> AppResult<Session> {
    app.rename_session(id, title).await
}

#[tauri::command]
pub async fn delete_session(app: State<'_, App>, id: String) -> AppResult<()> {
    app.delete_session(id).await
}

#[tauri::command]
pub async fn delete_all_sessions(app: State<'_, App>) -> AppResult<()> {
    app.delete_all_sessions().await
}

#[tauri::command]
pub async fn update_segment(app: State<'_, App>, id: String, patch: SegmentPatch) -> AppResult<TranscriptSegment> {
    app.update_segment(id, patch).await
}

#[tauri::command]
pub async fn retranslate_segment(app: State<'_, App>, id: String) -> AppResult<TranscriptSegment> {
    app.retranslate_segment(id).await
}

#[tauri::command]
pub async fn speak_segment(app: State<'_, App>, id: String, regenerate: bool) -> AppResult<()> {
    app.speak_segment(id, regenerate).await
}

#[tauri::command]
pub async fn update_speaker(app: State<'_, App>, id: String, patch: SpeakerPatch) -> AppResult<SpeakerProfile> {
    app.update_speaker(id, patch).await
}

#[tauri::command]
pub async fn add_speaker(app: State<'_, App>, session_id: String, name: String) -> AppResult<SpeakerProfile> {
    app.add_speaker(session_id, name).await
}

#[tauri::command]
pub async fn render_export(app: State<'_, App>, session_id: String, options: ExportOptions) -> AppResult<String> {
    app.render_export(session_id, options).await
}

/// Asks where to save the file. `kind` names its format in the window that asks, and `title` the session in the file
/// name. Returns the path, or nothing when the user has changed their mind.
#[tauri::command]
pub async fn export_session(
    app: State<'_, App>,
    window: WebviewWindow,
    session_id: String,
    options: ExportOptions,
    kind: String,
    title: String,
) -> AppResult<Option<String>> {
    let name = app.export_name(session_id.clone(), &title, &options).await?;
    let extension = match options.format {
        ExportFormat::Srt => "srt",
        ExportFormat::Vtt => "vtt",
        ExportFormat::Txt => "txt",
    };
    let mut dialog = window.dialog().file().set_parent(&window).set_file_name(name).add_filter(kind, &[extension]);
    if let Ok(documents) = window.path().document_dir() {
        dialog = dialog.set_directory(documents);
    }
    let (sender, answer) = tokio::sync::oneshot::channel();
    dialog.save_file(|file| drop(sender.send(file)));
    let Some(file) = answer.await.ok().flatten() else { return Ok(None) };
    let file = file.into_path().map_err(|_| {
        AppError::new(ErrorCode::InvalidInput, "LINGUA cannot save files there.").with_hint("Choose a normal folder.")
    })?;
    app.write_export(session_id, options, file.clone()).await?;
    Ok(Some(file.display().to_string()))
}

#[tauri::command]
pub async fn statistics(app: State<'_, App>) -> AppResult<UsageStatistics> {
    app.statistics().await
}

#[tauri::command]
pub async fn list_glossary(app: State<'_, App>) -> AppResult<Vec<GlossaryEntry>> {
    app.list_glossary().await
}

#[tauri::command]
pub async fn save_glossary_entry(app: State<'_, App>, input: GlossaryInput) -> AppResult<GlossaryEntry> {
    app.save_glossary_entry(input).await
}

#[tauri::command]
pub async fn delete_glossary_entry(app: State<'_, App>, id: String) -> AppResult<()> {
    app.delete_glossary_entry(id).await
}

#[tauri::command]
pub fn pause_shortcuts(handle: AppHandle, paused: bool) {
    shortcuts::pause(&handle, paused);
}

#[tauri::command]
pub async fn reset_overlay_position(app: State<'_, App>, overlay: State<'_, Overlay>) -> AppResult<()> {
    app.change_settings(|settings| overlay::forget_place(&mut settings.overlay)).await?;
    // Without a stored place the settings are the same as before, and nobody would tell the window.
    overlay.bring_back();
    Ok(())
}

#[tauri::command]
pub async fn set_overlay_locked(app: State<'_, App>, locked: bool) -> AppResult<()> {
    app.change_settings(|settings| settings.overlay.locked = locked).await.map(drop)
}

/// Without a session the subtitle window is only there to be arranged. Hiding it then must not
/// switch the subtitles of the next session off.
#[tauri::command]
pub async fn hide_overlay(app: State<'_, App>, overlay: State<'_, Overlay>) -> AppResult<()> {
    if !overlay::is_session(app.status().state) {
        overlay.dismiss();
        return Ok(());
    }
    app.change_settings(|settings| settings.overlay.visible = false).await.map(drop)
}

/// Tells whether the page says that the subtitles are hidden. As long as it does, their shortcut brings them back.
#[tauri::command]
pub fn set_overlay_goodbye(overlay: State<'_, Overlay>, goodbye: bool) {
    overlay.set_goodbye(goodbye);
}

/// Tells where the page needs the mouse. Everywhere else it reaches the video below.
#[tauri::command]
pub async fn set_overlay_mouse_area(overlay: State<'_, Overlay>, area: Option<MouseArea>) -> AppResult<()> {
    overlay.set_mouse_area(area);
    Ok(())
}

/// The page translates LINGUA. The menu beside the clock is the only part that it does not draw itself.
#[tauri::command]
pub fn set_tray_texts(app: State<'_, App>, tray: State<'_, Tray>, texts: TrayTexts) -> AppResult<()> {
    tray.rename(texts, app.status().state).map_err(|error| {
        tracing::warn!(%error, "the menu beside the clock could not be translated");
        AppError::internal("Windows could not change the menu beside the clock.")
    })
}

#[tauri::command]
pub async fn open_folder(app: State<'_, App>, handle: AppHandle, folder: Folder) -> AppResult<()> {
    let paths = app.paths();
    let path = match folder {
        Folder::Data => paths.data.clone(),
        Folder::Models => paths.models(),
        Folder::Logs => paths.logs(),
    };
    // Before the first download there is no folder for models.
    let _ = tokio::fs::create_dir_all(&path).await;
    handle.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|error| {
        tracing::warn!(%error, "a folder could not be opened");
        AppError::internal("Windows could not open the folder.")
    })
}

#[tauri::command]
pub async fn open_url(app: State<'_, App>, handle: AppHandle, url: String) -> AppResult<()> {
    if !app.is_known_page(&url) {
        return Err(AppError::new(ErrorCode::InvalidInput, "LINGUA does not open this address."));
    }
    let address = url.clone();
    match tauri::async_runtime::spawn_blocking(move || explorer::open(&address)).await {
        Ok(Ok(())) => return Ok(()),
        problem => tracing::warn!(?problem, "Explorer did not open a page, so LINGUA opens it"),
    }
    handle.opener().open_url(url, None::<&str>).map_err(|error| {
        tracing::warn!(%error, "a page could not be opened");
        AppError::internal("Windows could not open this address.")
    })
}
