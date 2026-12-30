//! The windows of LINGUA. Everything else happens in `lingua-app`.

mod actions;
mod commands;
mod explorer;
mod main_window;
mod native;
mod overlay;
mod recovery;
mod shortcuts;
mod tray;

use actions::LastSubtitles;
use lingua_app::{App, Paths, Surroundings, logging};
use lingua_types::{AppEvent, AudioLevels, EVENT_NAME, LEVELS_EVENT_NAME};
use overlay::Overlay;
use serde::Serialize;
use shortcuts::Shortcuts;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tray::Tray;

/// `LINGUA_HOME` names a folder for everything that LINGUA stores. Such a copy runs beside the installed one.
fn own_folder() -> Option<PathBuf> {
    std::env::var_os("LINGUA_HOME").filter(|folder| !folder.is_empty()).map(PathBuf::from)
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    if own_folder().is_none() {
        // This has to be the first plugin, so that a second start ends before it does anything.
        builder = builder.plugin(tauri_plugin_single_instance::init(|handle, _, _| main_window::open_again(handle)));
    }
    let application = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(shortcuts::plugin())
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::update_settings,
            commands::reset_settings,
            commands::setup_status,
            commands::list_audio_devices,
            commands::list_audio_apps,
            commands::start_session,
            commands::stop_session,
            commands::save_connection,
            commands::delete_connection,
            commands::test_connection,
            commands::list_service_models,
            commands::list_local_models,
            commands::download_models,
            commands::cancel_download,
            commands::delete_model,
            commands::list_voices,
            commands::set_favorite_voice,
            commands::preview_voice,
            commands::stop_preview,
            commands::list_sessions,
            commands::get_session,
            commands::rename_session,
            commands::delete_session,
            commands::delete_all_sessions,
            commands::update_segment,
            commands::retranslate_segment,
            commands::speak_segment,
            commands::update_speaker,
            commands::add_speaker,
            commands::render_export,
            commands::export_session,
            commands::statistics,
            commands::list_glossary,
            commands::save_glossary_entry,
            commands::delete_glossary_entry,
            commands::pause_shortcuts,
            commands::reset_overlay_position,
            commands::set_overlay_locked,
            commands::hide_overlay,
            commands::set_overlay_goodbye,
            commands::set_overlay_mouse_area,
            commands::set_tray_texts,
            commands::open_folder,
            commands::open_url,
        ])
        .setup(|app| {
            if let Err(error) = start(app.handle()) {
                tracing::error!(%error, "LINGUA cannot start");
                fail(NO_WINDOW);
            }
            Ok(())
        })
        .on_window_event(|window, event| match window.label() {
            main_window::MAIN => {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    main_window::close(window.app_handle());
                }
            }
            _ => window.state::<Overlay>().on_window_event(event),
        })
        .build(tauri::generate_context!());
    match application {
        Ok(application) => application.run(|handle, event| match event {
            // There is no window for a moment while a broken one is replaced. LINGUA ends only through `quit`.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            RunEvent::Exit => {
                main_window::finish_now(handle);
                tracing::info!("LINGUA ends");
            }
            _ => {}
        }),
        Err(error) => fail(&error.to_string()),
    }
}

fn start(handle: &AppHandle) -> tauri::Result<()> {
    let paths = match own_folder() {
        Some(folder) => Paths { data: folder.join("data"), local: folder.join("local") },
        None => Paths { data: handle.path().app_data_dir()?, local: handle.path().app_local_data_dir()? },
    };
    // Without a log LINGUA works as well.
    let log = logging::start(&paths.logs());
    tracing::info!(version = env!("CARGO_PKG_VERSION"), log = ?log.map_err(|e| e.kind()), "LINGUA starts");

    let screens = Arc::new(Screens(handle.clone()));
    let app = match App::open(Surroundings::of_this_computer(paths, screens)) {
        Ok(app) => app,
        Err(error) => {
            tracing::error!(code = ?error.code, message = error.message, "LINGUA cannot start");
            fail(&[Some(error.message), error.hint].into_iter().flatten().collect::<Vec<_>>().join("\n\n"));
        }
    };
    let settings = app.settings();
    handle.manage(app.clone());
    handle.manage(Shortcuts::default());
    handle.manage(LastSubtitles::new(&settings));
    handle.manage(Overlay::start(handle, &settings)?);
    handle.manage(tray::create(handle, &settings)?);
    shortcuts::start(handle, &app);
    main_window::open(handle)?;
    tauri::async_runtime::spawn(async move {
        // The window comes first.
        tokio::time::sleep(Duration::from_secs(2)).await;
        app.warm_up().await;
    });
    Ok(())
}

const NO_WINDOW: &str = "LINGUA could not open its window.\n\n\
    It needs the Microsoft Edge WebView2 Runtime, which may be missing or damaged. Restart the computer. When that \
    does not help, install the runtime from the website of Microsoft.";

/// There is no window that could show the reason.
fn fail(reason: &str) -> ! {
    native::show_message("LINGUA cannot start", reason);
    std::process::exit(1)
}

/// Carries messages to the pages, and to the parts of the shell that follow them.
struct Screens(AppHandle);

impl Screens {
    fn send<T: Serialize + Clone>(&self, window: &str, name: &str, message: T) {
        if let Err(error) = self.0.emit_to(window, name, message) {
            tracing::warn!(%error, window, "a message did not reach the window");
        }
    }
}

impl lingua_app::Windows for Screens {
    fn event(&self, event: AppEvent) {
        if let Some(overlay) = self.0.try_state::<Overlay>() {
            overlay.follow(&event);
        }
        if let Some(tray) = self.0.try_state::<Tray>() {
            tray.follow(&self.0, &event);
        }
        if let Some(subtitles) = self.0.try_state::<LastSubtitles>() {
            subtitles.follow(&event);
        }
        if matches!(
            event,
            AppEvent::Status { .. }
                | AppEvent::Segment { .. }
                | AppEvent::SegmentRemoved { .. }
                | AppEvent::Speakers { .. }
                | AppEvent::Settings { .. }
        ) {
            self.send(overlay::LABEL, EVENT_NAME, &event);
        }
        self.send(main_window::MAIN, EVENT_NAME, event);
    }

    fn levels(&self, levels: AudioLevels) {
        self.send(main_window::MAIN, LEVELS_EVENT_NAME, levels);
    }
}
