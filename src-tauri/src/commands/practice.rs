//! Practice, rounds, questions and revision commands (Phase 6).

use crate::error::{AppError, AppResult};
use crate::providers::ai::AiState;
use crate::services::practice::{self, AttemptView, DisputeInput, PracticeSession, PresentedQuestion, ResumeTarget, SubmitInput};
use crate::services::questions::{self, GenerationOutcome, ManualQuestionInput};
use crate::services::revision::{self, ItemUpdate, RevisionFilter, RevisionRow, Workload};
use crate::services::rounds::{self, RoundInput, RoundPatch, RoundSummary};
use crate::state::AppState;
use tauri::State;

fn valid_request_id(id: &str) -> AppResult<()> {
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::invalid("Invalid request id."));
    }
    Ok(())
}

// ------------------------------------------------------------------ rounds

#[tauri::command]
pub async fn round_list(state: State<'_, AppState>, course_id: String, chapter_id: Option<String>) -> AppResult<Vec<RoundSummary>> {
    rounds::list(&state.db, &course_id, chapter_id.as_deref())
}

#[tauri::command]
pub async fn round_get(state: State<'_, AppState>, id: String) -> AppResult<RoundSummary> {
    rounds::get(&state.db, &id)
}

#[tauri::command]
pub async fn round_create(state: State<'_, AppState>, course_id: String, input: RoundInput) -> AppResult<String> {
    rounds::create(&state.db, state.clock.as_ref(), &course_id, input)
}

#[tauri::command]
pub async fn round_create_default_plan(state: State<'_, AppState>, course_id: String, chapter_id: String) -> AppResult<Vec<String>> {
    rounds::create_default_plan(&state.db, state.clock.as_ref(), &course_id, &chapter_id)
}

#[tauri::command]
pub async fn round_create_review(state: State<'_, AppState>, course_id: String, revision_item_ids: Vec<String>) -> AppResult<String> {
    rounds::create_review(&state.db, state.clock.as_ref(), &course_id, &revision_item_ids)
}

#[tauri::command]
pub async fn round_create_mixed_weak(state: State<'_, AppState>, course_id: String) -> AppResult<String> {
    rounds::create_mixed_weak(&state.db, state.clock.as_ref(), &course_id)
}

#[tauri::command]
pub async fn round_update(state: State<'_, AppState>, id: String, patch: RoundPatch) -> AppResult<RoundSummary> {
    rounds::update(&state.db, state.clock.as_ref(), &id, patch)
}

