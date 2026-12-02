//! Sign in with ChatGPT — OAuth 2.0 authorization-code flow with PKCE for the
//! open-source "plan usage" integration, as documented at
//! https://developers.openai.com/siwc/token-sharing-open-source/sign-in
//!
//! * System browser + HTTP loopback redirect on 127.0.0.1 (path `/auth/callback`; only the port may vary).
//! * First sign-in uses dynamic registration (`client_id=dynamic_agent_client`, `agent_name_hint`,
//!   `ext_agent_host_id`); the callback returns the issued public client id, which is persisted and reused.
//! * No client secret, no API key. Tokens never reach the renderer; callers store them in the OS vault.

use crate::error::{AppError, AppResult, ErrorCode};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const AUTHORIZE_URL: &str = "https://auth.openai.com/api/accounts/authorize";
pub const TOKEN_URL: &str = "https://auth.openai.com/api/accounts/oauth/token";
pub const DISCOVERY_URL: &str = "https://auth.openai.com/.well-known/openid-configuration";
pub const RESOURCE: &str = "https://api.openai.com/v1";
pub const DYNAMIC_CLIENT_ID: &str = "dynamic_agent_client";
pub const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
pub const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
pub const APP_NAME: &str = "StudySpace";
pub const CALLBACK_PATH: &str = "/auth/callback";

/// Long-lived credential material. Serialized only into the OS credential vault.
#[derive(Clone, Serialize, Deserialize)]
pub struct TokenSet {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    /// UTC ms.
    pub expires_at: i64,
    pub scope: String,
    pub client_id: String,
}

impl std::fmt::Debug for TokenSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print secrets.
        f.debug_struct("TokenSet").field("expires_at", &self.expires_at).field("scope", &self.scope).finish_non_exhaustive()
    }
}

impl TokenSet {
    pub fn has_plan_scope(&self) -> bool {
        self.scope.split_whitespace().any(|s| s == PLAN_SCOPE)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifiedIdentity {
    pub subject: String,
    pub email: Option<String>,
    pub name: Option<String>,
}

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

pub fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn pkce() -> Pkce {
    let verifier = random_token(48); // 64 chars, within RFC 7636's 43–128
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    Pkce { verifier, challenge }
}

/// Opaque per-install host identifier (never an email or user id).
pub fn new_host_id() -> String {
    format!("urn:uuid:{}", uuid::Uuid::new_v4())
}

pub struct AuthRequest {
    pub url: String,
    pub state: String,
    pub nonce: String,
    pub pkce: Pkce,
    pub redirect_uri: String,
    /// Client id used in the authorize request (dynamic on first registration).
    pub request_client_id: String,
}

pub fn build_authorize_request(issued_client_id: Option<&str>, host_id: &str, port: u16) -> AuthRequest {
    let redirect_uri = format!("http://127.0.0.1:{port}{CALLBACK_PATH}");
    let state = random_token(24);
    let nonce = random_token(24);
    let pkce = pkce();
    let client_id = issued_client_id.unwrap_or(DYNAMIC_CLIENT_ID).to_string();
    let mut url = url::Url::parse(AUTHORIZE_URL).expect("static url");
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("response_type", "code");
        q.append_pair("client_id", &client_id);
        q.append_pair("redirect_uri", &redirect_uri);
        q.append_pair("scope", SCOPES);
        q.append_pair("resource", RESOURCE);
        q.append_pair("state", &state);
        q.append_pair("nonce", &nonce);
        q.append_pair("code_challenge", &pkce.challenge);
        q.append_pair("code_challenge_method", "S256");
        q.append_pair("ext_agent_host_id", host_id);
        if issued_client_id.is_none() {
            q.append_pair("agent_name_hint", APP_NAME);
        }
    }
    AuthRequest { url: url.to_string(), state, nonce, pkce, redirect_uri, request_client_id: client_id }
}

#[derive(Debug)]
pub struct CallbackResult {
    pub code: String,
    pub scope: Option<String>,
    pub issued_client_id: Option<String>,
}

/// Bind the loopback listener (127.0.0.1 only). Bind *before* opening the browser.
pub async fn bind_loopback() -> AppResult<(TcpListener, u16)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| AppError::internal(format!("Could not open the local sign-in listener: {e}")))?;
    let port = listener.local_addr().map_err(|e| AppError::internal(e.to_string()))?.port();
    Ok((listener, port))
}

