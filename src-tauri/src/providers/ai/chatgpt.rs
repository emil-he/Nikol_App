//! ChatGPT plan provider: official Sign in with ChatGPT tokens + the documented
//! Responses endpoint (ADR-0006, docs/AI_INTEGRATION.md).
//!
//! * Tokens live only in the credential vault ([`TokenStore`]); an in-memory copy
//!   is cached behind a tokio mutex, which also serializes refreshes.
//! * Refresh happens proactively (2 min before expiry) with rotation; terminal
//!   refresh errors move the connection to `needs_reauth`.
//! * Structured output: try `text.format` json_schema; if the plan route reports
//!   `subscription_sharing_unsupported_capability`, remember that and fall back
//!   to schema-in-instructions + strict parsing/validation.
//! * There is no fallback to any paid API.

use super::prompts::{self, Template};
use super::schemas;
use super::token_store::TokenStore;
use super::{
    with_retries, Capabilities, CheatRequest, ChatRequest, EvaluationRequest, GenMeta, Generated, InventoryRequest, QuestionRequest, TaskRequest,
};
use crate::domain::ai_contracts::*;
use crate::domain::clock::SharedClock;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::providers::chatgpt::api::{self, tokio_util_cancel::CancelFlag, ResponseRequest};
use crate::providers::chatgpt::oauth::{self, TokenSet};
use rusqlite::params;
use serde::de::DeserializeOwned;
use std::sync::Arc;

const REFRESH_MARGIN_MS: i64 = 120_000;

pub struct ChatGptProvider {
    db: Arc<Db>,
    clock: SharedClock,
    pub store: Arc<dyn TokenStore>,
    api_base: String,
    token_url: String,
    cache: tokio::sync::Mutex<Option<TokenSet>>,
    /// The cached token set is newer than the vault (a save failed); retry the persist
    /// on the next access (review M7).
    persist_pending: std::sync::atomic::AtomicBool,
}

impl ChatGptProvider {
    pub fn new(db: Arc<Db>, clock: SharedClock, store: Arc<dyn TokenStore>) -> Self {
        Self::with_endpoints(db, clock, store, api::API_BASE.into(), oauth::TOKEN_URL.into())
    }

    /// Test constructor pointing at local fake endpoints.
    pub fn with_endpoints(db: Arc<Db>, clock: SharedClock, store: Arc<dyn TokenStore>, api_base: String, token_url: String) -> Self {
        Self { db, clock, store, api_base, token_url, cache: tokio::sync::Mutex::new(None), persist_pending: std::sync::atomic::AtomicBool::new(false) }
    }

    pub fn api_base(&self) -> &str {
        &self.api_base
    }

    pub fn capabilities(&self) -> Capabilities {
        let so = self
            .db
            .with(|c| Ok(c.query_row("SELECT structured_output FROM ai_connection WHERE id = 1", [], |r| r.get::<_, String>(0))?))
            .unwrap_or_else(|_| "unknown".into());
        Capabilities { provider: "chatgpt_plan".into(), streaming: true, structured_output: so, web_search: false, file_upload: false, is_demo: false }
    }

