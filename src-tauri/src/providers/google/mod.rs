//! Google Calendar read-only provider: desktop OAuth (system browser + loopback +
//! PKCE) and the Calendar API v3 calls needed for busy-time sync.
//! See docs/CALENDAR_SYNC.md for the verified API rules this follows.

pub mod api;
pub mod oauth;

#[cfg(test)]
pub mod fake;

/// Endpoint set. Production values are fixed; tests and debug builds can point the
/// app at a local fake server (`STUDYSPACE_GOOGLE_AUTH_BASE`, `STUDYSPACE_GOOGLE_API_BASE`).
#[derive(Debug, Clone)]
pub struct GoogleEndpoints {
    pub auth_url: String,
    pub token_url: String,
    pub revoke_url: String,
    pub api_base: String,
}

impl GoogleEndpoints {
    pub fn production() -> Self {
        Self {
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token_url: "https://oauth2.googleapis.com/token".into(),
            revoke_url: "https://oauth2.googleapis.com/revoke".into(),
            api_base: "https://www.googleapis.com/calendar/v3".into(),
        }
    }

    /// Everything under one base URL (fake server in tests).
    pub fn with_base(base: &str) -> Self {
        let b = base.trim_end_matches('/');
        Self {
            auth_url: format!("{b}/o/oauth2/v2/auth"),
            token_url: format!("{b}/token"),
            revoke_url: format!("{b}/revoke"),
            api_base: format!("{b}/calendar/v3"),
        }
    }

    /// Production endpoints; in debug builds only, env overrides for local testing.
    pub fn from_env() -> Self {
        let mut ep = Self::production();
        if cfg!(debug_assertions) {
            if let Ok(auth) = std::env::var("STUDYSPACE_GOOGLE_AUTH_BASE") {
                let t = Self::with_base(&auth);
                ep.auth_url = t.auth_url;
                ep.token_url = t.token_url;
                ep.revoke_url = t.revoke_url;
            }
            if let Ok(api) = std::env::var("STUDYSPACE_GOOGLE_API_BASE") {
                ep.api_base = Self::with_base(&api).api_base;
            }
        }
        ep
    }
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(concat!("StudySpace/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("http client")
}