/// Wait for the browser redirect, validate `state`, and answer with a small page.
pub async fn await_callback(listener: TcpListener, expected_state: &str, timeout: Duration) -> AppResult<CallbackResult> {
    let fut = async {
        loop {
            let (mut sock, _) = listener.accept().await.map_err(|e| AppError::internal(e.to_string()))?;
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let first = req.lines().next().unwrap_or_default();
            let target = first.split_whitespace().nth(1).unwrap_or_default();
            if !target.starts_with(CALLBACK_PATH) {
                let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let Ok(parsed) = url::Url::parse(&format!("http://127.0.0.1{target}")) else {
                let _ = sock.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 47\r\nConnection: close\r\n\r\nThis sign-in link is not valid for this window.").await;
                continue;
            };
            let get = |k: &str| parsed.query_pairs().find(|(key, _)| key == k).map(|(_, v)| v.to_string());
            // Wrong state: not this sign-in. Answer 400 and keep waiting (review M7).
            if get("state").as_deref() != Some(expected_state) {
                let _ = sock.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 47\r\nConnection: close\r\n\r\nThis sign-in link is not valid for this window.").await;
                let _ = sock.shutdown().await;
                continue;
            }
            let (status_line, body, result) = if let Some(err) = get("error") {
                let msg = if err == "access_denied" { "Sign-in was cancelled." } else { "Sign-in failed." };
                ("200 OK", msg, Err(AppError::new(ErrorCode::AuthRequired, format!("{msg} ({err})"))))
            } else if let Some(code) = get("code") {
                ("200 OK", "You're signed in. You can close this tab and return to StudySpace.",
                 Ok(CallbackResult { code, scope: get("scope"), issued_client_id: get("client_id") }))
            } else {
                ("400 Bad Request", "Sign-in response was incomplete.", Err(AppError::invalid("Callback had no authorization code.")))
            };
            let html = format!(
                "<!doctype html><meta charset=utf-8><title>StudySpace</title>\
                 <body style=\"font:15px -apple-system,Segoe UI,sans-serif;background:#F6F5F1;color:#1D1C1A;display:grid;place-items:center;height:90vh\">\
                 <p>{body}</p></body>"
            );
            let resp = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{html}",
                html.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
            return result;
        }
    };
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| AppError::new(ErrorCode::Cancelled, "Sign-in timed out. Try again when you're ready."))?
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
}

#[derive(Deserialize)]
struct OAuthError {
    error: Option<String>,
    error_description: Option<String>,
}

fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("StudySpace/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}

async fn token_request(token_url: &str, form: &[(&str, &str)], client_id: &str, now_ms: i64) -> AppResult<TokenSet> {
    let resp = http()
        .post(token_url)
        .form(form)
        .send()
        .await
        .map_err(|e| AppError::new(ErrorCode::Offline, format!("Could not reach OpenAI sign-in: {}", e.without_url())))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let err: OAuthError = serde_json::from_str(&text).unwrap_or(OAuthError { error: None, error_description: None });
        let code = err.error.unwrap_or_else(|| format!("http_{}", status.as_u16()));
        let terminal = matches!(
            code.as_str(),
            "invalid_grant" | "invalid_refresh_token" | "token_expired" | "refresh_token_expired" | "refresh_token_invalidated" | "refresh_token_reused"
        );
        let kind = if terminal { ErrorCode::AuthRequired } else { ErrorCode::ProviderError };
        return Err(AppError::new(kind, format!("Sign-in token request failed ({code}). {}", err.error_description.unwrap_or_default()))
            .with_details(serde_json::json!({ "oauthError": code })));
    }
    let t: TokenResponse = serde_json::from_str(&text).map_err(|_| AppError::new(ErrorCode::ProviderError, "Unexpected token response."))?;
    Ok(TokenSet {
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        id_token: t.id_token,
        expires_at: now_ms + t.expires_in.unwrap_or(3600) * 1000,
        scope: t.scope.unwrap_or_default(),
        client_id: client_id.to_string(),
    })
}

