//! Downloads models without the window, for the tests that use real models:
//!
//! ```text
//! cargo run -p lingua-local --example fetch -- C:/models quick-vi quick-ja
//! LINGUA_TEST_MODELS=C:/models cargo test -p lingua-local
//! ```

use lingua_local::catalog::CATALOG;
use lingua_local::download::{ModelStore, download_client};
use lingua_types::DownloadState;
use std::sync::Arc;
use tokio::sync::mpsc;

#[tokio::main]
async fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let (Some(folder), ids) = (arguments.next(), arguments.collect::<Vec<_>>()) else {
        return Err("Which folder?".into());
    };
    if ids.is_empty() {
        let known: Vec<_> =
            CATALOG.iter().map(|m| format!("{} ({} MB)", m.id, m.download_bytes() / 1_000_000)).collect();
        return Err(format!("Which models?\n{}", known.join("\n")));
    }
    let store = ModelStore::new(folder.into(), download_client().map_err(|e| e.to_string())?);
    let (sender, mut progress) = mpsc::unbounded_channel();
    store.download(&ids, Arc::new(move |state| drop(sender.send(state)))).map_err(|e| e.to_string())?;
    let mut open = ids.iter().filter(|id| !store.is_installed(id)).count();
    while open > 0
        && let Some(state) = progress.recv().await
    {
        println!("{}: {:?}, {} of {}", state.model_id, state.state, state.downloaded_bytes, state.total_bytes);
        match state.state {
            DownloadState::Installed => open -= 1,
            DownloadState::Failed | DownloadState::Cancelled => return Err(format!("{:?}", state.error)),
            _ => {}
        }
    }
    Ok(())
}
