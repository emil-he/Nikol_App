//! Plan-authorized inference via the documented Responses endpoint
//! (https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference).
//!
//! Preview constraints honoured here: `store: false` and `stream: true` on every
//! request; no `temperature`, `max_output_tokens`, `metadata`, `user`,
//! `previous_response_id` or system-role messages (we use `instructions`);
//! success only after `response.completed`.

use crate::error::{AppError, AppResult, ErrorCode};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio_util_cancel::CancelFlag;

pub const API_BASE: &str = "https://api.openai.com/v1";
pub const MODELS_URL: &str = "https://api.openai.com/v1/models";
pub const RESPONSES_URL: &str = "https://api.openai.com/v1/responses";

/// Minimal cooperative cancellation flag (avoids an extra dependency).
pub mod tokio_util_cancel {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[derive(Clone, Default, Debug)]
    pub struct CancelFlag(Arc<AtomicBool>);
    impl CancelFlag {
        pub fn new() -> Self {
            Self::default()
        }
        pub fn cancel(&self) {
            self.0.store(true, Ordering::SeqCst)
        }
        pub fn is_cancelled(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub slug: String,
    pub display_name: String,
}

fn http(timeout_s: u64) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_s))
        .user_agent(concat!("StudySpace/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}

/// List models available to the signed-in account (`visibility == "list"`).
pub async fn list_models(access_token: &str) -> AppResult<Vec<ModelInfo>> {
    list_models_at(API_BASE, access_token).await
}

/// As [`list_models`] against an explicit API base (tests use a local fake server).
pub async fn list_models_at(base: &str, access_token: &str) -> AppResult<Vec<ModelInfo>> {
    let resp = http(30)
        .get(format!("{base}/models"))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| AppError::new(ErrorCode::Offline, format!("Could not reach OpenAI: {}", e.without_url())))?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
    if !status.is_success() {
        return Err(map_http_error(status.as_u16(), &body));
    }
    let arr = body.get("models").or_else(|| body.get("data")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for m in arr {
        let visible = m.get("visibility").and_then(|v| v.as_str()).map(|v| v == "list").unwrap_or(true);
        let slug = m.get("slug").or_else(|| m.get("id")).and_then(|v| v.as_str());
        if let (true, Some(slug)) = (visible, slug) {
            let display = m.get("display_name").and_then(|v| v.as_str()).unwrap_or(slug);
            out.push(ModelInfo { slug: slug.to_string(), display_name: display.to_string() });
        }
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct ResponseRequest {
    pub model: String,
    pub instructions: String,
    /// Conversation turns as (role, text) where role is "user" | "assistant" | "developer".
    pub input: Vec<(String, String)>,
    /// Optional `text.format` (e.g. a json_schema). Support with plan tokens is probed at runtime.
    pub text_format: Option<serde_json::Value>,
}

impl ResponseRequest {
    pub fn to_body(&self) -> serde_json::Value {
        let input: Vec<serde_json::Value> = self
            .input
            .iter()
            .map(|(role, text)| {
                let kind = if role == "assistant" { "output_text" } else { "input_text" };
                serde_json::json!({ "type": "message", "role": role, "content": [{ "type": kind, "text": text }] })
            })
            .collect();
        let mut body = serde_json::json!({
            "model": self.model,
            "instructions": self.instructions,
            "input": input,
            "store": false,
            "stream": true,
        });
        if let Some(f) = &self.text_format {
            body["text"] = serde_json::json!({ "format": f });
        }
        body
    }
}

#[derive(Debug, Clone)]
pub struct ResponseOutcome {
    pub text: String,
    pub completed: bool,
}

/// Stream a response. `on_delta` receives text increments. Returns the full text
/// only if `response.completed` arrived; any other ending is an error.
pub async fn stream_response(
    access_token: &str,
    req: &ResponseRequest,
    cancel: &CancelFlag,
    on_delta: impl FnMut(&str),
) -> AppResult<ResponseOutcome> {
    stream_response_at(API_BASE, access_token, req, cancel, on_delta).await
}

/// As [`stream_response`] against an explicit API base.
pub async fn stream_response_at(
    base: &str,
    access_token: &str,
    req: &ResponseRequest,
    cancel: &CancelFlag,
    mut on_delta: impl FnMut(&str),
) -> AppResult<ResponseOutcome> {
    let resp = http(300)
        .post(format!("{base}/responses"))
        .bearer_auth(access_token)
        .json(&req.to_body())
        .send()
        .await
        .map_err(|e| AppError::new(ErrorCode::Offline, format!("Could not reach OpenAI: {}", e.without_url())))?;
    let status = resp.status();
    if !status.is_success() {
        let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
        return Err(map_http_error(status.as_u16(), &body));
    }
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut text = String::new();
    while let Some(chunk) = stream.next().await {
        if cancel.is_cancelled() {
            return Err(AppError::new(ErrorCode::Cancelled, "Cancelled."));
        }
        let chunk = chunk.map_err(|e| AppError::new(ErrorCode::Offline, format!("The response stream was interrupted: {}", e.without_url())))?;
        buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(idx) = buf.find("\n\n") {
            let raw = buf[..idx].to_string();
            buf.drain(..idx + 2);
            if let Some(ev) = parse_sse_event(&raw) {
                match handle_event(&ev, &mut text, &mut on_delta)? {
                    EventResult::Continue => {}
                    EventResult::Completed => return Ok(ResponseOutcome { text, completed: true }),
                }
            }
        }
    }
    Err(AppError::new(ErrorCode::ProviderError, "The response ended before it was complete.").retryable(true))
}

#[derive(Debug, PartialEq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

pub fn parse_sse_event(raw: &str) -> Option<SseEvent> {
    let mut event = None;
    let mut data = String::new();
    for line in raw.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(v) = line.strip_prefix("event:") {
            event = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(v.strip_prefix(' ').unwrap_or(v));
        }
    }
    if data.is_empty() && event.is_none() {
        None
    } else {
        Some(SseEvent { event, data })
    }
}

#[derive(Debug, PartialEq)]
enum EventResult {
    Continue,
    Completed,
}

fn handle_event(ev: &SseEvent, text: &mut String, on_delta: &mut impl FnMut(&str)) -> AppResult<EventResult> {
    if ev.data == "[DONE]" {
        return Ok(EventResult::Continue);
    }
    let v: serde_json::Value = serde_json::from_str(&ev.data).unwrap_or(serde_json::Value::Null);
    let kind = v.get("type").and_then(|t| t.as_str()).map(String::from).or_else(|| ev.event.clone()).unwrap_or_default();
    match kind.as_str() {
        "response.output_text.delta" => {
            if let Some(d) = v.get("delta").and_then(|d| d.as_str()) {
                text.push_str(d);
                on_delta(d);
            }
            Ok(EventResult::Continue)
        }
        "response.completed" => Ok(EventResult::Completed),
        "response.failed" | "error" => {
            let err = v.pointer("/response/error").or_else(|| v.get("error")).cloned().unwrap_or(serde_json::Value::Null);
            Err(map_error_code(
                err.get("code").and_then(|c| c.as_str()).unwrap_or("provider_error"),
                err.get("param").and_then(|c| c.as_str()),
                err.get("message").and_then(|c| c.as_str()),
            ))
        }
        "response.incomplete" => Err(AppError::new(ErrorCode::ProviderError, "The model stopped before finishing its answer.").retryable(true)),
        _ => Ok(EventResult::Continue),
    }
}

/// Map documented admission errors / error codes to app errors (errors-and-recovery page).
pub fn map_error_code(code: &str, param: Option<&str>, message: Option<&str>) -> AppError {
    let detail = serde_json::json!({ "providerCode": code, "param": param });
    let e = match code {
        "subscription_sharing_user_not_eligible" => AppError::new(
            ErrorCode::NotEligible,
            "This ChatGPT account isn't eligible to use its plan in StudySpace. Local features keep working.",
        )
        .retryable(false),
        "subscription_sharing_usage_limit_exceeded" => AppError::new(
            ErrorCode::QuotaExhausted,
            "Your ChatGPT plan usage limit for StudySpace has been reached. Manage usage in ChatGPT settings.",
        )
        .retryable(false),
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => {
            AppError::new(ErrorCode::ProviderError, "ChatGPT plan usage is temporarily unavailable. Try again shortly.").retryable(true)
        }
        "subscription_sharing_unsupported_capability" => AppError::new(
            ErrorCode::ProviderError,
            format!("A request feature isn't supported with ChatGPT plan usage ({}).", param.unwrap_or("unknown")),
        )
        .retryable(false),
        "subscription_sharing_invalid_user" => AppError::new(ErrorCode::AuthRequired, "Sign in to ChatGPT again.").retryable(false),
        "subscription_sharing_route_not_supported" | "chatpass_v2_scope_not_authorized" | "chatpass_v2_invalid_authorization_context" => {
            AppError::new(ErrorCode::PermissionDenied, "StudySpace isn't authorized for ChatGPT plan usage. Reconnect and approve plan usage.")
                .retryable(false)
        }
        _ => AppError::new(ErrorCode::ProviderError, format!("The AI request failed{}", message.map(|m| format!(": {m}")).unwrap_or_default())),
    };
    e.with_details(detail)
}

fn map_http_error(status: u16, body: &serde_json::Value) -> AppError {
    // The HTTP status decides the error class for auth/permission/quota responses; a
    // documented body code only refines it (review M6). Otherwise an unknown code on a
    // 401 would become a retryable provider error and the token would never refresh.
    let from_code = body
        .pointer("/error/code")
        .and_then(|c| c.as_str())
        .map(|code| map_error_code(code, body.pointer("/error/param").and_then(|c| c.as_str()), body.pointer("/error/message").and_then(|c| c.as_str())));
    let refine = |accept: &[ErrorCode]| from_code.clone().filter(|e| accept.contains(&e.code));
    let mapped = match status {
        401 => refine(&[ErrorCode::AuthRequired]),
        403 => refine(&[ErrorCode::NotEligible, ErrorCode::PermissionDenied]),
        429 => refine(&[ErrorCode::QuotaExhausted]),
        _ => from_code.clone(),
    };
    if let Some(e) = mapped {
        return e;
    }
    let detail = body.pointer("/error/code").and_then(|c| c.as_str()).map(String::from);
    match status {
        401 => AppError::new(ErrorCode::AuthRequired, "ChatGPT sign-in was not accepted. Reconnect to continue.").retryable(false),
        403 => AppError::new(ErrorCode::PermissionDenied, "ChatGPT plan usage isn't available for this account or region.").retryable(false),
        429 => AppError::new(ErrorCode::QuotaExhausted, "ChatGPT plan usage limit reached.").retryable(false),
        503 => AppError::new(ErrorCode::ProviderError, "ChatGPT plan usage is temporarily unavailable.").retryable(true),
        _ => AppError::new(ErrorCode::ProviderError, format!("The AI service returned HTTP {status}.")).retryable(status >= 500),
    }
    .with_details(serde_json::json!({ "httpStatus": status, "providerCode": detail }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review M6: the HTTP status decides the error class for 401/403; the body code
    /// only refines it.
    #[test]
    fn status_401_and_403_win_over_unknown_body_codes() {
        let body = serde_json::json!({ "error": { "code": "token_expired", "message": "x" } });
        let e = map_http_error(401, &body);
        assert_eq!(e.code, ErrorCode::AuthRequired);
        assert!(!e.retryable);
        let e = map_http_error(403, &serde_json::json!({ "error": { "code": "something_new" } }));
        assert_eq!(e.code, ErrorCode::PermissionDenied);
        // Known specific codes keep their meaning.
        let e = map_http_error(403, &serde_json::json!({ "error": { "code": "subscription_sharing_user_not_eligible" } }));
        assert_eq!(e.code, ErrorCode::NotEligible);
        let e = map_http_error(429, &serde_json::json!({ "error": { "code": "subscription_sharing_usage_limit_exceeded" } }));
        assert_eq!(e.code, ErrorCode::QuotaExhausted);
    }

    #[test]
    fn request_body_honours_preview_constraints() {
        let r = ResponseRequest { model: "m".into(), instructions: "be brief".into(), input: vec![("user".into(), "hi".into())], text_format: None };
        let b = r.to_body();
        assert_eq!(b["store"], false);
        assert_eq!(b["stream"], true);
        for forbidden in ["temperature", "max_output_tokens", "metadata", "user", "previous_response_id", "top_p"] {
            assert!(b.get(forbidden).is_none(), "{forbidden} must not be sent");
        }
        assert!(b["input"].as_array().unwrap().iter().all(|m| m["role"] != "system"));
    }

    #[test]
    fn sse_stream_requires_completed_event() {
        let mut text = String::new();
        let mut deltas = vec![];
        let ev = parse_sse_event("event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"Hel\"}").unwrap();
        assert_eq!(handle_event(&ev, &mut text, &mut |d: &str| deltas.push(d.to_string())).unwrap(), EventResult::Continue);
        let ev = parse_sse_event("data: {\"type\":\"response.output_text.delta\",\"delta\":\"lo\"}").unwrap();
        handle_event(&ev, &mut text, &mut |d: &str| deltas.push(d.to_string())).unwrap();
        assert_eq!(text, "Hello");
        let done = parse_sse_event("event: response.completed\ndata: {\"type\":\"response.completed\"}").unwrap();
        assert_eq!(handle_event(&done, &mut text, &mut |_: &str| {}).unwrap(), EventResult::Completed);
    }

    #[test]
    fn usage_limit_maps_to_quota_without_retry() {
        let ev = parse_sse_event(
            "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}",
        )
        .unwrap();
        let err = handle_event(&ev, &mut String::new(), &mut |_: &str| {}).unwrap_err();
        assert_eq!(err.code, ErrorCode::QuotaExhausted);
        assert!(!err.retryable);
        assert_eq!(map_http_error(503, &serde_json::Value::Null).retryable, true);
    }
}
