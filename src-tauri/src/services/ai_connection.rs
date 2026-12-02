//! ChatGPT connection lifecycle: sign-in (system browser + loopback), status,
//! model selection and disconnect. Non-secret metadata lives in `ai_connection`;
//! tokens only in the credential vault (via the provider's token store).

use crate::domain::clock::Clock;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::providers::ai::chatgpt::ChatGptProvider;
use crate::providers::chatgpt::api::{self, ModelInfo};
use crate::providers::chatgpt::oauth;
use rusqlite::params;
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    /// "chatgpt_plan" when an account is connected, otherwise "mock".
    pub active_provider: String,
    /// not_connected | connected | needs_reauth | not_eligible | usage_limited | error
    pub status: String,
    pub status_detail: Option<String>,
    pub email: Option<String>,
    pub plan_usage_enabled: bool,
    pub model: Option<String>,
    pub models: Vec<ModelInfo>,
    pub structured_output: String,
    pub welcome_shown: bool,
    pub connected_at: Option<i64>,
    pub is_demo: bool,
}

pub fn status(db: &Db) -> AppResult<AiStatus> {
    db.with(|c| {
        let r = c.query_row(
            "SELECT status, status_detail, email, plan_usage_enabled, model, models_json, structured_output, welcome_shown, connected_at
             FROM ai_connection WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)? != 0,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)? != 0,
                    r.get::<_, Option<i64>>(8)?,
                ))
            },
        )?;
        let connected = r.0 != "not_connected" && r.3;
        Ok(AiStatus {
            active_provider: if connected { "chatgpt_plan".into() } else { "mock".into() },
            status: r.0,
            status_detail: r.1,
            email: r.2,
            plan_usage_enabled: r.3,
            model: r.4,
            models: serde_json::from_str(&r.5).unwrap_or_default(),
            structured_output: r.6,
            welcome_shown: r.7,
            connected_at: r.8,
            is_demo: !connected,
        })
    })
}

