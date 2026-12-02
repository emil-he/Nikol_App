//! Phase 8 commands: dashboard, learning analytics, suggested study tasks,
//! AI task proposals and the example course.

use crate::error::{AppError, AppResult};
use crate::providers::ai::AiState;
use crate::services::dashboard::{self, TodaySummary};
use crate::services::learning_analytics::{self, LearningAnalytics};
use crate::services::study_suggestions::{self as sugg, ConfirmItem, ConfirmResult, SuggestionSet};
use crate::services::{example_course, revision_tasks};
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub async fn dashboard_today(state: State<'_, AppState>) -> AppResult<TodaySummary> {
    dashboard::today(&state.db, state.clock.now_ms())
}

#[tauri::command]
pub async fn learning_analytics(state: State<'_, AppState>, course_id: Option<String>) -> AppResult<LearningAnalytics> {
    learning_analytics::learning(&state.db, course_id.as_deref(), state.clock.now_ms())
}

#[tauri::command]
pub async fn suggestions_list(state: State<'_, AppState>, course_id: Option<String>) -> AppResult<Vec<SuggestionSet>> {
    sugg::suggest_all(&state.db, state.clock.now_ms(), course_id.as_deref())
}

#[tauri::command]
pub async fn suggestions_for_assessment(state: State<'_, AppState>, assessment_id: String) -> AppResult<SuggestionSet> {
    sugg::suggest_for_assessment(&state.db, state.clock.now_ms(), &assessment_id)
}

#[tauri::command]
pub async fn suggestions_confirm(state: State<'_, AppState>, request_id: String, items: Vec<ConfirmItem>) -> AppResult<ConfirmResult> {
    if request_id.trim().is_empty() || request_id.len() > 100 {
        return Err(AppError::invalid("Missing request id."));
    }
    sugg::confirm(&state.db, state.clock.as_ref(), &request_id, &items)
}

#[tauri::command]
pub async fn assignment_propose_tasks(state: State<'_, AppState>, ai: State<'_, AiState>, assignment_id: String, request_id: String) -> AppResult<SuggestionSet> {
    if request_id.trim().is_empty() || request_id.len() > 100 {
        return Err(AppError::invalid("Missing request id."));
    }
    let provider = ai.active(&state.db)?;
    let cancel = ai.register_cancel(&request_id);
    let r = sugg::propose_for_assignment(&state.db, provider, state.clock.now_ms(), &assignment_id, &request_id, &cancel).await;
    ai.finish(&request_id);
    r
}

#[tauri::command]
pub async fn revision_tasks_pending(state: State<'_, AppState>) -> AppResult<i64> {
    state.db.with(|c| revision_tasks::pending_count(c, state.clock.now_ms()))
}

#[tauri::command]
pub async fn example_course_status(state: State<'_, AppState>) -> AppResult<Option<String>> {
    example_course::find(&state.db)
}

#[tauri::command]
pub async fn example_course_create(state: State<'_, AppState>) -> AppResult<String> {
    example_course::create(&state.db, state.clock.as_ref(), &state.paths)
}

#[tauri::command]
pub async fn example_course_remove(state: State<'_, AppState>) -> AppResult<()> {
    let files = example_course::remove(&state.db)?;
    for rel in files {
        if let Ok(p) = crate::platform::files::resolve_managed(&state.paths, &rel) {
            let _ = std::fs::remove_file(p);
        }
    }
    Ok(())
}
