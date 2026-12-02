//! Google OAuth 2.0 for installed (desktop) apps:
//! https://developers.google.com/identity/protocols/oauth2/native-app
//!
//! * Loopback redirect on 127.0.0.1 with an OS-assigned port, PKCE S256, `state`.
//! * Desktop clients are public clients; `client_secret` is optional and, if the
//!   owner supplies one, is not treated as confidential (Google's own guidance).
//! * Read-only scopes only; incremental authorization is not used for installed apps.

use super::GoogleEndpoints;
use crate::error::{AppError, AppResult, ErrorCode};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};

pub const SCOPE_CALENDAR_LIST: &str = "https://www.googleapis.com/auth/calendar.calendarlist.readonly";
pub const SCOPE_EVENTS: &str = "https://www.googleapis.com/auth/calendar.events.readonly";
pub const REQUIRED_SCOPES: [&str; 2] = [SCOPE_CALENDAR_LIST, SCOPE_EVENTS];
pub const CALLBACK_PATH: &str = "/oauth2/callback";
pub const CLIENT_CONFIG_ACCOUNT: &str = "google-oauth-client";

pub fn scopes() -> String {
    format!("openid email {SCOPE_CALENDAR_LIST} {SCOPE_EVENTS}")
}

/// The owner's own Google Cloud "Desktop app" OAuth client (stored in the OS vault).
#[derive(Clone, Serialize, Deserialize)]
pub struct ClientConfig {
    pub client_id: String,
    pub client_secret: Option<String>,
}

impl std::fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientConfig").field("client_id", &self.client_id).field("has_secret", &self.client_secret.is_some()).finish()
    }
}