fn ids(db: &Db) -> AppResult<(Option<String>, Option<String>)> {
    db.with(|c| Ok(c.query_row("SELECT issued_client_id, host_id FROM ai_connection WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?))
}

/// Full sign-in flow. `open_browser` opens the authorize URL in the system
/// browser; `cancel` aborts the wait for the callback.
pub async fn connect(
    db: &Db,
    clock: &dyn Clock,
    provider: &ChatGptProvider,
    open_browser: impl Fn(&str) -> AppResult<()>,
    cancel: Arc<tokio::sync::Notify>,
) -> AppResult<AiStatus> {
    let (issued, host) = ids(db)?;
    let host_id = match host {
        Some(h) => h,
        None => {
            let h = oauth::new_host_id();
            db.with(|c| {
                c.execute("UPDATE ai_connection SET host_id = ?1 WHERE id = 1", [&h])?;
                Ok(())
            })?;
            h
        }
    };
    let (listener, port) = oauth::bind_loopback().await?;
    let req = oauth::build_authorize_request(issued.as_deref(), &host_id, port);
    open_browser(&req.url)?;
    let cb = tokio::select! {
        r = oauth::await_callback(listener, &req.state, Duration::from_secs(600)) => r?,
        _ = cancel.notified() => return Err(AppError::new(ErrorCode::Cancelled, "Sign-in was cancelled.")),
    };
    let client_id = match (&issued, &cb.issued_client_id) {
        (Some(saved), Some(returned)) if saved != returned => {
            return Err(AppError::new(ErrorCode::PermissionDenied, "The sign-in response belonged to a different app registration."));
        }
        (Some(saved), _) => saved.clone(),
        (None, Some(returned)) => returned.clone(),
        (None, None) => return Err(AppError::new(ErrorCode::ProviderError, "OpenAI did not return a client id for this app.")),
    };
    let now = clock.now_ms();
    let tokens = oauth::exchange_code(&client_id, &cb.code, &req.pkce.verifier, &req.redirect_uri, now).await?;
    let id_token = tokens.id_token.clone().ok_or_else(|| AppError::new(ErrorCode::PermissionDenied, "Sign-in did not return an identity token."))?;
    let identity = oauth::verify_id_token(&id_token, &client_id, &req.nonce).await?;
    let plan = tokens.has_plan_scope();
    let scopes = tokens.scope.clone();
    provider.install_tokens(tokens.clone()).await?;
    db.with(|c| {
        c.execute(
            "UPDATE ai_connection SET provider = 'chatgpt_plan', account_subject = ?1, email = ?2, issued_client_id = ?3, scopes = ?4,
                    plan_usage_enabled = ?5, status = 'connected', status_detail = ?6, connected_at = ?7, updated_at = ?7
             WHERE id = 1",
            params![
                identity.subject,
                identity.email,
                client_id,
                scopes,
                plan,
                if plan { None } else { Some("Signed in, but plan usage was not granted. Reconnect and allow StudySpace to use your ChatGPT plan.") },
                now
            ],
        )?;
        Ok(())
    })?;
    if plan {
        // Model list is helpful but not required for a successful connection.
        if let Err(e) = refresh_models(db, provider).await {
            tracing::warn!("model list unavailable after sign-in: {}", e.message);
        }
    }
    status(db)
}

pub async fn refresh_models(db: &Db, provider: &ChatGptProvider) -> AppResult<AiStatus> {
    let token = provider.access_token(false).await?;
    let models = api::list_models_at(provider.api_base(), &token).await?;
    let current: Option<String> = db.with(|c| Ok(c.query_row("SELECT model FROM ai_connection WHERE id = 1", [], |r| r.get(0))?))?;
    let model = match current {
        Some(m) if models.iter().any(|x| x.slug == m) => Some(m),
        _ => models.first().map(|m| m.slug.clone()),
    };
    db.with(|c| {
        c.execute("UPDATE ai_connection SET models_json = ?1, model = ?2 WHERE id = 1", params![serde_json::to_string(&models)?, model])?;
        Ok(())
    })?;
    status(db)
}

pub fn set_model(db: &Db, slug: &str) -> AppResult<AiStatus> {
    let s = status(db)?;
    if !s.models.iter().any(|m| m.slug == slug) {
        return Err(AppError::invalid("That model isn't available for this account. Refresh the model list."));
    }
    db.with(|c| {
        c.execute("UPDATE ai_connection SET model = ?1 WHERE id = 1", [slug])?;
        Ok(())
    })?;
    status(db)
}

pub fn mark_welcome_shown(db: &Db) -> AppResult<()> {
    db.with(|c| {
        c.execute("UPDATE ai_connection SET welcome_shown = 1 WHERE id = 1", [])?;
        Ok(())
    })
}

/// Disconnect: revoke the refresh token (best effort, retried), delete stored
/// tokens and reset the connection. The issued client id and host id are kept so
/// a later sign-in reuses the same app registration.
pub async fn disconnect(db: &Db, clock: &dyn Clock, provider: &ChatGptProvider) -> AppResult<AiStatus> {
    let tokens = provider.clear_tokens().await?;
    let mut detail: Option<String> = None;
    if let Some(t) = tokens {
        let mut revoked = false;
        for attempt in 0..3u32 {
            match oauth::revoke(&t).await {
                Ok(()) => {
                    revoked = true;
                    break;
                }
                Err(e) if e.retryable || e.code == ErrorCode::Offline => tokio::time::sleep(Duration::from_millis(500 * 2u64.pow(attempt))).await,
                Err(_) => break,
            }
        }
        if !revoked {
            detail = Some("StudySpace couldn't reach OpenAI to revoke access. You can remove StudySpace in your ChatGPT settings.".into());
        }
    }
    db.with(|c| {
        c.execute(
            "UPDATE ai_connection SET provider = 'mock', account_subject = NULL, email = NULL, scopes = '', plan_usage_enabled = 0,
                    status = 'not_connected', status_detail = ?1, model = NULL, models_json = '[]', connected_at = NULL, updated_at = ?2
             WHERE id = 1",
            params![detail, clock.now_ms()],
        )?;
        Ok(())
    })?;
    status(db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::providers::ai::token_store::{MemoryStore, TokenStore};
    use crate::providers::chatgpt::oauth::TokenSet;

    #[tokio::test]
    async fn status_reflects_demo_mode_and_disconnect_keeps_registration() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let clock = Arc::new(FixedClock::new(0));
        crate::services::settings::ensure(&db, clock.as_ref(), "UTC").unwrap();
        let s = status(&db).unwrap();
        assert!(s.is_demo && s.active_provider == "mock");
        db.with(|c| {
            c.execute(
                "UPDATE ai_connection SET status='connected', plan_usage_enabled=1, issued_client_id='oaiapp_1', host_id='urn:uuid:x', email='a@b', model='m', models_json='[{\"slug\":\"m\",\"displayName\":\"M\"}]' WHERE id=1",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        assert_eq!(status(&db).unwrap().active_provider, "chatgpt_plan");
        assert!(set_model(&db, "nope").is_err());
        let store = Arc::new(MemoryStore::default());
        // No stored tokens → nothing to revoke, no network needed.
        let provider = ChatGptProvider::new(db.clone(), clock.clone(), store.clone());
        let after = disconnect(&db, clock.as_ref(), &provider).await.unwrap();
        assert!(after.is_demo && after.email.is_none() && after.models.is_empty());
        assert_eq!(ids(&db).unwrap(), (Some("oaiapp_1".into()), Some("urn:uuid:x".into())));
        let _ = store.save(&TokenSet { access_token: "a".into(), refresh_token: None, id_token: None, expires_at: 0, scope: String::new(), client_id: "c".into() });
    }
}