    /// Replace cached + stored tokens after sign-in.
    pub async fn install_tokens(&self, tokens: TokenSet) -> AppResult<()> {
        // Take the cache lock first so an in-flight refresh can't interleave and leave a
        // different account's tokens in the vault (review M7).
        let mut guard = self.cache.lock().await;
        self.store.save(&tokens)?;
        *guard = Some(tokens);
        self.persist_pending.store(false, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    pub async fn clear_tokens(&self) -> AppResult<Option<TokenSet>> {
        let mut guard = self.cache.lock().await;
        self.persist_pending.store(false, std::sync::atomic::Ordering::SeqCst);
        let current = match guard.take() {
            Some(t) => Some(t),
            None => self.store.load().ok().flatten(),
        };
        self.store.delete()?;
        Ok(current)
    }

    fn set_status(&self, status: &str, detail: Option<&str>) {
        let now = self.clock.now_ms();
        let _ = self.db.with(|c| {
            c.execute("UPDATE ai_connection SET status = ?1, status_detail = ?2, updated_at = ?3 WHERE id = 1", params![status, detail, now])?;
            Ok(())
        });
    }

    fn set_persist_warning(&self) {
        let _ = self.db.with(|c| {
            c.execute(
                "UPDATE ai_connection SET status_detail = ?1 WHERE id = 1",
                ["Your ChatGPT sign-in couldn't be saved to the system keychain. StudySpace keeps it for this session and will retry."],
            )?;
            Ok(())
        });
    }

    fn clear_persist_warning(&self) {
        let _ = self.db.with(|c| {
            c.execute("UPDATE ai_connection SET status_detail = NULL WHERE id = 1 AND status = 'connected'", [])?;
            Ok(())
        });
    }

    fn record_outcome<T>(&self, r: &AppResult<T>) {
        match r {
            Ok(_) => {
                let _ = self.db.with(|c| {
                    c.execute(
                        "UPDATE ai_connection SET status = 'connected', status_detail = NULL WHERE id = 1 AND status IN ('usage_limited','error')",
                        [],
                    )?;
                    Ok(())
                });
            }
            Err(e) => match e.code {
                ErrorCode::QuotaExhausted => self.set_status("usage_limited", Some(&e.message)),
                ErrorCode::NotEligible => self.set_status("not_eligible", Some(&e.message)),
                ErrorCode::AuthRequired | ErrorCode::PermissionDenied => self.set_status("needs_reauth", Some(&e.message)),
                _ => {}
            },
        }
    }

    /// Valid access token, refreshing (serialized) when near expiry.
    pub async fn access_token(&self, force_refresh: bool) -> AppResult<String> {
        let mut guard = self.cache.lock().await;
        if guard.is_none() {
            *guard = self.store.load()?;
        }
        if self.persist_pending.load(std::sync::atomic::Ordering::SeqCst) {
            if let Some(t) = guard.as_ref() {
                if self.store.save(t).is_ok() {
                    self.persist_pending.store(false, std::sync::atomic::Ordering::SeqCst);
                    self.clear_persist_warning();
                }
            }
        }
        let Some(current) = guard.clone() else {
            self.set_status("needs_reauth", Some("Not signed in."));
            return Err(AppError::new(ErrorCode::AuthRequired, "Connect ChatGPT in Settings to use AI features.").retryable(false));
        };
        let now = self.clock.now_ms();
        if !force_refresh && current.expires_at - now > REFRESH_MARGIN_MS {
            return Ok(current.access_token);
        }
        match oauth::refresh_at(&self.token_url, &current, now).await {
            Ok(next) => {
                // The old refresh token is now invalid server-side, so the rotated set
                // must win in memory even if the vault write fails (review M7).
                let token = next.access_token.clone();
                let save = self.store.save(&next);
                *guard = Some(next);
                if let Err(e) = save {
                    tracing::warn!("could not save rotated ChatGPT sign-in to the keychain; will retry: {}", e.message);
                    self.persist_pending.store(true, std::sync::atomic::Ordering::SeqCst);
                    self.set_persist_warning();
                }
                Ok(token)
            }
            Err(e) if e.code == ErrorCode::AuthRequired => {
                *guard = None;
                let _ = self.store.delete();
                self.set_status("needs_reauth", Some("Your ChatGPT sign-in expired. Reconnect to continue."));
                Err(e)
            }
            // Transient failure: keep credentials; use the current token if still valid.
            Err(e) if current.expires_at > now => {
                tracing::warn!("token refresh failed transiently: {}", e.message);
                Ok(current.access_token)
            }
            Err(e) => Err(e),
        }
    }

    pub fn model(&self) -> AppResult<String> {
        let m: Option<String> = self.db.with(|c| Ok(c.query_row("SELECT model FROM ai_connection WHERE id = 1", [], |r| r.get(0))?))?;
        m.ok_or_else(|| AppError::invalid("Choose a ChatGPT model in Settings › Connections."))
    }

    fn structured_mode(&self) -> String {
        self.capabilities().structured_output
    }

    fn set_structured_mode(&self, mode: &str) {
        let _ = self.db.with(|c| {
            c.execute("UPDATE ai_connection SET structured_output = ?1 WHERE id = 1", [mode])?;
            Ok(())
        });
    }

    /// One streamed call with a single auth retry (401 → forced refresh → retry once).
    async fn respond(&self, req: &ResponseRequest, cancel: &CancelFlag, on_delta: &mut (dyn FnMut(&str) + Send)) -> AppResult<String> {
        let token = self.access_token(false).await?;
        match api::stream_response_at(&self.api_base, &token, req, cancel, |d| on_delta(d)).await {
            Err(e) if e.code == ErrorCode::AuthRequired => {
                let token = self.access_token(true).await?;
                api::stream_response_at(&self.api_base, &token, req, cancel, |d| on_delta(d)).await.map(|o| o.text)
            }
            other => other.map(|o| o.text),
        }
    }

    pub async fn stream_chat(&self, req: &ChatRequest, cancel: &CancelFlag, on_delta: &mut (dyn FnMut(&str) + Send)) -> AppResult<Generated<String>> {
        let model = self.model()?;
        let mut input: Vec<(String, String)> = req.history.iter().map(|t| (t.role.clone(), t.text.clone())).collect();
        input.push(("user".into(), format!("{}\n\nStudent question:\n{}", req.context.data_block, req.message)));
        let rr = ResponseRequest { model: model.clone(), instructions: prompts::instructions(&prompts::TUTOR, &req.context), input, text_format: None };
        // No automatic retry once text has streamed (it would duplicate output).
        let r = self.respond(&rr, cancel, on_delta).await;
        self.record_outcome(&r);
        Ok(Generated { value: r?, meta: self.meta(&model, &prompts::TUTOR) })
    }

    fn meta(&self, model: &str, t: &Template) -> GenMeta {
        GenMeta { provider: "chatgpt_plan".into(), model: Some(model.into()), prompt_version: t.version.into(), is_demo: false }
    }

    /// Structured call: json_schema when supported, otherwise instruction-JSON with
    /// one parse retry. Retries transient failures with backoff.
    async fn structured<T: DeserializeOwned>(&self, t: &Template, ctx: &super::AiContext, name: &str, schema: serde_json::Value, input: String, cancel: &CancelFlag) -> AppResult<(T, String)> {
        let model = self.model()?;
        let base_instructions = prompts::instructions(t, ctx);
        let r = with_retries(3, cancel, |_| {
            let model = model.clone();
            let base_instructions = base_instructions.clone();
            let schema = schema.clone();
            let input = input.clone();
            async move {
                if self.structured_mode() != "unsupported" {
                    let rr = ResponseRequest {
                        model: model.clone(),
                        instructions: base_instructions.clone(),
                        input: vec![("user".into(), input.clone())],
                        text_format: Some(schemas::text_format(name, schema.clone())),
                    };
                    match self.respond(&rr, cancel, &mut |_| {}).await {
                        Ok(text) => {
                            if self.structured_mode() == "unknown" {
                                self.set_structured_mode("supported");
                            }
                            return parse_structured::<T>(&text);
                        }
                        Err(e) if is_unsupported_format(&e) => {
                            tracing::info!("json_schema output not supported with plan tokens; using instruction-JSON fallback");
                            self.set_structured_mode("unsupported");
                        }
                        Err(e) => return Err(e),
                    }
                }
                let rr = ResponseRequest {
                    model: model.clone(),
                    instructions: format!("{base_instructions}{}", prompts::json_only_suffix(&schema)),
                    input: vec![("user".into(), input.clone())],
                    text_format: None,
                };
                let text = self.respond(&rr, cancel, &mut |_| {}).await?;
                match parse_structured::<T>(&text) {
                    Ok(v) => Ok(v),
                    Err(_) => {
                        // One corrective retry for malformed JSON.
                        let mut rr2 = rr.clone();
                        rr2.input.push(("assistant".into(), text));
                        rr2.input.push(("user".into(), "That reply was not valid JSON for the schema. Reply again with only the JSON object.".into()));
                        let text2 = self.respond(&rr2, cancel, &mut |_| {}).await?;
                        parse_structured::<T>(&text2)
                    }
                }
            }
        })
        .await;
        self.record_outcome(&r);
        Ok((r?, model))
    }

    pub async fn generate_inventory(&self, req: &InventoryRequest, cancel: &CancelFlag) -> AppResult<Generated<InventoryProposal>> {
        let (v, model) = self.structured(&prompts::INVENTORY, &req.context, "inventory", schemas::inventory(), prompts::inventory_input(req), cancel).await?;
        Ok(Generated { value: v, meta: self.meta(&model, &prompts::INVENTORY) })
    }

    pub async fn generate_questions(&self, req: &QuestionRequest, cancel: &CancelFlag) -> AppResult<Generated<QuestionBatch>> {
        let (v, model) = self.structured(&prompts::EXAMINER_GENERATE, &req.context, "question_batch", schemas::question_batch(), prompts::question_input(req), cancel).await?;
        Ok(Generated { value: v, meta: self.meta(&model, &prompts::EXAMINER_GENERATE) })
    }

    pub async fn evaluate_answer(&self, req: &EvaluationRequest, cancel: &CancelFlag) -> AppResult<Generated<EvaluationDraft>> {
        let (v, model) = self.structured(&prompts::EXAMINER_GRADE, &req.context, "evaluation", schemas::evaluation(), prompts::evaluation_input(req), cancel).await?;
        Ok(Generated { value: v, meta: self.meta(&model, &prompts::EXAMINER_GRADE) })
    }

    pub async fn propose_tasks(&self, req: &TaskRequest, cancel: &CancelFlag) -> AppResult<Generated<TaskProposalBatch>> {
        let (v, model) = self.structured(&prompts::PLANNER, &req.context, "task_breakdown", schemas::tasks(), prompts::task_input(req), cancel).await?;
        Ok(Generated { value: v, meta: self.meta(&model, &prompts::PLANNER) })
    }

    pub async fn propose_cheat_entry(&self, req: &CheatRequest, cancel: &CancelFlag) -> AppResult<Generated<CheatEntryProposal>> {
        let (v, model) = self.structured(&prompts::CHEATSHEET, &req.context, "cheat_entry", schemas::cheat_entry(), prompts::cheat_input(req), cancel).await?;
        Ok(Generated { value: v, meta: self.meta(&model, &prompts::CHEATSHEET) })
    }
}

fn is_unsupported_format(e: &AppError) -> bool {
    let code = e.details.as_ref().and_then(|d| d.get("providerCode")).and_then(|c| c.as_str()).unwrap_or("");
    let param = e.details.as_ref().and_then(|d| d.get("param")).and_then(|c| c.as_str()).unwrap_or("");
    code == "subscription_sharing_unsupported_capability" && (param.is_empty() || param.starts_with("text"))
}

/// Parse model text into a contract type (tolerates code fences / surrounding prose).
pub fn parse_structured<T: DeserializeOwned>(text: &str) -> AppResult<T> {
    let json = extract_json_object(text).ok_or_else(|| AppError::new(ErrorCode::ProviderError, "The AI reply did not contain the expected data.").retryable(false))?;
    serde_json::from_str(json).map_err(|e| AppError::new(ErrorCode::ProviderError, format!("The AI reply had an unexpected format: {e}")).retryable(false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::providers::ai::token_store::{MemoryStore, TokenStore};
    use crate::providers::ai::AiContext;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Minimal fake OpenAI server. `handler(path, body) -> (status, content_type, body)`.
    async fn fake_server<F>(handler: F) -> String
    where
        F: Fn(&str, &str) -> (u16, &'static str, String) + Send + Sync + 'static,
    {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handler = Arc::new(handler);
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let h = handler.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 8192];
                    loop {
                        let n = sock.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        let s = String::from_utf8_lossy(&buf).to_string();
                        if let Some(idx) = s.find("\r\n\r\n") {
                            let len = s.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                            if buf.len() >= idx + 4 + len {
                                break;
                            }
                        }
                    }
                    let s = String::from_utf8_lossy(&buf).to_string();
                    let path = s.split_whitespace().nth(1).unwrap_or("").to_string();
                    let body = s.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                    let (status, ct, out) = h(&path, &body);
                    let resp = format!("HTTP/1.1 {status} X\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len());
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn sse(text: &str) -> String {
        let delta = serde_json::json!({ "type": "response.output_text.delta", "delta": text });
        format!("event: response.output_text.delta\ndata: {delta}\n\nevent: response.completed\ndata: {{\"type\":\"response.completed\"}}\n\n")
    }

    fn setup(base: &str, expires_in_ms: i64) -> (ChatGptProvider, Arc<MemoryStore>) {
        let db = Arc::new(Db::open_in_memory().unwrap());
        db.with(|c| {
            c.execute("INSERT INTO ai_connection(id, provider, status, plan_usage_enabled, model, updated_at) VALUES (1, 'chatgpt_plan', 'connected', 1, 'gpt-test', 0)", [])?;
            Ok(())
        })
        .unwrap();
        let clock = Arc::new(FixedClock::new(1_000_000));
        let store = Arc::new(MemoryStore::default());
        store
            .save(&TokenSet { access_token: "A1".into(), refresh_token: Some("R1".into()), id_token: None, expires_at: 1_000_000 + expires_in_ms, scope: oauth::SCOPES.into(), client_id: "oaiapp_x".into() })
            .unwrap();
        let p = ChatGptProvider::with_endpoints(db, clock, store.clone(), format!("{base}/v1"), format!("{base}/oauth/token"));
        (p, store)
    }

    #[tokio::test]
    async fn refresh_rotates_tokens_before_expiry_and_persists_them() {
        let refreshes = Arc::new(AtomicUsize::new(0));
        let r2 = refreshes.clone();
        let base = fake_server(move |path, body| {
            if path == "/oauth/token" {
                assert!(body.contains("grant_type=refresh_token") && body.contains("refresh_token=R1"));
                r2.fetch_add(1, Ordering::SeqCst);
                (200, "application/json", r#"{"access_token":"A2","refresh_token":"R2","expires_in":3600,"scope":"openid chatgpt.tokens.use.direct"}"#.into())
            } else {
                (404, "text/plain", String::new())
            }
        })
        .await;
        let (p, store) = setup(&base, 60_000); // expires within the 2-minute margin
        assert_eq!(p.access_token(false).await.unwrap(), "A2");
        assert_eq!(store.load().unwrap().unwrap().refresh_token.as_deref(), Some("R2"));
        // cached now; no second refresh
        assert_eq!(p.access_token(false).await.unwrap(), "A2");
        assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn terminal_refresh_error_requires_reauth() {
        let base = fake_server(|_, _| (400, "application/json", r#"{"error":"refresh_token_reused"}"#.into())).await;
        let (p, store) = setup(&base, 0);
        let e = p.access_token(false).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::AuthRequired);
        assert!(store.load().unwrap().is_none());
        assert_eq!(p.db.with(|c| Ok(c.query_row("SELECT status FROM ai_connection", [], |r| r.get::<_, String>(0))?)).unwrap(), "needs_reauth");
    }

    #[tokio::test]
    async fn structured_output_falls_back_when_json_schema_unsupported() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let base = fake_server(move |path, body| {
            assert_eq!(path, "/v1/responses");
            assert!(body.contains("\"store\":false") && body.contains("\"stream\":true"));
            c2.fetch_add(1, Ordering::SeqCst);
            if body.contains("json_schema") {
                (400, "application/json", r#"{"error":{"code":"subscription_sharing_unsupported_capability","param":"text.format"}}"#.into())
            } else {
                (200, "text/event-stream", sse("```json\n{\"schemaVersion\":1,\"tasks\":[{\"title\":\"Read the brief\",\"completionCriteria\":\"done\",\"taskType\":\"reading\",\"estimateMinutes\":30}]}\n```"))
            }
        })
        .await;
        let (p, _) = setup(&base, 3_600_000);
        let req = TaskRequest { request_id: "t".into(), context: AiContext::default(), title: "Essay".into(), instructions: String::new(), rubric: String::new(), due_description: "Fri".into() };
        let out = p.propose_tasks(&req, &CancelFlag::new()).await.unwrap();
        assert_eq!(out.value.tasks[0].task_type, "reading");
        assert!(!out.meta.is_demo);
        assert_eq!(p.capabilities().structured_output, "unsupported");
        // Second call skips the json_schema attempt entirely.
        let before = calls.load(Ordering::SeqCst);
        p.propose_tasks(&req, &CancelFlag::new()).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst) - before, 1);
    }

    #[tokio::test]
    async fn usage_limit_marks_connection_and_is_not_retried() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let base = fake_server(move |_, _| {
            c2.fetch_add(1, Ordering::SeqCst);
            (200, "text/event-stream", "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}\n\n".into())
        })
        .await;
        let (p, _) = setup(&base, 3_600_000);
        let req = ChatRequest { request_id: "c".into(), context: AiContext::default(), history: vec![], message: "hi".into() };
        let e = p.stream_chat(&req, &CancelFlag::new(), &mut |_| {}).await.unwrap_err();
        assert_eq!(e.code, ErrorCode::QuotaExhausted);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(p.db.with(|c| Ok(c.query_row("SELECT status FROM ai_connection", [], |r| r.get::<_, String>(0))?)).unwrap(), "usage_limited");
    }

    /// Review M6: a 401 whose body carries an unrecognised error code must still be
    /// treated as an auth failure: refresh once and retry, not three retries with the
    /// dead token.
    #[tokio::test]
    async fn unauthorized_with_error_code_triggers_refresh_and_one_retry() {
        let refreshed = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(AtomicUsize::new(0));
        let (r2, c2) = (refreshed.clone(), calls.clone());
        let base = fake_server(move |path, _| {
            if path == "/oauth/token" {
                r2.fetch_add(1, Ordering::SeqCst);
                return (200, "application/json", r#"{"access_token":"A2","refresh_token":"R2","expires_in":3600,"scope":"openid chatgpt.tokens.use.direct"}"#.into());
            }
            c2.fetch_add(1, Ordering::SeqCst);
            if r2.load(Ordering::SeqCst) == 0 {
                (401, "application/json", r#"{"error":{"code":"token_expired","message":"expired"}}"#.into())
            } else {
                (200, "text/event-stream", sse("hello"))
            }
        })
        .await;
        let (p, store) = setup(&base, 3_600_000);
        let req = ChatRequest { request_id: "c".into(), context: AiContext::default(), history: vec![], message: "hi".into() };
        let out = p.stream_chat(&req, &CancelFlag::new(), &mut |_| {}).await.unwrap();
        assert_eq!(out.value, "hello");
        assert_eq!(refreshed.load(Ordering::SeqCst), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 2, "one failed call, one retry after refresh");
        assert_eq!(store.load().unwrap().unwrap().access_token, "A2");
    }

    /// A keychain that fails the first `fail_saves` writes (e.g. locked keychain).
    struct FlakyStore {
        inner: MemoryStore,
        fail_saves: AtomicUsize,
    }
    impl TokenStore for FlakyStore {
        fn load(&self) -> AppResult<Option<TokenSet>> {
            self.inner.load()
        }
        fn save(&self, t: &TokenSet) -> AppResult<()> {
            if self.fail_saves.load(Ordering::SeqCst) > 0 {
                self.fail_saves.fetch_sub(1, Ordering::SeqCst);
                return Err(AppError::storage("keychain locked"));
            }
            self.inner.save(t)
        }
        fn delete(&self) -> AppResult<()> {
            self.inner.delete()
        }
    }

    /// Review M7: if saving the rotated token set fails, the new refresh token must stay
    /// in memory (the old one is now invalid server-side) and be persisted on the next
    /// opportunity, never reusing the old refresh token.
    #[tokio::test]
    async fn rotated_tokens_survive_a_failed_keychain_save() {
        let refreshes = Arc::new(AtomicUsize::new(0));
        let r2 = refreshes.clone();
        let base = fake_server(move |path, body| {
            assert_eq!(path, "/oauth/token");
            assert!(body.contains("refresh_token=R1"), "the old refresh token must never be reused");
            r2.fetch_add(1, Ordering::SeqCst);
            (200, "application/json", r#"{"access_token":"A2","refresh_token":"R2","expires_in":3600,"scope":"openid chatgpt.tokens.use.direct"}"#.into())
        })
        .await;
        let db = Arc::new(Db::open_in_memory().unwrap());
        db.with(|c| {
            c.execute("INSERT INTO ai_connection(id, provider, status, plan_usage_enabled, model, updated_at) VALUES (1, 'chatgpt_plan', 'connected', 1, 'gpt-test', 0)", [])?;
            Ok(())
        })
        .unwrap();
        let clock = Arc::new(FixedClock::new(1_000_000));
        let store = Arc::new(FlakyStore { inner: MemoryStore::default(), fail_saves: AtomicUsize::new(0) });
        store
            .save(&TokenSet { access_token: "A1".into(), refresh_token: Some("R1".into()), id_token: None, expires_at: 1_000_000 + 60_000, scope: oauth::SCOPES.into(), client_id: "oaiapp_x".into() })
            .unwrap();
        store.fail_saves.store(1, Ordering::SeqCst);
        let p = ChatGptProvider::with_endpoints(db, clock, store.clone(), format!("{base}/v1"), format!("{base}/oauth/token"));
        // Refresh succeeds, the save fails: the new token is still used.
        assert_eq!(p.access_token(false).await.unwrap(), "A2");
        assert_eq!(store.load().unwrap().unwrap().refresh_token.as_deref(), Some("R1"), "save failed");
        // Next call retries the persist (no second refresh).
        assert_eq!(p.access_token(false).await.unwrap(), "A2");
        assert_eq!(store.load().unwrap().unwrap().refresh_token.as_deref(), Some("R2"));
        assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn parse_structured_rejects_prose() {
        assert!(parse_structured::<TaskProposalBatch>("Sure! I can't do that.").is_err());
    }
}