impl ClientConfig {
    pub fn validate(&self) -> AppResult<()> {
        let id = self.client_id.trim();
        if id.is_empty() || id.len() > 200 || id.chars().any(char::is_whitespace) {
            return Err(AppError::invalid("Paste the client ID exactly as shown in Google Cloud Console."));
        }
        if !id.ends_with(".apps.googleusercontent.com") {
            return Err(AppError::invalid("A Google OAuth client ID ends with “.apps.googleusercontent.com”. Check that you copied the client ID, not the project ID."));
        }
        if let Some(s) = &self.client_secret {
            if s.len() > 200 || s.chars().any(char::is_whitespace) {
                return Err(AppError::invalid("The client secret looks malformed."));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GoogleTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// UTC ms.
    pub expires_at: i64,
    pub scope: String,
}

impl std::fmt::Debug for GoogleTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleTokens").field("expires_at", &self.expires_at).field("scope", &self.scope).finish_non_exhaustive()
    }
}

impl GoogleTokens {
    pub fn has_required_scopes(&self) -> bool {
        REQUIRED_SCOPES.iter().all(|r| self.scope.split_whitespace().any(|s| s == *r))
    }
}

#[derive(Debug, Clone)]
pub struct Identity {
    pub subject: String,
    pub email: Option<String>,
}

pub fn authorize_url(ep: &GoogleEndpoints, cfg: &ClientConfig, redirect_uri: &str, state: &str, challenge: &str) -> String {
    let mut url = url::Url::parse(&ep.auth_url).expect("valid auth url");
    url.query_pairs_mut()
        .append_pair("client_id", cfg.client_id.trim())
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", &scopes())
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    url.to_string()
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
    id_token: Option<String>,
}

#[derive(Deserialize, Default)]
struct OAuthError {
    error: Option<String>,
    error_description: Option<String>,
}

/// Outcome of a refresh: terminal errors require the user to reconnect.
#[derive(Debug)]
pub enum RefreshError {
    Terminal(String),
    Transient(AppError),
}

async fn post_form(http: &reqwest::Client, url: &str, form: &[(&str, &str)]) -> Result<(u16, String), AppError> {
    let resp = http
        .post(url)
        .form(form)
        .send()
        .await
        .map_err(|e| {
            tracing::debug!("google oauth request failed: {}", e.without_url());
            AppError::new(ErrorCode::Offline, "Could not reach Google. Check your internet connection.")
        })?;
    let status = resp.status().as_u16();
    Ok((status, resp.text().await.unwrap_or_default()))
}

pub async fn exchange_code(
    http: &reqwest::Client,
    ep: &GoogleEndpoints,
    cfg: &ClientConfig,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
    now_ms: i64,
) -> AppResult<(GoogleTokens, Identity)> {
    let mut form = vec![
        ("client_id", cfg.client_id.trim()),
        ("code", code),
        ("code_verifier", verifier),
        ("grant_type", "authorization_code"),
        ("redirect_uri", redirect_uri),
    ];
    if let Some(s) = cfg.client_secret.as_deref().filter(|s| !s.is_empty()) {
        form.push(("client_secret", s));
    }
    let (status, text) = post_form(http, &ep.token_url, &form).await?;
    if !(200..300).contains(&status) {
        let e: OAuthError = serde_json::from_str(&text).unwrap_or_default();
        let code = e.error.unwrap_or_else(|| format!("http_{status}"));
        let hint = if code == "invalid_client" {
            " Check the client ID (and secret, if your client has one) in Settings › Connections."
        } else {
            ""
        };
        return Err(AppError::new(ErrorCode::AuthRequired, format!("Google sign-in failed ({code}).{hint}"))
            .with_details(serde_json::json!({ "oauthError": code, "description": e.error_description })));
    }
    let t: TokenResponse = serde_json::from_str(&text).map_err(|_| AppError::new(ErrorCode::ProviderError, "Unexpected token response from Google."))?;
    let identity = match &t.id_token {
        Some(idt) => identity_from_id_token(idt, cfg.client_id.trim())?,
        None => return Err(AppError::new(ErrorCode::ProviderError, "Google didn't return the account identity.")),
    };
    Ok((
        GoogleTokens {
            access_token: t.access_token,
            refresh_token: t.refresh_token,
            expires_at: now_ms + t.expires_in.unwrap_or(3600) * 1000,
            scope: t.scope.unwrap_or_default(),
        },
        identity,
    ))
}

/// Refresh the access token. Google normally keeps the refresh token unchanged.
pub async fn refresh(http: &reqwest::Client, ep: &GoogleEndpoints, cfg: &ClientConfig, tokens: &GoogleTokens, now_ms: i64) -> Result<GoogleTokens, RefreshError> {
    let Some(rt) = tokens.refresh_token.as_deref() else {
        return Err(RefreshError::Terminal("no_refresh_token".into()));
    };
    let mut form = vec![("client_id", cfg.client_id.trim()), ("grant_type", "refresh_token"), ("refresh_token", rt)];
    if let Some(s) = cfg.client_secret.as_deref().filter(|s| !s.is_empty()) {
        form.push(("client_secret", s));
    }
    let (status, text) = post_form(http, &ep.token_url, &form).await.map_err(RefreshError::Transient)?;
    if !(200..300).contains(&status) {
        let e: OAuthError = serde_json::from_str(&text).unwrap_or_default();
        let code = e.error.unwrap_or_else(|| format!("http_{status}"));
        return if matches!(code.as_str(), "invalid_grant" | "unauthorized_client" | "invalid_client") || status == 400 || status == 401 {
            Err(RefreshError::Terminal(code))
        } else {
            Err(RefreshError::Transient(AppError::new(ErrorCode::ProviderError, format!("Google token refresh failed ({code})."))))
        };
    }
    let t: TokenResponse = serde_json::from_str(&text).map_err(|_| RefreshError::Transient(AppError::new(ErrorCode::ProviderError, "Unexpected token response.")))?;
    Ok(GoogleTokens {
        access_token: t.access_token,
        refresh_token: t.refresh_token.or_else(|| tokens.refresh_token.clone()),
        expires_at: now_ms + t.expires_in.unwrap_or(3600) * 1000,
        scope: t.scope.unwrap_or_else(|| tokens.scope.clone()),
    })
}

/// Best-effort revocation (revoking the refresh token also revokes access tokens).
pub async fn revoke(http: &reqwest::Client, ep: &GoogleEndpoints, tokens: &GoogleTokens) -> AppResult<()> {
    let token = tokens.refresh_token.as_deref().unwrap_or(&tokens.access_token);
    let (status, _) = post_form(http, &ep.revoke_url, &[("token", token)]).await?;
    if (200..300).contains(&status) || status == 400 {
        // 400 = token already invalid: nothing left to revoke.
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::ProviderError, format!("Google revocation failed (HTTP {status}).")).retryable(true))
    }
}