#[tauri::command]
pub async fn round_archive(state: State<'_, AppState>, id: String) -> AppResult<()> {
    rounds::archive(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn round_pause(state: State<'_, AppState>, id: String) -> AppResult<()> {
    rounds::pause(&state.db, state.clock.as_ref(), &id)
}

// ------------------------------------------------------------------ questions

#[tauri::command]
pub async fn question_generate(
    state: State<'_, AppState>,
    ai: State<'_, AiState>,
    round_id: String,
    count: Option<i64>,
    request_id: String,
) -> AppResult<GenerationOutcome> {
    valid_request_id(&request_id)?;
    let provider = ai.active(&state.db)?;
    let cancel = ai.register_cancel(&request_id);
    let r = questions::generate_for_round(&state.db, state.clock.as_ref(), provider, &round_id, count, &request_id, &cancel).await;
    ai.finish(&request_id);
    r
}

#[tauri::command]
pub async fn question_create_manual(state: State<'_, AppState>, round_id: String, input: ManualQuestionInput) -> AppResult<String> {
    questions::create_manual(&state.db, state.clock.as_ref(), &round_id, input)
}

#[tauri::command]
pub async fn question_history(state: State<'_, AppState>, question_id: String) -> AppResult<Vec<AttemptView>> {
    practice::history(&state.db, &question_id)
}

// ------------------------------------------------------------------ practice

#[tauri::command]
pub async fn practice_open(state: State<'_, AppState>, round_id: String) -> AppResult<PracticeSession> {
    practice::open(&state.db, state.clock.as_ref(), &round_id)
}

#[tauri::command]
pub async fn practice_goto(state: State<'_, AppState>, round_id: String, question_id: String) -> AppResult<PracticeSession> {
    practice::goto(&state.db, state.clock.as_ref(), &round_id, &question_id)
}

#[tauri::command]
pub async fn practice_save_draft(state: State<'_, AppState>, round_id: String, question_id: String, answer: String, choice_ids: Vec<String>) -> AppResult<i64> {
    practice::save_draft(&state.db, state.clock.as_ref(), &round_id, &question_id, &answer, &choice_ids)
}

#[tauri::command]
pub async fn practice_hint(state: State<'_, AppState>, round_id: String, question_id: String) -> AppResult<PresentedQuestion> {
    practice::hint(&state.db, state.clock.as_ref(), &round_id, &question_id)
}

#[tauri::command]
pub async fn practice_reveal(state: State<'_, AppState>, round_id: String, question_id: String) -> AppResult<PresentedQuestion> {
    practice::reveal(&state.db, state.clock.as_ref(), &round_id, &question_id)
}

#[tauri::command]
pub async fn practice_skip(state: State<'_, AppState>, round_id: String, question_id: String) -> AppResult<PracticeSession> {
    practice::skip(&state.db, state.clock.as_ref(), &round_id, &question_id)
}

#[tauri::command]
pub async fn practice_next(state: State<'_, AppState>, round_id: String) -> AppResult<PracticeSession> {
    practice::next(&state.db, state.clock.as_ref(), &round_id)
}

#[tauri::command]
pub async fn practice_try_again(state: State<'_, AppState>, round_id: String, question_id: String) -> AppResult<PresentedQuestion> {
    practice::try_again(&state.db, state.clock.as_ref(), &round_id, &question_id)
}

#[tauri::command]
pub async fn practice_follow_up(state: State<'_, AppState>, round_id: String, question_id: String) -> AppResult<PracticeSession> {
    practice::follow_up(&state.db, state.clock.as_ref(), &round_id, &question_id)
}

/// Submit and grade. The attempt is durable before grading starts; if grading
/// fails the attempt stays `failed` (no grade) and can be retried.
#[tauri::command]
pub async fn practice_submit(
    state: State<'_, AppState>,
    ai: State<'_, AiState>,
    round_id: String,
    question_id: String,
    input: SubmitInput,
) -> AppResult<PresentedQuestion> {
    valid_request_id(&input.request_id)?;
    let attempt_id = practice::begin_submit(&state.db, state.clock.as_ref(), &round_id, &question_id, &input)?;
    grade(&state, &ai, &attempt_id).await?;
    practice::presented(&state.db, &round_id, &question_id)
}

#[tauri::command]
pub async fn practice_retry_evaluation(state: State<'_, AppState>, ai: State<'_, AiState>, round_id: String, question_id: String, attempt_id: String) -> AppResult<PresentedQuestion> {
    grade(&state, &ai, &attempt_id).await?;
    practice::presented(&state.db, &round_id, &question_id)
}

#[tauri::command]
pub async fn practice_cancel_evaluation(state: State<'_, AppState>, ai: State<'_, AiState>, attempt_id: String) -> AppResult<()> {
    ai.cancel(&format!("grade-{attempt_id}"));
    practice::cancel_pending(&state.db, state.clock.as_ref(), &attempt_id)
}

async fn grade(state: &AppState, ai: &AiState, attempt_id: &str) -> AppResult<()> {
    let provider = ai.active(&state.db)?;
    let key = format!("grade-{attempt_id}");
    let cancel = ai.register_cancel(&key);
    let r = practice::evaluate(&state.db, state.clock.as_ref(), provider, attempt_id, &cancel).await;
    ai.finish(&key);
    r
}

#[tauri::command]
pub async fn attempt_dispute(state: State<'_, AppState>, attempt_id: String, input: DisputeInput) -> AppResult<()> {
    practice::dispute(&state.db, state.clock.as_ref(), &attempt_id, input)
}

#[tauri::command]
pub async fn practice_resume_target(state: State<'_, AppState>, course_id: String) -> AppResult<Option<ResumeTarget>> {
    practice::resume_target(&state.db, &course_id)
}

// ------------------------------------------------------------------ revision

#[tauri::command]
pub async fn revision_flag(state: State<'_, AppState>, question_id: String, flagged: bool, note: Option<String>) -> AppResult<bool> {
    revision::set_flag(&state.db, state.clock.as_ref(), &question_id, flagged, note)
}

#[tauri::command]
pub async fn revision_list(state: State<'_, AppState>, filter: RevisionFilter) -> AppResult<Vec<RevisionRow>> {
    revision::list(&state.db, &filter)
}

#[tauri::command]
pub async fn revision_update(state: State<'_, AppState>, id: String, update: ItemUpdate) -> AppResult<()> {
    revision::update_item(&state.db, state.clock.as_ref(), &id, update)
}

#[tauri::command]
pub async fn revision_workload(state: State<'_, AppState>, course_id: Option<String>) -> AppResult<Workload> {
    revision::workload(&state.db, course_id.as_deref(), state.clock.now_ms())
}

#[tauri::command]
pub async fn mastery_override(state: State<'_, AppState>, subject_kind: String, subject_id: String, status: String, reason: String) -> AppResult<()> {
    state.db.tx(|tx| crate::services::mastery::set_manual(tx, state.clock.as_ref(), &subject_kind, &subject_id, &status, &reason))
}

/// Write the revision tracker CSV to a user-chosen path (from the save dialog).
#[tauri::command]
pub async fn revision_export_csv(state: State<'_, AppState>, grants: State<'_, crate::platform::file_grants::FileGrants>, filter: RevisionFilter, grant: String) -> AppResult<i64> {
    let p = grants.take(&grant, crate::platform::file_grants::Purpose::Save("csv"))?;
    let tz = crate::services::settings::get(&state.db)?.timezone;
    let (csv, n) = revision::export_csv(&state.db, &filter, &tz)?;
    if !p.is_absolute() || p.extension().map(|e| e.to_ascii_lowercase() != "csv").unwrap_or(true) {
        return Err(AppError::invalid("Choose a .csv file location."));
    }
    std::fs::write(&p, csv.as_bytes())?;
    Ok(n)
}
