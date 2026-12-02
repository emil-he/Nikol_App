//! Phase 3 commands: assessments, assignments, tasks, planner.

use crate::error::AppResult;
use crate::services::assessments::{self, Assessment, AssessmentInput};
use crate::services::assignments::{self, Assignment, AssignmentInput};
use crate::services::planner::{self, BlockCreate, PlanPreview, PlannerStatus, PlannerView, ReviewItem, UndoReport};
use crate::services::tasks::{self, Task, TaskFilter, TaskInput};
use crate::state::AppState;
use tauri::State;

// ---------------------------------------------------------------- assessments
#[tauri::command]
pub async fn assessment_list(state: State<'_, AppState>, course_id: Option<String>, from: Option<i64>, to: Option<i64>) -> AppResult<Vec<Assessment>> {
    assessments::list(&state.db, course_id.as_deref(), from, to)
}

#[tauri::command]
pub async fn assessment_save(state: State<'_, AppState>, id: Option<String>, course_id: String, input: AssessmentInput) -> AppResult<Assessment> {
    assessments::save(&state.db, state.clock.as_ref(), id.as_deref(), &course_id, input)
}

#[tauri::command]
pub async fn assessment_archive(state: State<'_, AppState>, id: String) -> AppResult<()> {
    assessments::archive(&state.db, state.clock.as_ref(), &id)
}

// ---------------------------------------------------------------- assignments
#[tauri::command]
pub async fn assignment_list(state: State<'_, AppState>, course_id: Option<String>, include_done: bool) -> AppResult<Vec<Assignment>> {
    assignments::list(&state.db, course_id.as_deref(), include_done)
}

#[tauri::command]
pub async fn assignment_save(state: State<'_, AppState>, id: Option<String>, course_id: String, input: AssignmentInput) -> AppResult<Assignment> {
    assignments::save(&state.db, state.clock.as_ref(), id.as_deref(), &course_id, input)
}

#[tauri::command]
pub async fn assignment_archive(state: State<'_, AppState>, id: String) -> AppResult<()> {
    assignments::archive(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn milestone_add(state: State<'_, AppState>, assignment_id: String, title: String, due_at: Option<i64>) -> AppResult<String> {
    assignments::milestone_add(&state.db, state.clock.as_ref(), &assignment_id, &title, due_at)
}

#[tauri::command]
pub async fn milestone_set_done(state: State<'_, AppState>, id: String, done: bool) -> AppResult<()> {
    assignments::milestone_set_done(&state.db, state.clock.as_ref(), &id, done)
}

#[tauri::command]
pub async fn milestone_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    assignments::milestone_delete(&state.db, &id)
}

// ---------------------------------------------------------------- tasks
#[tauri::command]
pub async fn task_list(state: State<'_, AppState>, filter: TaskFilter) -> AppResult<Vec<Task>> {
    tasks::list(&state.db, &filter, state.clock.now_ms())
}

#[tauri::command]
pub async fn task_save(state: State<'_, AppState>, id: Option<String>, course_id: String, input: TaskInput) -> AppResult<Task> {
    tasks::save(&state.db, state.clock.as_ref(), id.as_deref(), &course_id, input)
}

#[tauri::command]
pub async fn task_set_status(state: State<'_, AppState>, id: String, status: String) -> AppResult<Task> {
    tasks::set_status(&state.db, state.clock.as_ref(), &id, &status)
}

#[tauri::command]
pub async fn task_archive(state: State<'_, AppState>, id: String) -> AppResult<()> {
    tasks::archive(&state.db, state.clock.as_ref(), &id)
}

// ---------------------------------------------------------------- planner
#[tauri::command]
pub async fn planner_view(state: State<'_, AppState>, from: i64, to: i64) -> AppResult<PlannerView> {
    planner::view(&state.db, from, to, state.clock.now_ms())
}

#[tauri::command]
pub async fn planner_status(state: State<'_, AppState>) -> AppResult<PlannerStatus> {
    planner::status(&state.db, state.clock.now_ms())
}

#[tauri::command]
pub async fn planner_preview(state: State<'_, AppState>, trigger: Option<String>) -> AppResult<PlanPreview> {
    planner::preview(&state.db, state.clock.as_ref(), trigger.as_deref().unwrap_or("manual"))
}

#[tauri::command]
pub async fn planner_get_plan(state: State<'_, AppState>, plan_id: String) -> AppResult<PlanPreview> {
    planner::get_plan(&state.db, &plan_id)
}

#[tauri::command]
pub async fn planner_apply(state: State<'_, AppState>, plan_id: String) -> AppResult<PlanPreview> {
    planner::apply(&state.db, state.clock.as_ref(), &plan_id)
}

#[tauri::command]
pub async fn planner_discard(state: State<'_, AppState>, plan_id: String) -> AppResult<()> {
    planner::discard(&state.db, &plan_id)
}

#[tauri::command]
pub async fn planner_undo(state: State<'_, AppState>, plan_id: String) -> AppResult<UndoReport> {
    planner::undo(&state.db, state.clock.as_ref(), &plan_id)
}

#[tauri::command]
pub async fn planner_auto(state: State<'_, AppState>) -> AppResult<Option<PlanPreview>> {
    planner::auto_replan(&state.db, state.clock.as_ref())
}

#[tauri::command]
pub async fn planner_review(state: State<'_, AppState>, date: String) -> AppResult<Vec<ReviewItem>> {
    planner::review(&state.db, state.clock.as_ref(), &date)
}

#[tauri::command]
pub async fn planner_carry_forward(state: State<'_, AppState>, carry_task_ids: Vec<String>, drop_task_ids: Vec<String>) -> AppResult<()> {
    planner::carry_forward(&state.db, state.clock.as_ref(), &carry_task_ids, &drop_task_ids)
}

#[tauri::command]
pub async fn planner_export_ics(state: State<'_, AppState>, grants: State<'_, crate::platform::file_grants::FileGrants>, grant: String, from: i64, to: i64) -> AppResult<()> {
    let path = grants.take(&grant, crate::platform::file_grants::Purpose::Save("ics"))?;
    let ics = planner::export_ics(&state.db, state.clock.as_ref(), from, to)?;
    planner::write_ics(&path.to_string_lossy(), &ics)
}

#[tauri::command]
pub async fn block_create(state: State<'_, AppState>, input: BlockCreate) -> AppResult<String> {
    planner::block_create(&state.db, state.clock.as_ref(), input)
}

#[tauri::command]
pub async fn block_move(state: State<'_, AppState>, id: String, start: i64, end: i64) -> AppResult<()> {
    planner::block_move(&state.db, state.clock.as_ref(), &id, start, end)
}

#[tauri::command]
pub async fn block_set_locked(state: State<'_, AppState>, id: String, locked: bool) -> AppResult<()> {
    planner::block_set_locked(&state.db, state.clock.as_ref(), &id, locked)
}

#[tauri::command]
pub async fn block_skip(state: State<'_, AppState>, id: String) -> AppResult<()> {
    planner::block_skip(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn block_complete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    planner::block_complete(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn block_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    planner::block_delete(&state.db, state.clock.as_ref(), &id)
}