/// The ID token comes directly from Google's token endpoint over TLS, which OIDC
/// Core §3.1.3.7 accepts in place of signature validation; we still check issuer
/// and audience. It is used only to display/identify the connected account.
pub fn identity_from_id_token(id_token: &str, client_id: &str) -> AppResult<Identity> {
    let payload = id_token.split('.').nth(1).ok_or_else(|| AppError::new(ErrorCode::ProviderError, "Malformed ID token."))?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|_| AppError::new(ErrorCode::ProviderError, "Malformed ID token."))?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| AppError::new(ErrorCode::ProviderError, "Malformed ID token."))?;
    let iss = v.get("iss").and_then(|x| x.as_str()).unwrap_or_default();
    if iss != "https://accounts.google.com" && iss != "accounts.google.com" {
        return Err(AppError::new(ErrorCode::PermissionDenied, "The ID token was not issued by Google."));
    }
    let aud_ok = match v.get("aud") {
        Some(serde_json::Value::String(a)) => a == client_id,
        Some(serde_json::Value::Array(a)) => a.iter().any(|x| x.as_str() == Some(client_id)),
        _ => false,
    };
    if !aud_ok {
        return Err(AppError::new(ErrorCode::PermissionDenied, "The ID token was issued for a different client."));
    }
    let subject = v.get("sub").and_then(|x| x.as_str()).ok_or_else(|| AppError::new(ErrorCode::ProviderError, "ID token has no subject."))?;
    Ok(Identity { subject: subject.to_string(), email: v.get("email").and_then(|x| x.as_str()).map(String::from) })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn fake_id_token(sub: &str, email: &str, aud: &str) -> String {
        let h = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256"}"#);
        let p = URL_SAFE_NO_PAD.encode(serde_json::json!({"iss":"https://accounts.google.com","aud":aud,"sub":sub,"email":email}).to_string());
        format!("{h}.{p}.sig")
    }

    #[test]
    fn authorize_url_uses_loopback_pkce_and_readonly_scopes() {
        let cfg = ClientConfig { client_id: "123-abc.apps.googleusercontent.com".into(), client_secret: None };
        let u = authorize_url(&GoogleEndpoints::production(), &cfg, "http://127.0.0.1:5555/oauth2/callback", "st", "ch");
        let q: std::collections::HashMap<_, _> = url::Url::parse(&u).unwrap().query_pairs().into_owned().collect();
        assert_eq!(q["redirect_uri"], "http://127.0.0.1:5555/oauth2/callback");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["access_type"], "offline");
        assert!(q["scope"].contains(SCOPE_EVENTS) && q["scope"].contains(SCOPE_CALENDAR_LIST));
        assert!(!q["scope"].split(' ').any(|s| s == "https://www.googleapis.com/auth/calendar"), "no write scope");
    }

    #[test]
    fn client_id_validation_and_identity() {
        assert!(ClientConfig { client_id: "my-project".into(), client_secret: None }.validate().is_err());
        assert!(ClientConfig { client_id: "1-a.apps.googleusercontent.com".into(), client_secret: None }.validate().is_ok());
        let tok = fake_id_token("sub1", "a@example.com", "cid");
        let id = identity_from_id_token(&tok, "cid").unwrap();
        assert_eq!(id.email.as_deref(), Some("a@example.com"));
        assert!(identity_from_id_token(&tok, "other").is_err());
    }

    #[test]
    fn secrets_never_debug_printed() {
        let t = GoogleTokens { access_token: "SECRET_A".into(), refresh_token: Some("SECRET_R".into()), expires_at: 0, scope: String::new() };
        let c = ClientConfig { client_id: "x".into(), client_secret: Some("SECRET_C".into()) };
        assert!(!format!("{t:?}{c:?}").contains("SECRET"));
    }
}

#[cfg(test)]
pub use tests::fake_id_token;