pub async fn exchange_code(client_id: &str, code: &str, verifier: &str, redirect_uri: &str, now_ms: i64) -> AppResult<TokenSet> {
    token_request(
        TOKEN_URL,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect_uri),
            ("resource", RESOURCE),
        ],
        client_id,
        now_ms,
    )
    .await
}

/// Refresh with rotation. The caller must persist the returned set atomically
/// (access token, expiry, scopes and the *new* refresh token together) and
/// serialize concurrent refreshes.
pub async fn refresh(tokens: &TokenSet, now_ms: i64) -> AppResult<TokenSet> {
    refresh_at(TOKEN_URL, tokens, now_ms).await
}

/// As [`refresh`] against an explicit token endpoint (tests use a local fake server).
pub async fn refresh_at(token_url: &str, tokens: &TokenSet, now_ms: i64) -> AppResult<TokenSet> {
    let rt = tokens.refresh_token.as_deref().ok_or_else(|| AppError::new(ErrorCode::AuthRequired, "Sign in again to continue."))?;
    let mut next = token_request(
        token_url,
        &[("grant_type", "refresh_token"), ("client_id", &tokens.client_id), ("refresh_token", rt), ("resource", RESOURCE)],
        &tokens.client_id,
        now_ms,
    )
    .await?;
    if next.refresh_token.is_none() {
        next.refresh_token = tokens.refresh_token.clone();
    }
    if next.id_token.is_none() {
        next.id_token = tokens.id_token.clone();
    }
    if next.scope.is_empty() {
        next.scope = tokens.scope.clone();
    }
    Ok(next)
}

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
    revocation_endpoint: Option<String>,
}

async fn discovery() -> AppResult<Discovery> {
    http()
        .get(DISCOVERY_URL)
        .send()
        .await
        .map_err(|e| AppError::new(ErrorCode::Offline, format!("Could not reach OpenAI: {}", e.without_url())))?
        .json::<Discovery>()
        .await
        .map_err(|_| AppError::new(ErrorCode::ProviderError, "Unexpected OpenID discovery document."))
}

#[derive(Deserialize)]
struct IdClaims {
    sub: String,
    email: Option<String>,
    name: Option<String>,
    nonce: Option<String>,
}

/// Validate the ID token signature (RS256 via JWKS from discovery), issuer,
/// audience (the issued client id), expiry and nonce.
pub async fn verify_id_token(id_token: &str, client_id: &str, expected_nonce: &str) -> AppResult<VerifiedIdentity> {
    use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
    let disc = discovery().await?;
    let jwks: JwkSet = http()
        .get(&disc.jwks_uri)
        .send()
        .await
        .map_err(|e| AppError::new(ErrorCode::Offline, e.without_url().to_string()))?
        .json()
        .await
        .map_err(|_| AppError::new(ErrorCode::ProviderError, "Unexpected JWKS document."))?;
    let header = decode_header(id_token).map_err(|_| AppError::new(ErrorCode::PermissionDenied, "Malformed ID token."))?;
    if header.alg != Algorithm::RS256 {
        return Err(AppError::new(ErrorCode::PermissionDenied, "Unexpected ID token algorithm."));
    }
    let kid = header.kid.ok_or_else(|| AppError::new(ErrorCode::PermissionDenied, "ID token has no key id."))?;
    let jwk = jwks.find(&kid).ok_or_else(|| AppError::new(ErrorCode::PermissionDenied, "ID token signing key not found."))?;
    let key = DecodingKey::from_jwk(jwk).map_err(|_| AppError::new(ErrorCode::PermissionDenied, "Unsupported signing key."))?;
    let mut v = Validation::new(Algorithm::RS256);
    v.set_audience(&[client_id]);
    v.set_issuer(&[disc.issuer.as_str()]);
    v.leeway = 60;
    let data = decode::<IdClaims>(id_token, &key, &v)
        .map_err(|e| AppError::new(ErrorCode::PermissionDenied, format!("ID token validation failed: {e}")))?;
    if data.claims.nonce.as_deref() != Some(expected_nonce) {
        return Err(AppError::new(ErrorCode::PermissionDenied, "ID token nonce mismatch."));
    }
    Ok(VerifiedIdentity { subject: data.claims.sub, email: data.claims.email, name: data.claims.name })
}

