//! Native file dialogs run from Rust; the renderer receives opaque grant tokens
//! (review L3, see `platform::file_grants`).

use crate::error::AppResult;
use crate::platform::file_grants::{self, GrantedFile};
use crate::state::AppState;
use tauri::{AppHandle, Manager, State};

/// `kind`: "import" (multiple materials) | "import_one" (one material, e.g. a new version) | "backup".
#[tauri::command]
pub async fn file_pick_open(app: AppHandle, kind: String, title: Option<String>) -> AppResult<Vec<GrantedFile>> {
    file_grants::pick_open(&app, &kind, title).await
}

/// `kind`: "backup" | "markdown" | "ics" | "csv". Returns None when cancelled.
#[tauri::command]
pub async fn file_pick_save(app: AppHandle, state: State<'_, AppState>, kind: String, default_name: String) -> AppResult<Option<GrantedFile>> {
    // Backups open in the last backup's folder, else Documents — never the app's data folder.
    let directory = if kind == "backup" {
        crate::services::backup::status(&state.db, &state.paths)
            .ok()
            .and_then(|s| s.last_backup_path)
            .and_then(|p| std::path::PathBuf::from(p).parent().map(|d| d.to_path_buf()))
            .filter(|d| !d.starts_with(&state.paths.data_dir))
            .or_else(|| app.path().document_dir().ok())
    } else {
        None
    };
    file_grants::pick_save(&app, &kind, &default_name, directory).await
}
