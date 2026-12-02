//! AI provider abstraction (spec §6.2).
//!
//! Two providers implement the same operations:
//! * [`chatgpt::ChatGptProvider`] — official Sign in with ChatGPT plan usage.
//! * [`mock::MockProvider`] — deterministic, clearly labelled **Demo** output used
//!   when no ChatGPT account is connected, and in tests (with failure injection).
//!
//! Dispatch is an enum (no async-trait dependency). There is deliberately no
//! paid API-key provider: it would need explicit owner authorization (ADR-0006).
//! Providers only *propose* content; callers validate with `domain::ai_contracts`
//! and perform any writes themselves. Model output can never trigger an action.

pub mod chatgpt;
pub mod mock;
pub mod prompts;
pub mod schemas;
pub mod token_store;

use crate::domain::ai_contracts::{
    ChoiceDraft, CheatEntryProposal, EvaluationDraft, Evidence, InventoryProposal, QuestionBatch, RubricItemDraft, TaskProposalBatch,
};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Provenance recorded with every AI output.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenMeta {
    /// "chatgpt_plan" | "mock"
    pub provider: String,
    pub model: Option<String>,
    pub prompt_version: String,
    pub is_demo: bool,
}

#[derive(Debug, Clone)]
pub struct Generated<T> {
    pub value: T,
    pub meta: GenMeta,
}

/// Assembled, policy-checked context (see `services::ai_context`).
#[derive(Debug, Clone, Default)]
pub struct AiContext {
    /// Behavioural instructions (preferences, course instructions, policy rules, untrusted-data warning).
    pub instructions: String,
    /// Delimited, labelled evidence block (untrusted data).
    pub data_block: String,
    pub evidence: Vec<Evidence>,
    /// "strict" | "exam_only" | "general"
    pub policy: String,
    pub course_label: String,
}

