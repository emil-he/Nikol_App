//! Course, semester, chapter and topic commands. Thin wrappers: validation and
//! persistence live in `services::courses`.

use crate::error::AppResult;
use crate::services::courses::{self as svc, *};
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub async fn semester_list(state: State<'_, AppState>) -> AppResult<Vec<Semester>> {
    svc::semester_list(&state.db)
}

#[tauri::command]
pub async fn semester_create(
    state: State<'_, AppState>,
    label: String,
    start_date: Option<String>,
    end_date: Option<String>,
) -> AppResult<Semester> {
    svc::semester_create(&state.db, state.clock.as_ref(), &label, start_date, end_date)
}

#[tauri::command]
pub async fn course_list(state: State<'_, AppState>, include_archived: bool) -> AppResult<Vec<CourseSummary>> {
    svc::course_list(&state.db, include_archived, state.clock.now_ms())
}

#[tauri::command]
pub async fn course_get(state: State<'_, AppState>, id: String) -> AppResult<Course> {
    svc::course_get(&state.db, &id)
}

#[tauri::command]
pub async fn course_create(state: State<'_, AppState>, input: CourseInput) -> AppResult<Course> {
    svc::course_create(&state.db, state.clock.as_ref(), input)
}

#[tauri::command]
pub async fn course_update(state: State<'_, AppState>, id: String, input: CourseInput) -> AppResult<Course> {
    svc::course_update(&state.db, state.clock.as_ref(), &id, input)
}

#[tauri::command]
pub async fn course_set_pinned(state: State<'_, AppState>, id: String, pinned: bool) -> AppResult<Course> {
    svc::course_set_pinned(&state.db, state.clock.as_ref(), &id, pinned)
}

#[tauri::command]
pub async fn course_touch(state: State<'_, AppState>, id: String) -> AppResult<()> {
    svc::course_touch(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn course_set_archived(state: State<'_, AppState>, id: String, archived: bool) -> AppResult<Course> {
    svc::course_set_archived(&state.db, state.clock.as_ref(), &id, archived)
}

#[tauri::command]
pub async fn course_delete_preview(state: State<'_, AppState>, id: String) -> AppResult<DeletePreview> {
    svc::course_delete_preview(&state.db, &id)
}

#[tauri::command]
pub async fn course_delete_permanently(state: State<'_, AppState>, id: String, confirm_code: String) -> AppResult<()> {
    let files = svc::course_delete_permanently(&state.db, &id, &confirm_code)?;
    // Files are removed only after the database commit succeeded.
    for rel in files {
        if let Ok(path) = crate::platform::files::resolve_managed(&state.paths, &rel) {
            let _ = std::fs::remove_file(path);
        }
    }
    // Remove the course's (now empty) managed folder. `remove_dir` refuses non-empty dirs.
    if let Ok(dir) = crate::platform::files::resolve_managed(&state.paths, &id) {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

#[tauri::command]
pub async fn chapter_list(state: State<'_, AppState>, course_id: String, include_archived: bool) -> AppResult<Vec<Chapter>> {
    svc::chapter_list(&state.db, &course_id, include_archived)
}

#[tauri::command]
pub async fn chapter_create(state: State<'_, AppState>, course_id: String, name: String) -> AppResult<String> {
    svc::chapter_create(&state.db, state.clock.as_ref(), &course_id, &name)
}

#[tauri::command]
pub async fn chapter_update(state: State<'_, AppState>, id: String, patch: ChapterPatch) -> AppResult<()> {
    svc::chapter_update(&state.db, state.clock.as_ref(), &id, patch)
}

#[tauri::command]
pub async fn chapter_reorder(state: State<'_, AppState>, course_id: String, ordered_ids: Vec<String>) -> AppResult<()> {
    svc::chapter_reorder(&state.db, state.clock.as_ref(), &course_id, &ordered_ids)
}

#[tauri::command]
pub async fn chapter_set_archived(state: State<'_, AppState>, id: String, archived: bool) -> AppResult<()> {
    svc::chapter_set_archived(&state.db, state.clock.as_ref(), &id, archived)
}

#[tauri::command]
pub async fn topic_list(state: State<'_, AppState>, course_id: String, chapter_id: Option<String>) -> AppResult<Vec<Topic>> {
    svc::topic_list(&state.db, &course_id, chapter_id.as_deref())
}

#[tauri::command]
pub async fn topic_create(state: State<'_, AppState>, course_id: String, input: TopicInput) -> AppResult<String> {
    svc::topic_create(&state.db, state.clock.as_ref(), &course_id, input, "manual")
}

#[tauri::command]
pub async fn topic_update(state: State<'_, AppState>, id: String, input: TopicInput) -> AppResult<()> {
    svc::topic_update(&state.db, state.clock.as_ref(), &id, input)
}

#[tauri::command]
pub async fn topic_set_status(state: State<'_, AppState>, course_id: String, ids: Vec<String>, status: String) -> AppResult<()> {
    svc::topic_set_status(&state.db, state.clock.as_ref(), &course_id, &ids, &status)
}

#[tauri::command]
pub async fn topic_archive(state: State<'_, AppState>, id: String) -> AppResult<()> {
    svc::topic_archive(&state.db, state.clock.as_ref(), &id)
}
