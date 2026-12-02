//! Cheat-sheet and backup commands (Phase 7). Thin wrappers over services.

use crate::error::{AppError, AppResult};
use crate::providers::ai::AiState;
use crate::services::backup::{self, BackupStatus, BackupSummary, RestoreInspection, RestoreResult};
use crate::services::cheatsheets::{self as svc, *};
use crate::state::AppState;
use tauri::{AppHandle, Emitter, State};

fn request_id_ok(id: &str) -> AppResult<()> {
    if id.is_empty() || id.len() > 100 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(AppError::invalid("Invalid request id."));
    }
    Ok(())
}

#[tauri::command]
pub async fn cheat_sheet_list(state: State<'_, AppState>, course_id: Option<String>) -> AppResult<Vec<CheatSheet>> {
    svc::sheet_list(&state.db, state.clock.as_ref(), course_id.as_deref())
}

#[tauri::command]
pub async fn cheat_sheet_create(state: State<'_, AppState>, course_id: String, chapter_id: Option<String>, title: String) -> AppResult<String> {
    svc::sheet_create(&state.db, state.clock.as_ref(), &course_id, chapter_id.as_deref(), &title)
}

#[tauri::command]
pub async fn cheat_sheet_rename(state: State<'_, AppState>, id: String, title: String) -> AppResult<()> {
    svc::sheet_rename(&state.db, state.clock.as_ref(), &id, &title)
}

#[tauri::command]
pub async fn cheat_sheet_archive(state: State<'_, AppState>, id: String) -> AppResult<()> {
    svc::sheet_archive(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn cheat_entry_list(state: State<'_, AppState>, query: EntryQuery) -> AppResult<Vec<CheatEntry>> {
    svc::entry_list(&state.db, &query)
}

#[tauri::command]
pub async fn cheat_entry_get(state: State<'_, AppState>, id: String) -> AppResult<CheatEntry> {
    svc::entry_get(&state.db, &id)
}

#[tauri::command]
pub async fn cheat_entry_lookup(
    state: State<'_, AppState>,
    course_id: String,
    question_id: Option<String>,
    attempt_id: Option<String>,
    message_id: Option<String>,
) -> AppResult<Option<CheatEntry>> {
    svc::entry_lookup(&state.db, &course_id, question_id.as_deref(), attempt_id.as_deref(), message_id.as_deref())
}

#[tauri::command]
pub async fn cheat_entry_draft(state: State<'_, AppState>, source: DraftSource) -> AppResult<CheatDraft> {
    svc::draft_from_source(&state.db, &source)
}

#[tauri::command]
pub async fn cheat_entry_save(state: State<'_, AppState>, input: SaveInput) -> AppResult<SaveOutcome> {
    request_id_ok(&input.request_id)?;
    svc::entry_save(&state.db, state.clock.as_ref(), input)
}

#[tauri::command]
pub async fn cheat_entry_merge(state: State<'_, AppState>, existing_id: String, request_id: String, draft: CheatDraft) -> AppResult<CheatEntry> {
    request_id_ok(&request_id)?;
    svc::entry_merge(&state.db, state.clock.as_ref(), &existing_id, &request_id, &draft)
}

#[tauri::command]
pub async fn cheat_entry_update(state: State<'_, AppState>, id: String, update: EntryUpdate) -> AppResult<CheatEntry> {
    svc::entry_update(&state.db, state.clock.as_ref(), &id, update)
}

#[tauri::command]
pub async fn cheat_entry_add_answer(state: State<'_, AppState>, id: String) -> AppResult<CheatEntry> {
    svc::entry_add_answer(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn cheat_entry_set_pinned(state: State<'_, AppState>, id: String, pinned: bool) -> AppResult<()> {
    svc::entry_set_pinned(&state.db, state.clock.as_ref(), &id, pinned)
}

#[tauri::command]
pub async fn cheat_entry_reorder(state: State<'_, AppState>, sheet_id: String, ordered_ids: Vec<String>) -> AppResult<()> {
    svc::entry_reorder(&state.db, state.clock.as_ref(), &sheet_id, &ordered_ids)
}

#[tauri::command]
pub async fn cheat_entry_archive(state: State<'_, AppState>, id: String, archived: bool) -> AppResult<()> {
    svc::entry_archive(&state.db, state.clock.as_ref(), &id, archived)
}

#[tauri::command]
pub async fn cheat_entry_suggest(state: State<'_, AppState>, ai: State<'_, AiState>, input: SuggestInput, request_id: String) -> AppResult<CheatDraft> {
    request_id_ok(&request_id)?;
    let provider = ai.active(&state.db)?;
    let cancel = ai.register_cancel(&request_id);
    let r = svc::suggest(&state.db, provider, &input, &request_id, &cancel).await;
    ai.finish(&request_id);
    r
}

#[tauri::command]
pub async fn cheat_export_markdown(state: State<'_, AppState>, grants: State<'_, crate::platform::file_grants::FileGrants>, query: EntryQuery, heading: String, grant: String) -> AppResult<usize> {
    let path = grants.take(&grant, crate::platform::file_grants::Purpose::Save("md"))?;
    let tz = crate::services::settings::get(&state.db).map(|s| s.timezone).unwrap_or_else(|_| "UTC".into());
    let tz = crate::domain::time::parse_tz(&tz).unwrap_or(chrono_tz::UTC);
    let today = crate::domain::time::local_date(state.clock.now_ms(), tz).format("%Y-%m-%d").to_string();
    svc::export_markdown(&state.db, &query, heading.trim(), &today, &path)
}

// ------------------------------------------------------------------ backup

#[tauri::command]
pub async fn backup_status(state: State<'_, AppState>) -> AppResult<BackupStatus> {
    backup::status(&state.db, &state.paths)
}

#[tauri::command]
pub async fn backup_export(state: State<'_, AppState>, grants: State<'_, crate::platform::file_grants::FileGrants>, app: AppHandle, grant: String) -> AppResult<BackupSummary> {
    let path = grants.take(&grant, crate::platform::file_grants::Purpose::Save("zip"))?;
    let version = app.package_info().version.to_string();
    let db = state.db.clone();
    let paths = state.paths.clone();
    let clock = state.clock.clone();
    tokio::task::spawn_blocking(move || backup::export(&db, &paths, clock.as_ref(), &version, &path))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn backup_inspect(state: State<'_, AppState>, grants: State<'_, crate::platform::file_grants::FileGrants>, grant: String) -> AppResult<RestoreInspection> {
    let path = grants.take(&grant, crate::platform::file_grants::Purpose::OpenBackup)?;
    let db = state.db.clone();
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || backup::inspect(&db, &paths, &path))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn backup_discard(state: State<'_, AppState>, token: String) -> AppResult<()> {
    backup::discard(&state.paths, &token)
}

/// Requires the token from `backup_inspect` (the user's explicit confirmation).
#[tauri::command]
pub async fn backup_restore(state: State<'_, AppState>, app: AppHandle, token: String) -> AppResult<RestoreResult> {
    let db = state.db.clone();
    let paths = state.paths.clone();
    let clock = state.clock.clone();
    let r = tokio::task::spawn_blocking(move || backup::restore(&db, &paths, clock.as_ref(), &token))
        .await
        .map_err(|e| AppError::internal(e.to_string()))??;
    // Every view must reload from the restored data.
    let _ = app.emit("app://restored", ());
    Ok(r)
}
