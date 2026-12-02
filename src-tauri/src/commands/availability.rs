use crate::error::AppResult;
use crate::services::availability::{self as svc, *};
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub async fn availability_list(state: State<'_, AppState>) -> AppResult<Vec<AvailabilityRule>> {
    svc::list_rules(&state.db)
}

#[tauri::command]
pub async fn availability_create(state: State<'_, AppState>, input: AvailabilityRuleInput) -> AppResult<String> {
    svc::create_rule(&state.db, state.clock.as_ref(), input)
}

#[tauri::command]
pub async fn availability_update(state: State<'_, AppState>, id: String, input: AvailabilityRuleInput) -> AppResult<()> {
    svc::update_rule(&state.db, state.clock.as_ref(), &id, input)
}

#[tauri::command]
pub async fn availability_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    svc::delete_rule(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn availability_exception_list(state: State<'_, AppState>, from_date: String) -> AppResult<Vec<AvailabilityException>> {
    svc::list_exceptions(&state.db, &from_date)
}

#[tauri::command]
pub async fn availability_exception_create(state: State<'_, AppState>, input: AvailabilityExceptionInput) -> AppResult<String> {
    svc::create_exception(&state.db, state.clock.as_ref(), input)
}

#[tauri::command]
pub async fn availability_exception_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    svc::delete_exception(&state.db, &id)
}
