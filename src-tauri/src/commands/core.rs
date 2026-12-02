//! App bootstrap and settings commands.

use crate::error::AppResult;
use crate::services::settings::{self, Settings, SettingsPatch};
use crate::state::AppState;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapInfo {
    pub settings: Settings,
    pub platform: &'static str,
    pub app_version: String,
    pub schema_version: i64,
    pub data_dir: String,
}

#[tauri::command]
pub async fn app_bootstrap(state: State<'_, AppState>, app: tauri::AppHandle, client_timezone: String) -> AppResult<BootstrapInfo> {
    let settings = settings::ensure(&state.db, state.clock.as_ref(), &client_timezone)?;
    Ok(BootstrapInfo {
        settings,
        platform: if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else {
            "linux"
        },
        app_version: app.package_info().version.to_string(),
        schema_version: state.db.schema_version()?,
        data_dir: state.paths.data_dir.display().to_string(),
    })
}

#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> AppResult<Settings> {
    settings::get(&state.db)
}

#[tauri::command]
pub async fn settings_update(state: State<'_, AppState>, patch: SettingsPatch) -> AppResult<Settings> {
    settings::update(&state.db, state.clock.as_ref(), patch)
}

#[tauri::command]
pub async fn onboarding_complete(state: State<'_, AppState>) -> AppResult<Settings> {
    settings::complete_onboarding(&state.db, state.clock.as_ref())
}

#[tauri::command]
pub async fn sidebar_counts(state: State<'_, AppState>) -> AppResult<crate::services::dashboard::SidebarCounts> {
    crate::services::dashboard::sidebar_counts(&state.db, state.clock.now_ms())
}
