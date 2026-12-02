//! ChatGPT connection, tutor and inventory-proposal commands.
//! Tokens never cross IPC; streaming text goes to the renderer as
//! `ai://stream/<requestId>` events.

use crate::error::{AppError, AppResult};
use crate::providers::ai::AiState;
use crate::services::ai_connection::{self, AiStatus};
use crate::services::ai_context::{self, ContextPreview, ContextRequest, Purpose};
use crate::services::inventory::{self, ProposalOutcome};
use crate::services::tutor::{self, Conversation, Message, SendResult};
use crate::state::AppState;
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Clone, Serialize)]
struct StreamDelta<'a> {
    delta: &'a str,
}

fn valid_request_id(id: &str) -> AppResult<()> {
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::invalid("Invalid request id."));
    }
    Ok(())
}

#[tauri::command]
pub async fn ai_status(state: State<'_, AppState>) -> AppResult<AiStatus> {
    ai_connection::status(&state.db)
}

#[tauri::command]
pub async fn ai_connect(state: State<'_, AppState>, ai: State<'_, AiState>) -> AppResult<AiStatus> {
    let notify = Arc::new(tokio::sync::Notify::new());
    *ai.connect_cancel.lock().unwrap_or_else(|p| p.into_inner()) = Some(notify.clone());
    let open = |url: &str| {
        tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| AppError::internal(format!("Could not open your browser: {e}")))
    };
    let r = ai_connection::connect(&state.db, state.clock.as_ref(), &ai.chatgpt, open, notify).await;
    *ai.connect_cancel.lock().unwrap_or_else(|p| p.into_inner()) = None;
    r
}

#[tauri::command]
pub async fn ai_connect_cancel(ai: State<'_, AiState>) -> AppResult<()> {
    if let Some(n) = ai.connect_cancel.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        n.notify_one();
    }
    Ok(())
}

#[tauri::command]
pub async fn ai_disconnect(state: State<'_, AppState>, ai: State<'_, AiState>) -> AppResult<AiStatus> {
    ai_connection::disconnect(&state.db, state.clock.as_ref(), &ai.chatgpt).await
}

#[tauri::command]
pub async fn ai_refresh_models(state: State<'_, AppState>, ai: State<'_, AiState>) -> AppResult<AiStatus> {
    ai_connection::refresh_models(&state.db, &ai.chatgpt).await
}

#[tauri::command]
pub async fn ai_set_model(state: State<'_, AppState>, slug: String) -> AppResult<AiStatus> {
    ai_connection::set_model(&state.db, &slug)
}

#[tauri::command]
pub async fn ai_mark_welcome_shown(state: State<'_, AppState>) -> AppResult<()> {
    ai_connection::mark_welcome_shown(&state.db)
}

#[tauri::command]
pub async fn ai_cancel(ai: State<'_, AiState>, request_id: String) -> AppResult<bool> {
    Ok(ai.cancel(&request_id))
}

/// "What will be sent" disclosure for a prospective request.
#[tauri::command]
pub async fn ai_context_preview(state: State<'_, AppState>, course_id: String, chapter_id: Option<String>, query: Option<String>, purpose: String) -> AppResult<ContextPreview> {
    let p = match purpose.as_str() {
        "tutor" => Purpose::Tutor,
        "inventory" => Purpose::Inventory,
        "questions" => Purpose::Questions,
        "grading" => Purpose::Grading,
        "cheatsheet" => Purpose::CheatSheet,
        "tasks" => Purpose::Tasks,
        _ => return Err(AppError::invalid("Unknown purpose.")),
    };
    let mut req = ContextRequest::new(&course_id, p);
    req.chapter_id = chapter_id.as_deref();
    req.query = query.as_deref();
    if p == Purpose::Inventory {
        req.max_evidence = 16;
        req.char_budget = 28_000;
    }
    Ok(ai_context::build(&state.db, &req)?.1)
}

#[tauri::command]
pub async fn inventory_propose(state: State<'_, AppState>, ai: State<'_, AiState>, course_id: String, chapter_id: Option<String>, request_id: String) -> AppResult<ProposalOutcome> {
    valid_request_id(&request_id)?;
    let provider = ai.active(&state.db)?;
    let cancel = ai.register_cancel(&request_id);
    let r = inventory::propose(&state.db, state.clock.as_ref(), provider, &course_id, chapter_id.as_deref(), &request_id, &cancel).await;
    ai.finish(&request_id);
    r
}

#[tauri::command]
pub async fn conversation_list(state: State<'_, AppState>, course_id: String) -> AppResult<Vec<Conversation>> {
    tutor::conversation_list(&state.db, &course_id)
}

#[tauri::command]
pub async fn conversation_create(state: State<'_, AppState>, course_id: String, chapter_id: Option<String>) -> AppResult<Conversation> {
    tutor::conversation_create(&state.db, state.clock.as_ref(), &course_id, chapter_id.as_deref())
}

#[tauri::command]
pub async fn conversation_rename(state: State<'_, AppState>, id: String, title: String) -> AppResult<()> {
    tutor::conversation_rename(&state.db, &id, &title)
}

#[tauri::command]
pub async fn conversation_archive(state: State<'_, AppState>, id: String) -> AppResult<()> {
    tutor::conversation_archive(&state.db, state.clock.as_ref(), &id)
}

#[tauri::command]
pub async fn message_list(state: State<'_, AppState>, conversation_id: String) -> AppResult<Vec<Message>> {
    tutor::messages(&state.db, &conversation_id)
}

#[tauri::command]
pub async fn tutor_send(app: AppHandle, state: State<'_, AppState>, ai: State<'_, AiState>, conversation_id: String, text: String, request_id: String) -> AppResult<SendResult> {
    valid_request_id(&request_id)?;
    let event = format!("ai://stream/{request_id}");
    let mut on_delta = |d: &str| {
        let _ = app.emit(&event, StreamDelta { delta: d });
    };
    tutor::send_with_state(&state.db, state.clock.as_ref(), &ai, &conversation_id, &text, &request_id, &mut on_delta).await
}