/// Revoke the refresh token at the discovery `revocation_endpoint` (empty 200 = success).
pub async fn revoke(tokens: &TokenSet) -> AppResult<()> {
    let Some(rt) = tokens.refresh_token.as_deref() else { return Ok(()) };
    let disc = discovery().await?;
    let Some(endpoint) = disc.revocation_endpoint else { return Ok(()) };
    let resp = http()
        .post(endpoint)
        .form(&[("token", rt), ("token_type_hint", "refresh_token"), ("client_id", &tokens.client_id)])
        .send()
        .await
        .map_err(|e| AppError::new(ErrorCode::Offline, e.without_url().to_string()))?;
    if resp.status().is_success() {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::ProviderError, format!("Revocation failed (HTTP {}).", resp.status().as_u16())).retryable(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_s256_of_verifier() {
        let p = pkce();
        assert!((43..=128).contains(&p.verifier.len()));
        assert_eq!(p.challenge, URL_SAFE_NO_PAD.encode(Sha256::digest(p.verifier.as_bytes())));
    }

    #[test]
    fn first_sign_in_uses_dynamic_registration_parameters() {
        let r = build_authorize_request(None, "urn:uuid:abc", 54321);
        let u = url::Url::parse(&r.url).unwrap();
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["client_id"], DYNAMIC_CLIENT_ID);
        assert_eq!(q["agent_name_hint"], APP_NAME);
        assert_eq!(q["redirect_uri"], "http://127.0.0.1:54321/auth/callback");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["resource"], RESOURCE);
        assert!(q["scope"].split(' ').any(|s| s == PLAN_SCOPE));
        // Reauthorization reuses the issued id and omits the name hint.
        let r2 = build_authorize_request(Some("oaiapp_123"), "urn:uuid:abc", 1);
        let q2: std::collections::HashMap<_, _> = url::Url::parse(&r2.url).unwrap().query_pairs().into_owned().collect();
        assert_eq!(q2["client_id"], "oaiapp_123");
        assert!(!q2.contains_key("agent_name_hint"));
    }

    #[tokio::test]
    async fn loopback_rejects_state_mismatch_and_accepts_valid_callback() {
        let (listener, port) = bind_loopback().await.unwrap();
        let task = tokio::spawn(async move { await_callback(listener, "good", Duration::from_secs(5)).await });
        let body = reqwest::get(format!("http://127.0.0.1:{port}/auth/callback?code=c1&state=good&client_id=oaiapp_x&scope=a+b"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(body.contains("signed in"));
        let r = task.await.unwrap().unwrap();
        assert_eq!(r.code, "c1");
        assert_eq!(r.issued_client_id.as_deref(), Some("oaiapp_x"));

        // A forged request with the wrong state is rejected (400) without aborting the
        // flow; the genuine callback still succeeds (review M7, loopback DoS).
        let (listener, port) = bind_loopback().await.unwrap();
        let task = tokio::spawn(async move { await_callback(listener, "good", Duration::from_secs(5)).await });
        let evil = reqwest::get(format!("http://127.0.0.1:{port}/auth/callback?code=forged&state=evil")).await.unwrap();
        assert_eq!(evil.status().as_u16(), 400);
        assert!(!task.is_finished());
        let _ = reqwest::get(format!("http://127.0.0.1:{port}/auth/callback?code=c2&state=good")).await.unwrap();
        assert_eq!(task.await.unwrap().unwrap().code, "c2");
    }

    #[test]
    fn token_debug_never_prints_secrets() {
        let t = TokenSet {
            access_token: "SECRET_A".into(),
            refresh_token: Some("SECRET_R".into()),
            id_token: None,
            expires_at: 0,
            scope: "x".into(),
            client_id: "c".into(),
        };
        let s = format!("{t:?}");
        assert!(!s.contains("SECRET"));
    }
}
