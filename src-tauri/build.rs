/// Every command of `src/commands.rs`. The files in `capabilities` say which window may call it.
const COMMANDS: &[&str] = &[
    "bootstrap",
    "update_settings",
    "reset_settings",
    "setup_status",
    "list_audio_devices",
    "list_audio_apps",
    "start_session",
    "stop_session",
    "save_connection",
    "delete_connection",
    "test_connection",
    "list_service_models",
    "list_local_models",
    "download_models",
    "cancel_download",
    "delete_model",
    "list_voices",
    "set_favorite_voice",
    "preview_voice",
    "stop_preview",
    "list_sessions",
    "get_session",
    "rename_session",
    "delete_session",
    "delete_all_sessions",
    "update_segment",
    "retranslate_segment",
    "speak_segment",
    "update_speaker",
    "add_speaker",
    "render_export",
    "export_session",
    "statistics",
    "list_glossary",
    "save_glossary_entry",
    "delete_glossary_entry",
    "pause_shortcuts",
    "reset_overlay_position",
    "set_overlay_locked",
    "hide_overlay",
    "set_overlay_goodbye",
    "set_overlay_mouse_area",
    "open_folder",
    "open_url",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    if let Err(error) = tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)) {
        panic!("{error:#}");
    }
}
