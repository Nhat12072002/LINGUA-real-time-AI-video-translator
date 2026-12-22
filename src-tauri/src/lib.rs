//! Tauri shell of LINGUA.

pub fn run() {
    tauri::Builder::default().run(tauri::generate_context!()).expect("LINGUA could not start");
}