#[derive(Debug, Clone)]
pub struct ChatTurn {
    /// "user" | "assistant"
    pub role: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub request_id: String,
    pub context: AiContext,
    pub history: Vec<ChatTurn>,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct InventoryRequest {
    pub request_id: String,
    pub context: AiContext,
    pub max_topics: usize,
    pub existing_titles: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct QuestionRequest {
    pub request_id: String,
    pub context: AiContext,
    pub count: usize,
    /// Allowed question types (subset of written/mcq/case/calculation).
    pub question_types: Vec<String>,
    /// (topic id, title) the questions may target.
    pub topics: Vec<(String, String)>,
    /// e.g. "definitions", "comparisons", … (round focus).
    pub focus: String,
    pub max_points: f64,
    pub difficulty: Option<i64>,
    /// Questions already asked (to avoid repeats).
    pub avoid: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct EvaluationRequest {
    pub request_id: String,
    pub context: AiContext,
    pub question_text: String,
    pub question_type: String,
    pub rubric: Vec<RubricItemDraft>,
    pub choices: Vec<ChoiceDraft>,
    pub correct_choice_ids: Vec<String>,
    pub answer_text: String,
    pub selected_choice_ids: Vec<String>,
    pub max_points: f64,
}

#[derive(Debug, Clone)]
pub struct TaskRequest {
    pub request_id: String,
    pub context: AiContext,
    pub title: String,
    pub instructions: String,
    pub rubric: String,
    pub due_description: String,
}

#[derive(Debug, Clone)]
pub struct CheatRequest {
    pub request_id: String,
    pub context: AiContext,
    /// Material to condense (feedback, chat excerpt, question + answer).
    pub material: String,
    pub hint_title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub provider: String,
    pub streaming: bool,
    /// "unknown" | "supported" | "unsupported"
    pub structured_output: String,
    pub web_search: bool,
    pub file_upload: bool,
    pub is_demo: bool,
}

/// Failure modes the mock can simulate (tests and T06).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InjectedFailure {
    Quota,
    Offline,
    InvalidOutput,
}

#[derive(Clone)]
pub enum Provider {
    Mock(mock::MockProvider),
    ChatGpt(Arc<chatgpt::ChatGptProvider>),
}

impl Provider {
    pub fn is_demo(&self) -> bool {
        matches!(self, Provider::Mock(_))
    }

    pub fn capabilities(&self) -> Capabilities {
        match self {
            Provider::Mock(_) => Capabilities {
                provider: "mock".into(),
                streaming: true,
                structured_output: "supported".into(),
                web_search: false,
                file_upload: false,
                is_demo: true,
            },
            Provider::ChatGpt(p) => p.capabilities(),
        }
    }

    pub async fn stream_chat(&self, req: &ChatRequest, cancel: &CancelFlag, on_delta: &mut (dyn FnMut(&str) + Send)) -> AppResult<Generated<String>> {
        match self {
            Provider::Mock(m) => m.stream_chat(req, cancel, on_delta).await,
            Provider::ChatGpt(p) => p.stream_chat(req, cancel, on_delta).await,
        }
    }

    pub async fn generate_inventory(&self, req: &InventoryRequest, cancel: &CancelFlag) -> AppResult<Generated<InventoryProposal>> {
        match self {
            Provider::Mock(m) => m.generate_inventory(req),
            Provider::ChatGpt(p) => p.generate_inventory(req, cancel).await,
        }
    }

    pub async fn generate_questions(&self, req: &QuestionRequest, cancel: &CancelFlag) -> AppResult<Generated<QuestionBatch>> {
        match self {
            Provider::Mock(m) => m.generate_questions(req),
            Provider::ChatGpt(p) => p.generate_questions(req, cancel).await,
        }
    }

    pub async fn evaluate_answer(&self, req: &EvaluationRequest, cancel: &CancelFlag) -> AppResult<Generated<EvaluationDraft>> {
        match self {
            Provider::Mock(m) => m.evaluate_answer(req),
            Provider::ChatGpt(p) => p.evaluate_answer(req, cancel).await,
        }
    }

    pub async fn propose_tasks(&self, req: &TaskRequest, cancel: &CancelFlag) -> AppResult<Generated<TaskProposalBatch>> {
        match self {
            Provider::Mock(m) => m.propose_tasks(req),
            Provider::ChatGpt(p) => p.propose_tasks(req, cancel).await,
        }
    }

    pub async fn propose_cheat_entry(&self, req: &CheatRequest, cancel: &CancelFlag) -> AppResult<Generated<CheatEntryProposal>> {
        match self {
            Provider::Mock(m) => m.propose_cheat_entry(req),
            Provider::ChatGpt(p) => p.propose_cheat_entry(req, cancel).await,
        }
    }
}

/// Retry an operation on *retryable* errors only, with bounded exponential
/// backoff and jitter (spec §6.2). Non-retryable errors (quota, eligibility,
/// auth, invalid input) return immediately.
pub async fn with_retries<T, F, Fut>(max_attempts: u32, cancel: &CancelFlag, mut op: F) -> AppResult<T>
where
    F: FnMut(u32) -> Fut,
    Fut: std::future::Future<Output = AppResult<T>>,
{
    let mut attempt = 0;
    loop {
        if cancel.is_cancelled() {
            return Err(AppError::new(ErrorCode::Cancelled, "Cancelled."));
        }
        match op(attempt).await {
            Ok(v) => return Ok(v),
            Err(e) if e.retryable && attempt + 1 < max_attempts && e.code != ErrorCode::Cancelled => {
                let base = 400u64 * 2u64.pow(attempt);
                let jitter = rand::random::<u64>() % (base / 2 + 1);
                tokio::time::sleep(Duration::from_millis(base + jitter)).await;
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

/// Process-wide AI state, managed by Tauri alongside `AppState`.
pub struct AiState {
    pub chatgpt: Arc<chatgpt::ChatGptProvider>,
    pub mock: mock::MockProvider,
    cancels: Mutex<HashMap<String, CancelFlag>>,
    pub connect_cancel: Mutex<Option<Arc<tokio::sync::Notify>>>,
}

impl AiState {
    pub fn new(chatgpt: Arc<chatgpt::ChatGptProvider>) -> Self {
        Self { chatgpt, mock: mock::MockProvider::default(), cancels: Mutex::new(HashMap::new()), connect_cancel: Mutex::new(None) }
    }

    /// The provider to use: ChatGPT whenever an account is connected with plan
    /// usage (its errors surface — there is no silent fallback), otherwise the
    /// clearly-labelled demo provider.
    pub fn active(&self, db: &Db) -> AppResult<Provider> {
        let (status, plan): (String, i64) =
            db.with(|c| Ok(c.query_row("SELECT status, plan_usage_enabled FROM ai_connection WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?))?;
        if status != "not_connected" && plan == 1 {
            Ok(Provider::ChatGpt(self.chatgpt.clone()))
        } else {
            Ok(Provider::Mock(self.mock.clone()))
        }
    }

    pub fn register_cancel(&self, request_id: &str) -> CancelFlag {
        let flag = CancelFlag::new();
        self.cancels.lock().unwrap_or_else(|p| p.into_inner()).insert(request_id.to_string(), flag.clone());
        flag
    }

    pub fn cancel(&self, request_id: &str) -> bool {
        match self.cancels.lock().unwrap_or_else(|p| p.into_inner()).get(request_id) {
            Some(f) => {
                f.cancel();
                true
            }
            None => false,
        }
    }

    pub fn finish(&self, request_id: &str) {
        self.cancels.lock().unwrap_or_else(|p| p.into_inner()).remove(request_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[tokio::test]
    async fn retries_only_retryable_errors() {
        let calls = Arc::new(AtomicU32::new(0));
        let c = calls.clone();
        let cancel = CancelFlag::new();
        let r: AppResult<()> = with_retries(3, &cancel, move |_| {
            let c = c.clone();
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                Err(AppError::new(ErrorCode::QuotaExhausted, "limit").retryable(false))
            }
        })
        .await;
        assert!(r.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1, "quota errors are never retried");

        let calls2 = Arc::new(AtomicU32::new(0));
        let c2 = calls2.clone();
        let r2: AppResult<u32> = with_retries(3, &cancel, move |attempt| {
            let c2 = c2.clone();
            async move {
                c2.fetch_add(1, Ordering::SeqCst);
                if attempt < 1 {
                    Err(AppError::new(ErrorCode::ProviderError, "busy").retryable(true))
                } else {
                    Ok(attempt)
                }
            }
        })
        .await;
        assert_eq!(r2.unwrap(), 1);
        assert_eq!(calls2.load(Ordering::SeqCst), 2);
    }
}
