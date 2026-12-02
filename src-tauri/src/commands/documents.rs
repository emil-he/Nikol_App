//! Course materials commands. File reading, hashing and chunking run on the
//! blocking thread pool so the UI stays responsive.

use crate::domain::chunking::PageText;
use crate::error::{AppError, AppResult};
use crate::services::documents::{self as svc, *};
use crate::state::AppState;
use std::path::PathBuf;
use tauri::State;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| AppError::internal(format!("Background task failed: {e}")))?
}

#[tauri::command]
pub async fn document_list(state: State<'_, AppState>, course_id: String, chapter_id: Option<String>, include_deleted: Option<bool>) -> AppResult<Vec<DocumentSummary>> {
    svc::list(&state.db, &course_id, chapter_id.as_deref(), include_deleted.unwrap_or(false))
}

#[tauri::command]
pub async fn document_versions(state: State<'_, AppState>, document_id: String) -> AppResult<Vec<VersionInfo>> {
    svc::versions(&state.db, &document_id)
}

#[tauri::command]
pub async fn document_import(
    state: State<'_, AppState>,
    grants: State<'_, crate::platform::file_grants::FileGrants>,
    course_id: String,
    grant: String,
    options: Option<ImportOptions>,
) -> AppResult<ImportOutcome> {
    // The path comes from a Rust-side dialog or drag-drop grant, never from the renderer (L3).
    let path: PathBuf = grants.take(&grant, crate::platform::file_grants::Purpose::Import)?;
    let (db, clock, paths) = (state.db.clone(), state.clock.clone(), state.paths.clone());
    blocking(move || svc::import_file(&db, clock.as_ref(), &paths, &course_id, &path, options.unwrap_or_default())).await
}

#[tauri::command]
pub async fn document_update(state: State<'_, AppState>, id: String, patch: DocumentPatch) -> AppResult<()> {
    svc::update(&state.db, state.clock.as_ref(), &id, patch)
}

#[tauri::command]
pub async fn document_set_deleted(state: State<'_, AppState>, id: String, deleted: bool) -> AppResult<()> {
    svc::set_deleted(&state.db, state.clock.as_ref(), &id, deleted)
}

#[tauri::command]
pub async fn document_purge(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let files = svc::purge(&state.db, state.clock.as_ref(), &id)?;
    // Remove files only after the database commit succeeded.
    for rel in files {
        if let Ok(p) = crate::platform::files::resolve_managed(&state.paths, &rel) {
            let _ = std::fs::remove_file(p);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn document_pending(state: State<'_, AppState>) -> AppResult<Vec<PendingExtraction>> {
    svc::pending_extractions(&state.db)
}

#[tauri::command]
pub async fn document_begin_extraction(state: State<'_, AppState>, version_id: String) -> AppResult<bool> {
    svc::begin_extraction(&state.db, &version_id)
}

/// Raw bytes of a stored version (PDF.js extraction and the viewer).
#[tauri::command]
pub async fn document_read_bytes(state: State<'_, AppState>, version_id: String) -> AppResult<tauri::ipc::Response> {
    let (db, paths) = (state.db.clone(), state.paths.clone());
    let bytes = blocking(move || svc::read_bytes(&db, &paths, &version_id)).await?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn document_ingest_pages(state: State<'_, AppState>, version_id: String, pages: Vec<PageText>, page_count: Option<i64>) -> AppResult<IngestResult> {
    let (db, clock) = (state.db.clone(), state.clock.clone());
    blocking(move || svc::ingest_pages(&db, clock.as_ref(), &version_id, pages, page_count)).await
}

#[tauri::command]
pub async fn document_ingest_manual_text(state: State<'_, AppState>, version_id: String, page_index: Option<i64>, text: String) -> AppResult<IngestResult> {
    let (db, clock) = (state.db.clone(), state.clock.clone());
    blocking(move || svc::ingest_manual_text(&db, clock.as_ref(), &version_id, page_index, &text)).await
}

#[tauri::command]
pub async fn document_mark_failed(state: State<'_, AppState>, version_id: String, message: String) -> AppResult<()> {
    svc::mark_failed(&state.db, &version_id, &message)
}

#[tauri::command]
pub async fn document_cancel(state: State<'_, AppState>, version_id: String) -> AppResult<()> {
    svc::cancel(&state.db, &version_id)
}

#[tauri::command]
pub async fn document_retry(state: State<'_, AppState>, version_id: String) -> AppResult<()> {
    let (db, clock, paths) = (state.db.clone(), state.clock.clone(), state.paths.clone());
    blocking(move || svc::retry(&db, clock.as_ref(), &paths, &version_id)).await
}

#[tauri::command]
pub async fn document_text(state: State<'_, AppState>, version_id: String) -> AppResult<Vec<PageChunkText>> {
    svc::version_text(&state.db, &version_id)
}

#[tauri::command]
pub async fn document_search(state: State<'_, AppState>, course_id: String, query: String, limit: Option<usize>) -> AppResult<Vec<SearchHit>> {
    svc::search(&state.db, &course_id, &query, &SearchOptions { limit: limit.unwrap_or(10), ..Default::default() })
}

#[tauri::command]
pub async fn source_resolve(state: State<'_, AppState>, chunk_ids: Vec<String>) -> AppResult<Vec<SourceResolution>> {
    if chunk_ids.len() > 200 {
        return Err(AppError::invalid("Too many sources requested at once."));
    }
    svc::resolve_sources(&state.db, &chunk_ids)
}
