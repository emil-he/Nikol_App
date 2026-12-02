//! Google Calendar read-only sync (spec §11; algorithm in docs/CALENDAR_SYNC.md).
//!
//! * Full sync: paginated `events.list` (singleEvents, bounded window) staged in
//!   memory; applied in ONE transaction only after every page succeeded, together
//!   with the new `nextSyncToken`. A failure leaves the previous cache untouched (T22).
//! * Incremental sync: `syncToken` pages, applied atomically; cancelled items delete
//!   rows (whole series when the cancelled item is the series itself).
//! * HTTP 410 → staged full resync.
//! * After a sync, busy time inside the planning horizon is compared before/after;
//!   only a real change bumps the planning revision ("calendar changed").
//! * Nothing is ever written to Google. Disconnect revokes locally held tokens.

use crate::domain::busy::busy_signature;
use crate::domain::clock::{new_id, SharedClock};
use crate::domain::time::{local_to_utc_ms, parse_tz, MS_PER_DAY};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::platform::keychain::SecretStore;
use crate::platform::oauth_loopback;
use crate::providers::google::api::{self, ApiError, CalendarListEntry, EventsQuery, GEvent, GTime, QUERY_FINGERPRINT};
use crate::providers::google::oauth::{self, ClientConfig, GoogleTokens, RefreshError, CLIENT_CONFIG_ACCOUNT};
use crate::providers::google::GoogleEndpoints;
use crate::services::{planner, planning_revision, settings};
use chrono::{DateTime, NaiveDateTime, Timelike, Utc};
use rand::Rng;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

pub const VAULT_PREFIX: &str = "google:";
/// Full resync cadence: rolls the bounded full-sync window forward.
pub const FULL_RESYNC_AFTER_MS: i64 = 7 * MS_PER_DAY;
pub const WINDOW_PAST_MS: i64 = 7 * MS_PER_DAY;
pub const WINDOW_FUTURE_MS: i64 = 180 * MS_PER_DAY;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(600);

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarDto {
    pub id: String,
    pub summary: String,
    pub time_zone: Option<String>,
    pub access_role: Option<String>,
    pub primary: bool,
    pub selected: bool,
    pub tentative_busy: bool,
    pub all_day_busy: bool,
    pub privacy_generic: bool,
    pub removed: bool,
    pub last_success_at: Option<i64>,
    pub sync_status: String,
    pub error: Option<String>,
    pub event_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountDto {
    pub id: String,
    pub email: Option<String>,
    /// connected | needs_reauth | disconnected
    pub status: String,
    pub last_error: Option<String>,
    pub connected_at: i64,
    pub calendars: Vec<CalendarDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarStatus {
    /// A client ID is configured (Settings or dev env var).
    pub configured: bool,
    pub client_id_hint: Option<String>,
    pub has_client_secret: bool,
    /// not_configured | not_connected | connected | needs_reauth | error
    pub state: String,
    pub accounts: Vec<AccountDto>,
    /// Oldest last-success among selected calendars of connected accounts.
    pub last_success_at: Option<i64>,
    pub last_attempt_at: Option<i64>,
    pub last_error: Option<String>,
    /// Last success older than 2 × the poll interval.
    pub stale: bool,
    /// The last attempt failed for network reasons.
    pub offline: bool,
    /// offline | rate_limited | provider — what kind of failure the last error was (None when fine).
    pub error_kind: Option<String>,
    /// Cached events and synced calendars across connected accounts (honest "what was synced" line).
    pub events_cached: i64,
    pub calendars_synced: i64,
    /// End of the cached window (UTC ms) — the full sync looks this far ahead.
    pub window_end_at: Option<i64>,
    pub syncing: bool,
    pub poll_minutes: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub skipped: bool,
    pub accounts: usize,
    pub calendars_synced: usize,
    pub full_syncs: usize,
    pub incremental_syncs: usize,
    /// Busy time inside the planning horizon changed (planning revision bumped).
    pub availability_changed: bool,
    pub errors: Vec<String>,
}

// ---------------------------------------------------------------------------
// Event mapping
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct CachedEvent {
    pub event_id: String,
    pub recurring_event_id: Option<String>,
    pub original_start: Option<String>,
    pub status: String,
    pub transparency: String,
    pub self_response: Option<String>,
    pub all_day: bool,
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub timezone: Option<String>,
    pub summary: Option<String>,
    pub etag: Option<String>,
    pub remote_updated: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mapped {
    Upsert(CachedEvent),
    /// Remove the row (and, when `series`, every stored instance of that series).
    Delete { event_id: String, series: bool },
}

fn parse_instant(t: &GTime, fallback_tz: Option<&str>) -> Option<i64> {
    let s = t.date_time.as_deref()?;
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc).timestamp_millis());
    }
    // dateTime without offset: interpret in the event's (or calendar's) time zone.
    let naive = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()?;
    let tz = parse_tz(t.time_zone.as_deref().or(fallback_tz)?).ok()?;
    let minute = (naive.time().hour() * 60 + naive.time().minute()) as i64;
    Some(local_to_utc_ms(naive.date(), minute, tz))
}

/// Map an API event to a cache change. Only fields needed for availability are
/// kept: no descriptions, locations or attendee lists (spec §11 minimal storage).
pub fn map_event(ev: &GEvent, calendar_tz: Option<&str>, privacy_generic: bool) -> Mapped {
    let status = ev.status.clone().unwrap_or_else(|| "confirmed".into());
    if status == "cancelled" {
        return Mapped::Delete { event_id: ev.id.clone(), series: ev.recurring_event_id.is_none() };
    }
    // Working-location and birthday entries never represent busy time.
    if matches!(ev.event_type.as_deref(), Some("workingLocation") | Some("birthday")) {
        return Mapped::Delete { event_id: ev.id.clone(), series: false };
    }
    let (Some(start), Some(end)) = (ev.start.as_ref(), ev.end.as_ref()) else {
        return Mapped::Delete { event_id: ev.id.clone(), series: false };
    };
    let tz = start.time_zone.clone().or_else(|| calendar_tz.map(String::from));
    let all_day = start.date.is_some();
    let (start_at, end_at) = if all_day { (None, None) } else { (parse_instant(start, calendar_tz), parse_instant(end, calendar_tz)) };
    if !all_day && (start_at.is_none() || end_at.is_none()) {
        return Mapped::Delete { event_id: ev.id.clone(), series: false };
    }
    let self_response = ev.attendees.as_ref().and_then(|a| a.iter().find(|x| x.is_self)).and_then(|x| x.response_status.clone());
    let original_start = ev.original_start_time.as_ref().and_then(|o| o.date_time.clone().or_else(|| o.date.clone()));
    Mapped::Upsert(CachedEvent {
        event_id: ev.id.clone(),
        recurring_event_id: ev.recurring_event_id.clone(),
        original_start,
        status: if status == "tentative" { "tentative".into() } else { "confirmed".into() },
        transparency: if ev.transparency.as_deref() == Some("transparent") { "transparent".into() } else { "opaque".into() },
        self_response,
        all_day,
        start_at,
        end_at,
        start_date: start.date.clone(),
        end_date: end.date.clone(),
        timezone: tz,
        summary: if privacy_generic { None } else { ev.summary.as_ref().map(|s| s.chars().take(200).collect()) },
        etag: ev.etag.clone(),
        remote_updated: ev.updated.clone(),
    })
}

fn insert_event(c: &Connection, account_id: &str, calendar_id: &str, e: &CachedEvent) -> AppResult<()> {
    c.execute(
        "INSERT INTO calendar_event(account_id, calendar_id, event_id, recurring_event_id, original_start, status, transparency,
                                    self_response, all_day, start_at, end_at, start_date, end_date, timezone, summary, etag, remote_updated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
         ON CONFLICT(account_id, calendar_id, event_id) DO UPDATE SET
           recurring_event_id = excluded.recurring_event_id, original_start = excluded.original_start, status = excluded.status,
           transparency = excluded.transparency, self_response = excluded.self_response, all_day = excluded.all_day,
           start_at = excluded.start_at, end_at = excluded.end_at, start_date = excluded.start_date, end_date = excluded.end_date,
           timezone = excluded.timezone, summary = excluded.summary, etag = excluded.etag, remote_updated = excluded.remote_updated",
        params![
            account_id,
            calendar_id,
            e.event_id,
            e.recurring_event_id,
            e.original_start,
            e.status,
            e.transparency,
            e.self_response,
            e.all_day as i64,
            e.start_at,
            e.end_at,
            e.start_date,
            e.end_date,
            e.timezone,
            e.summary,
            e.etag,
            e.remote_updated
        ],
    )?;
    Ok(())
}

fn apply_change(c: &Connection, account_id: &str, calendar_id: &str, m: &Mapped) -> AppResult<()> {
    match m {
        Mapped::Upsert(e) => insert_event(c, account_id, calendar_id, e),
        Mapped::Delete { event_id, series } => {
            c.execute(
                "DELETE FROM calendar_event WHERE account_id = ?1 AND calendar_id = ?2 AND event_id = ?3",
                params![account_id, calendar_id, event_id],
            )?;
            if *series {
                c.execute(
                    "DELETE FROM calendar_event WHERE account_id = ?1 AND calendar_id = ?2 AND recurring_event_id = ?3",
                    params![account_id, calendar_id, event_id],
                )?;
            }
            Ok(())
        }
    }
}

/// Replace a calendar's cache with a fully fetched snapshot (one transaction).
pub fn apply_full(c: &Connection, account_id: &str, calendar_id: &str, changes: &[Mapped], sync_token: &str, now: i64) -> AppResult<()> {
    c.execute("DELETE FROM calendar_event WHERE account_id = ?1 AND calendar_id = ?2", params![account_id, calendar_id])?;
    for m in changes {
        if let Mapped::Upsert(e) = m {
            insert_event(c, account_id, calendar_id, e)?;
        }
    }
    c.execute(
        "INSERT INTO sync_state(calendar_id, sync_token, query_fingerprint, last_success_at, last_attempt_at, status, error, last_full_sync_at)
         VALUES (?1, ?2, ?3, ?4, ?4, 'ok', NULL, ?4)
         ON CONFLICT(calendar_id) DO UPDATE SET sync_token = excluded.sync_token, query_fingerprint = excluded.query_fingerprint,
           last_success_at = excluded.last_success_at, last_attempt_at = excluded.last_attempt_at, status = 'ok', error = NULL,
           last_full_sync_at = excluded.last_full_sync_at",
        params![calendar_id, sync_token, QUERY_FINGERPRINT, now],
    )?;
    Ok(())
}

pub fn apply_incremental(c: &Connection, account_id: &str, calendar_id: &str, changes: &[Mapped], sync_token: &str, now: i64) -> AppResult<()> {
    for m in changes {
        apply_change(c, account_id, calendar_id, m)?;
    }
    c.execute(
        "UPDATE sync_state SET sync_token = ?2, last_success_at = ?3, last_attempt_at = ?3, status = 'ok', error = NULL WHERE calendar_id = ?1",
        params![calendar_id, sync_token, now],
    )?;
    Ok(())
}

fn record_attempt_failure(db: &Db, calendar_id: &str, now: i64, err: &str) -> AppResult<()> {
    db.with(|c| {
        c.execute(
            "INSERT INTO sync_state(calendar_id, last_attempt_at, status, error) VALUES (?1, ?2, 'error', ?3)
             ON CONFLICT(calendar_id) DO UPDATE SET last_attempt_at = excluded.last_attempt_at, status = 'error', error = excluded.error",
            params![calendar_id, now, err],
        )?;
        Ok(())
    })
}

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

pub struct CalendarService {
    pub db: Arc<Db>,
    pub clock: SharedClock,
    pub store: Arc<dyn SecretStore>,
    pub ep: GoogleEndpoints,
    pub http: reqwest::Client,
    /// Base delay for rate-limit backoff (tests use a tiny value).
    pub backoff_base_ms: u64,
    token_lock: tokio::sync::Mutex<()>,
    sync_lock: tokio::sync::Mutex<()>,
}

enum TokenErr {
    NeedsReauth(String),
    Other(AppError),
}

impl CalendarService {
    pub fn new(db: Arc<Db>, clock: SharedClock, store: Arc<dyn SecretStore>, ep: GoogleEndpoints) -> Self {
        Self {
            db,
            clock,
            store,
            ep,
            http: crate::providers::google::http_client(),
            backoff_base_ms: 1000,
            token_lock: tokio::sync::Mutex::new(()),
            sync_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn is_syncing(&self) -> bool {
        self.sync_lock.try_lock().is_err()
    }

    // ----- client configuration (owner's own Google Cloud Desktop client) -----

    pub fn client_config(&self) -> AppResult<Option<ClientConfig>> {
        if let Some(json) = self.store.get(CLIENT_CONFIG_ACCOUNT)? {
            if let Ok(cfg) = serde_json::from_str::<ClientConfig>(&json) {
                return Ok(Some(cfg));
            }
        }
        if cfg!(debug_assertions) {
            if let Ok(id) = std::env::var("STUDYSPACE_GOOGLE_CLIENT_ID") {
                let secret = std::env::var("STUDYSPACE_GOOGLE_CLIENT_SECRET").ok();
                return Ok(Some(ClientConfig { client_id: id, client_secret: secret }));
            }
        }
        Ok(None)
    }

    pub fn set_client_config(&self, client_id: &str, client_secret: Option<String>) -> AppResult<()> {
        let cfg = ClientConfig {
            client_id: client_id.trim().to_string(),
            client_secret: client_secret.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        };
        cfg.validate()?;
        self.store.set(CLIENT_CONFIG_ACCOUNT, &serde_json::to_string(&cfg)?)
    }

    pub fn clear_client_config(&self) -> AppResult<()> {
        self.store.delete(CLIENT_CONFIG_ACCOUNT)
    }

    // ----- connect / disconnect -----

    /// Run the OAuth flow. `open_browser` opens the system browser at the URL.
    /// Returns the connected account id; the caller then starts a sync.
    pub async fn connect(&self, open_browser: impl FnOnce(&str) -> AppResult<()>, cancel: Arc<Notify>) -> AppResult<String> {
        let cfg = self
            .client_config()?
            .ok_or_else(|| AppError::invalid("Add your Google OAuth client ID in Settings › Connections first."))?;
        cfg.validate()?;
        let (listener, port) = oauth_loopback::bind().await?;
        let redirect_uri = format!("http://127.0.0.1:{port}{}", oauth::CALLBACK_PATH);
        let pk = oauth_loopback::pkce();
        let state = oauth_loopback::random_token(24);
        let url = oauth::authorize_url(&self.ep, &cfg, &redirect_uri, &state, &pk.challenge);
        open_browser(&url)?;
        let params = oauth_loopback::await_callback(listener, oauth::CALLBACK_PATH, &state, CONNECT_TIMEOUT, cancel, "Google Calendar").await?;
        let code = params.get("code").cloned().unwrap_or_default();
        let (tokens, identity) = oauth::exchange_code(&self.http, &self.ep, &cfg, &code, &pk.verifier, &redirect_uri, self.clock.now_ms()).await?;
        if !tokens.has_required_scopes() {
            // Granular consent lets users untick scopes; don't keep a half-working grant.
            let _ = oauth::revoke(&self.http, &self.ep, &tokens).await;
            return Err(AppError::new(
                ErrorCode::PermissionDenied,
                "StudySpace needs both read-only permissions (see your calendar list and view events). Connect again and keep both boxes ticked.",
            ));
        }
        let now = self.clock.now_ms();
        let account_id = self.db.tx(|tx| {
            let existing: Option<String> = tx
                .query_row("SELECT id FROM calendar_account WHERE provider = 'google' AND subject = ?1", [&identity.subject], |r| r.get(0))
                .optional()?;
            let id = existing.unwrap_or_else(new_id);
            tx.execute(
                "INSERT INTO calendar_account(id, provider, subject, email, vault_ref, scopes, status, last_error, connected_at, updated_at)
                 VALUES (?1, 'google', ?2, ?3, ?4, ?5, 'connected', NULL, ?6, ?6)
                 ON CONFLICT(id) DO UPDATE SET email = excluded.email, scopes = excluded.scopes, status = 'connected', last_error = NULL,
                   connected_at = excluded.connected_at, updated_at = excluded.updated_at",
                params![id, identity.subject, identity.email, format!("{VAULT_PREFIX}{id}"), tokens.scope, now],
            )?;
            Ok(id)
        })?;
        self.store.set(&format!("{VAULT_PREFIX}{account_id}"), &serde_json::to_string(&tokens)?)?;
        Ok(account_id)
    }

    /// Disconnect: stop using the account, revoke its token (best effort), delete it from
    /// the vault. `purge` also deletes cached calendars/events; otherwise the cache is kept
    /// but no longer counts as busy time. Nothing is deleted on Google's side (T23).
    pub async fn disconnect(&self, account_id: &str, purge: bool) -> AppResult<bool> {
        // Serialize with token refresh so a refresh in flight can't re-save the token
        // after it is revoked and deleted (review M7).
        let token_guard = self.token_lock.lock().await;
        let vault = format!("{VAULT_PREFIX}{account_id}");
        if let Some(json) = self.store.get(&vault)? {
            if let Ok(tokens) = serde_json::from_str::<GoogleTokens>(&json) {
                for attempt in 0..2 {
                    match oauth::revoke(&self.http, &self.ep, &tokens).await {
                        Ok(()) => break,
                        Err(e) => {
                            tracing::warn!("google token revocation attempt {} failed: {}", attempt + 1, e.message);
                            tokio::time::sleep(Duration::from_millis(self.backoff_base_ms / 4)).await;
                        }
                    }
                }
            }
        }
        self.store.delete(&vault)?;
        drop(token_guard);
        let before = self.busy_snapshot()?;
        self.db.tx(|tx| {
            let n = tx.execute(
                "UPDATE calendar_account SET status = 'disconnected', updated_at = ?2 WHERE id = ?1",
                params![account_id, self.clock.now_ms()],
            )?;
            if n == 0 {
                return Err(AppError::not_found("Calendar account"));
            }
            tx.execute("UPDATE sync_state SET sync_token = NULL WHERE calendar_id IN (SELECT id FROM calendar WHERE account_id = ?1)", [account_id])?;
            if purge {
                tx.execute("DELETE FROM calendar_event WHERE account_id = ?1", [account_id])?;
                tx.execute("DELETE FROM sync_state WHERE calendar_id IN (SELECT id FROM calendar WHERE account_id = ?1)", [account_id])?;
                tx.execute("DELETE FROM calendar WHERE account_id = ?1", [account_id])?;
                tx.execute("DELETE FROM calendar_account WHERE id = ?1", [account_id])?;
            }
            Ok(())
        })?;
        self.bump_if_changed(&before)
    }

    // ----- calendar choices -----

    pub fn set_selected(&self, calendar_id: &str, selected: bool) -> AppResult<bool> {
        let before = self.busy_snapshot()?;
        self.db.tx(|tx| {
            let n = tx.execute("UPDATE calendar SET selected = ?2, updated_at = ?3 WHERE id = ?1", params![calendar_id, selected as i64, self.clock.now_ms()])?;
            if n == 0 {
                return Err(AppError::not_found("Calendar"));
            }
            if !selected {
                // Keep only what is needed: an unselected calendar's events are dropped.
                tx.execute("DELETE FROM calendar_event WHERE calendar_id = ?1", [calendar_id])?;
                tx.execute("DELETE FROM sync_state WHERE calendar_id = ?1", [calendar_id])?;
            }
            Ok(())
        })?;
        self.bump_if_changed(&before)
    }

    pub fn set_policy(&self, calendar_id: &str, tentative_busy: bool, all_day_busy: bool, privacy_generic: bool) -> AppResult<bool> {
        let before = self.busy_snapshot()?;
        self.db.tx(|tx| {
            let prev_privacy: Option<i64> = tx.query_row("SELECT privacy_generic FROM calendar WHERE id = ?1", [calendar_id], |r| r.get(0)).optional()?;
            let Some(prev_privacy) = prev_privacy else { return Err(AppError::not_found("Calendar")) };
            tx.execute(
                "UPDATE calendar SET tentative_busy = ?2, all_day_busy = ?3, privacy_generic = ?4, updated_at = ?5 WHERE id = ?1",
                params![calendar_id, tentative_busy as i64, all_day_busy as i64, privacy_generic as i64, self.clock.now_ms()],
            )?;
            if privacy_generic && prev_privacy == 0 {
                // Privacy on: forget stored titles immediately.
                tx.execute("UPDATE calendar_event SET summary = NULL WHERE calendar_id = ?1", [calendar_id])?;
            } else if !privacy_generic && prev_privacy == 1 {
                // Privacy off: titles return with the next (forced full) sync.
                tx.execute("UPDATE sync_state SET sync_token = NULL WHERE calendar_id = ?1", [calendar_id])?;
            }
            Ok(())
        })?;
        self.bump_if_changed(&before)
    }

    // ----- availability change detection -----

    fn horizon(&self) -> AppResult<(i64, i64, chrono_tz::Tz)> {
        let s = settings::get(&self.db)?;
        let tz = parse_tz(&s.timezone).unwrap_or(chrono_tz::UTC);
        let now = self.clock.now_ms();
        Ok((now, now + s.preferences.schedule.horizon_days * MS_PER_DAY, tz))
    }

    fn busy_snapshot(&self) -> AppResult<Vec<(i64, i64)>> {
        let (from, to, tz) = self.horizon()?;
        self.db.with(|c| Ok(busy_signature(&planner::load_events(c, from, to, tz)?, from, to)))
    }

    /// Bump the planning revision only when busy time in the horizon really changed.
    fn bump_if_changed(&self, before: &[(i64, i64)]) -> AppResult<bool> {
        let after = self.busy_snapshot()?;
        if after.as_slice() == before {
            return Ok(false);
        }
        self.db.tx(|tx| {
            planning_revision::bump(tx, "calendar changed")?;
            Ok(())
        })?;
        Ok(true)
    }

    // ----- tokens -----

    async fn access_token(&self, account_id: &str, force_refresh: bool) -> Result<String, TokenErr> {
        let _guard = self.token_lock.lock().await;
        let vault = format!("{VAULT_PREFIX}{account_id}");
        let json = self.store.get(&vault).map_err(TokenErr::Other)?.ok_or_else(|| TokenErr::NeedsReauth("missing_token".into()))?;
        let tokens: GoogleTokens = serde_json::from_str(&json).map_err(|_| TokenErr::NeedsReauth("unreadable_token".into()))?;
        let now = self.clock.now_ms();
        if !force_refresh && tokens.expires_at - 60_000 > now {
            return Ok(tokens.access_token);
        }
        let cfg = self
            .client_config()
            .map_err(TokenErr::Other)?
            .ok_or_else(|| TokenErr::Other(AppError::invalid("The Google OAuth client ID is missing. Add it in Settings › Connections.")))?;
        match oauth::refresh(&self.http, &self.ep, &cfg, &tokens, now).await {
            Ok(next) => {
                // Persist the refreshed set atomically (single vault write).
                self.store.set(&vault, &serde_json::to_string(&next).map_err(|e| TokenErr::Other(e.into()))?).map_err(TokenErr::Other)?;
                Ok(next.access_token)
            }
            Err(RefreshError::Terminal(code)) => Err(TokenErr::NeedsReauth(code)),
            Err(RefreshError::Transient(e)) => Err(TokenErr::Other(e)),
        }
    }

    fn mark_needs_reauth(&self, account_id: &str, code: &str) -> AppResult<String> {
        let now = self.clock.now_ms();
        let connected_at: i64 = self
            .db
            .with(|c| Ok(c.query_row("SELECT connected_at FROM calendar_account WHERE id = ?1", [account_id], |r| r.get(0)).optional()?))?
            .unwrap_or(now);
        let age = now - connected_at;
        let msg = if code == "invalid_grant" && (6 * MS_PER_DAY..=8 * MS_PER_DAY).contains(&age) {
            "Google ended this sign-in after 7 days, which happens while your Google Cloud OAuth app is in Testing mode. Reconnect, or publish the OAuth app to remove the limit.".to_string()
        } else {
            "Google sign-in expired or was revoked. Reconnect Google Calendar to resume syncing; cached busy times are kept.".to_string()
        };
        self.db.with(|c| {
            c.execute(
                "UPDATE calendar_account SET status = 'needs_reauth', last_error = ?2, updated_at = ?3 WHERE id = ?1",
                params![account_id, msg, now],
            )?;
            Ok(())
        })?;
        Ok(msg)
    }

    /// Call the API with the account's token: refresh once on 401, back off on rate limits.
    async fn call<T, F, Fut>(&self, account_id: &str, mut f: F) -> Result<T, ApiError>
    where
        F: FnMut(String) -> Fut,
        Fut: std::future::Future<Output = Result<T, ApiError>>,
    {
        let mut refreshed = false;
        let mut rate_attempts = 0u32;
        loop {
            let token = match self.access_token(account_id, false).await {
                Ok(t) => t,
                Err(TokenErr::NeedsReauth(code)) => {
                    let msg = self.mark_needs_reauth(account_id, &code).map_err(ApiError::Other)?;
                    return Err(ApiError::Other(AppError::new(ErrorCode::AuthRequired, msg)));
                }
                Err(TokenErr::Other(e)) => return Err(ApiError::Other(e)),
            };
            match f(token).await {
                Err(ApiError::Unauthorized) if !refreshed => {
                    refreshed = true;
                    match self.access_token(account_id, true).await {
                        Ok(_) => continue,
                        Err(TokenErr::NeedsReauth(code)) => {
                            let msg = self.mark_needs_reauth(account_id, &code).map_err(ApiError::Other)?;
                            return Err(ApiError::Other(AppError::new(ErrorCode::AuthRequired, msg)));
                        }
                        Err(TokenErr::Other(e)) => return Err(ApiError::Other(e)),
                    }
                }
                Err(ApiError::Unauthorized) => {
                    let msg = self.mark_needs_reauth(account_id, "unauthorized").map_err(ApiError::Other)?;
                    return Err(ApiError::Other(AppError::new(ErrorCode::AuthRequired, msg)));
                }
                Err(ApiError::RateLimited) if rate_attempts < 3 => {
                    let jitter = rand::rng().random_range(0..=self.backoff_base_ms.max(1));
                    tokio::time::sleep(Duration::from_millis(self.backoff_base_ms * (1 << rate_attempts) + jitter)).await;
                    rate_attempts += 1;
                }
                other => return other,
            }
        }
    }

    // ----- sync -----

    fn connected_accounts(&self) -> AppResult<Vec<String>> {
        self.db.with(|c| {
            let mut st = c.prepare("SELECT id FROM calendar_account WHERE provider = 'google' AND status = 'connected' ORDER BY connected_at")?;
            let rows = st.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
            Ok(rows)
        })
    }

    /// Sync every connected account. Overlapping calls are skipped (`skipped: true`).
    /// With no connected account, nothing touches the network (polling is a no-op, T23).
    pub async fn sync_all(&self) -> AppResult<SyncReport> {
        let Ok(_guard) = self.sync_lock.try_lock() else {
            return Ok(SyncReport { skipped: true, ..Default::default() });
        };
        let accounts = self.connected_accounts()?;
        let mut report = SyncReport { accounts: accounts.len(), ..Default::default() };
        if accounts.is_empty() {
            return Ok(report);
        }
        let before = self.busy_snapshot()?;
        for account_id in &accounts {
            if let Err(e) = self.sync_account(account_id, &mut report).await {
                report.errors.push(e.message.clone());
                let status_now: String = self
                    .db
                    .with(|c| Ok(c.query_row("SELECT status FROM calendar_account WHERE id = ?1", [account_id], |r| r.get(0))?))
                    .unwrap_or_default();
                if status_now == "connected" {
                    let _ = self.db.with(|c| {
                        c.execute("UPDATE calendar_account SET last_error = ?2 WHERE id = ?1", params![account_id, e.message])?;
                        Ok(())
                    });
                }
            } else {
                let _ = self.db.with(|c| {
                    c.execute("UPDATE calendar_account SET last_error = NULL WHERE id = ?1 AND status = 'connected'", [account_id])?;
                    Ok(())
                });
            }
        }
        report.availability_changed = self.bump_if_changed(&before)?;
        Ok(report)
    }

    async fn sync_account(&self, account_id: &str, report: &mut SyncReport) -> AppResult<()> {
        // 1. Calendar list (paginated).
        let mut entries: Vec<CalendarListEntry> = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let p = page.clone();
            let res = self
                .call(account_id, |tok| {
                    let p = p.clone();
                    async move { api::calendar_list(&self.http, &self.ep, &tok, p.as_deref()).await }
                })
                .await
                .map_err(AppError::from)?;
            entries.extend(res.items);
            match res.next_page_token {
                Some(t) => page = Some(t),
                None => break,
            }
        }
        self.upsert_calendars(account_id, &entries)?;

        // 2. Events for each selected calendar.
        let calendars: Vec<(String, String, Option<String>, bool, Option<String>, Option<String>, Option<i64>)> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT cal.id, cal.remote_id, cal.timezone, cal.privacy_generic, s.sync_token, s.query_fingerprint, s.last_full_sync_at
                 FROM calendar cal LEFT JOIN sync_state s ON s.calendar_id = cal.id
                 WHERE cal.account_id = ?1 AND cal.selected = 1 AND cal.removed_at IS NULL AND cal.is_app_owned = 0
                 ORDER BY cal.is_primary DESC, cal.summary",
            )?;
            let rows = st
                .query_map([account_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0, r.get(4)?, r.get(5)?, r.get(6)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?;
        let mut first_err: Option<AppError> = None;
        for (cal_id, remote_id, tz, privacy, token, fingerprint, last_full) in calendars {
            let now = self.clock.now_ms();
            let needs_full = token.is_none()
                || fingerprint.as_deref() != Some(QUERY_FINGERPRINT)
                || last_full.map(|t| now - t >= FULL_RESYNC_AFTER_MS).unwrap_or(true);
            let result = if needs_full {
                self.full_sync_calendar(account_id, &cal_id, &remote_id, tz.as_deref(), privacy).await.map(|_| report.full_syncs += 1)
            } else {
                match self.incremental_sync_calendar(account_id, &cal_id, &remote_id, tz.as_deref(), privacy, token.as_deref().unwrap_or_default()).await {
                    Ok(()) => {
                        report.incremental_syncs += 1;
                        Ok(())
                    }
                    // 410: the token is no longer valid → staged full resync (old cache kept until it succeeds).
                    Err(ApiError::SyncTokenInvalid) => {
                        tracing::info!("sync token invalid for a calendar; running staged full resync");
                        self.full_sync_calendar(account_id, &cal_id, &remote_id, tz.as_deref(), privacy).await.map(|_| report.full_syncs += 1)
                    }
                    Err(e) => Err(e),
                }
            };
            match result {
                Ok(()) => report.calendars_synced += 1,
                Err(e) => {
                    let e: AppError = e.into();
                    record_attempt_failure(&self.db, &cal_id, self.clock.now_ms(), &e.message)?;
                    if e.code == ErrorCode::AuthRequired {
                        return Err(e);
                    }
                    first_err.get_or_insert(e);
                }
            }
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    fn upsert_calendars(&self, account_id: &str, entries: &[CalendarListEntry]) -> AppResult<()> {
        let now = self.clock.now_ms();
        self.db.tx(|tx| {
            let mut seen = Vec::new();
            for e in entries.iter().filter(|e| !e.deleted) {
                seen.push(e.id.clone());
                let name = e.summary_override.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| e.summary.clone());
                let existing: Option<String> =
                    tx.query_row("SELECT id FROM calendar WHERE account_id = ?1 AND remote_id = ?2", params![account_id, e.id], |r| r.get(0)).optional()?;
                match existing {
                    Some(id) => {
                        tx.execute(
                            "UPDATE calendar SET summary = ?2, timezone = ?3, access_role = ?4, is_primary = ?5, removed_at = NULL, updated_at = ?6 WHERE id = ?1",
                            params![id, name, e.time_zone, e.access_role, e.primary as i64, now],
                        )?;
                    }
                    None => {
                        // Default selection: the primary calendar only; the user chooses others.
                        tx.execute(
                            "INSERT INTO calendar(id, account_id, remote_id, summary, timezone, access_role, selected, is_primary, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)",
                            params![new_id(), account_id, e.id, name, e.time_zone, e.access_role, e.primary as i64, now],
                        )?;
                    }
                }
            }
            // Calendars no longer in the list (unsubscribed/deleted): stop using their events.
            let mut st = tx.prepare("SELECT id, remote_id FROM calendar WHERE account_id = ?1 AND removed_at IS NULL")?;
            let rows: Vec<(String, String)> = st.query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            drop(st);
            for (id, remote) in rows {
                if !seen.contains(&remote) {
                    tx.execute("UPDATE calendar SET removed_at = ?2, selected = 0 WHERE id = ?1", params![id, now])?;
                    tx.execute("DELETE FROM calendar_event WHERE calendar_id = ?1", [&id])?;
                    tx.execute("DELETE FROM sync_state WHERE calendar_id = ?1", [&id])?;
                }
            }
            Ok(())
        })
    }

    async fn full_sync_calendar(&self, account_id: &str, cal_id: &str, remote_id: &str, tz: Option<&str>, privacy: bool) -> Result<(), ApiError> {
        let now = self.clock.now_ms();
        let rfc = |ms: i64| DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let (time_min, time_max) = (rfc(now - WINDOW_PAST_MS), rfc(now + WINDOW_FUTURE_MS));
        // Stage every page in memory; nothing is written until the last page arrives.
        let mut staged: Vec<Mapped> = Vec::new();
        let mut page: Option<String> = None;
        let mut response_tz: Option<String> = None;
        let sync_token = loop {
            let q = EventsQuery { sync_token: None, page_token: page.clone(), time_min: Some(time_min.clone()), time_max: Some(time_max.clone()) };
            let res = self.call(account_id, |tok| {
                let q = q.clone();
                async move { api::events_list(&self.http, &self.ep, &tok, remote_id, &q).await }
            })
            .await?;
            response_tz = response_tz.or(res.time_zone.clone());
            let cal_tz = tz.map(String::from).or_else(|| response_tz.clone());
            staged.extend(res.items.iter().map(|e| map_event(e, cal_tz.as_deref(), privacy)));
            match (res.next_page_token, res.next_sync_token) {
                (Some(p), _) => page = Some(p),
                (None, Some(t)) => break t,
                (None, None) => return Err(ApiError::Other(AppError::new(ErrorCode::ProviderError, "Google returned no sync token."))),
            }
        };
        let done = self.clock.now_ms();
        self.db
            .tx(|tx| {
                if let Some(t) = &response_tz {
                    tx.execute("UPDATE calendar SET timezone = COALESCE(timezone, ?2) WHERE id = ?1", params![cal_id, t])?;
                }
                apply_full(tx, account_id, cal_id, &staged, &sync_token, done)
            })
            .map_err(ApiError::Other)
    }

    async fn incremental_sync_calendar(&self, account_id: &str, cal_id: &str, remote_id: &str, tz: Option<&str>, privacy: bool, token: &str) -> Result<(), ApiError> {
        let mut staged: Vec<Mapped> = Vec::new();
        let mut page: Option<String> = None;
        let next_token = loop {
            let q = EventsQuery { sync_token: Some(token.to_string()), page_token: page.clone(), time_min: None, time_max: None };
            let res = self.call(account_id, |tok| {
                let q = q.clone();
                async move { api::events_list(&self.http, &self.ep, &tok, remote_id, &q).await }
            })
            .await?;
            let cal_tz = tz.map(String::from).or(res.time_zone.clone());
            staged.extend(res.items.iter().map(|e| map_event(e, cal_tz.as_deref(), privacy)));
            match (res.next_page_token, res.next_sync_token) {
                (Some(p), _) => page = Some(p),
                (None, Some(t)) => break t,
                (None, None) => return Err(ApiError::Other(AppError::new(ErrorCode::ProviderError, "Google returned no sync token."))),
            }
        };
        let now = self.clock.now_ms();
        self.db.tx(|tx| apply_incremental(tx, account_id, cal_id, &staged, &next_token, now)).map_err(ApiError::Other)
    }

    // ----- status -----

    pub fn status(&self, poll_minutes: i64, syncing: bool) -> AppResult<CalendarStatus> {
        let cfg = self.client_config()?;
        let now = self.clock.now_ms();
        let accounts: Vec<AccountDto> = self.db.with(|c| {
            let mut st = c.prepare(
                "SELECT id, email, status, last_error, connected_at FROM calendar_account WHERE provider = 'google' AND status <> 'disconnected' ORDER BY connected_at",
            )?;
            let mut accts: Vec<AccountDto> = st
                .query_map([], |r| {
                    Ok(AccountDto { id: r.get(0)?, email: r.get(1)?, status: r.get(2)?, last_error: r.get(3)?, connected_at: r.get(4)?, calendars: vec![] })
                })?
                .collect::<Result<_, _>>()?;
            let mut cs = c.prepare(
                "SELECT cal.id, cal.summary, cal.timezone, cal.access_role, cal.is_primary, cal.selected, cal.tentative_busy, cal.all_day_busy,
                        cal.privacy_generic, cal.removed_at, s.last_success_at, COALESCE(s.status, 'never'), s.error,
                        (SELECT count(*) FROM calendar_event e WHERE e.calendar_id = cal.id)
                 FROM calendar cal LEFT JOIN sync_state s ON s.calendar_id = cal.id
                 WHERE cal.account_id = ?1 AND cal.is_app_owned = 0
                 ORDER BY cal.is_primary DESC, cal.removed_at IS NOT NULL, cal.summary COLLATE NOCASE",
            )?;
            for a in accts.iter_mut() {
                a.calendars = cs
                    .query_map([&a.id], |r| {
                        Ok(CalendarDto {
                            id: r.get(0)?,
                            summary: r.get(1)?,
                            time_zone: r.get(2)?,
                            access_role: r.get(3)?,
                            primary: r.get::<_, i64>(4)? != 0,
                            selected: r.get::<_, i64>(5)? != 0,
                            tentative_busy: r.get::<_, i64>(6)? != 0,
                            all_day_busy: r.get::<_, i64>(7)? != 0,
                            privacy_generic: r.get::<_, i64>(8)? != 0,
                            removed: r.get::<_, Option<i64>>(9)?.is_some(),
                            last_success_at: r.get(10)?,
                            sync_status: r.get(11)?,
                            error: r.get(12)?,
                            event_count: r.get(13)?,
                        })
                    })?
                    .collect::<Result<_, _>>()?;
            }
            Ok(accts)
        })?;
        let connected: Vec<&AccountDto> = accounts.iter().filter(|a| a.status == "connected").collect();
        // Includes needs-reauth accounts: their cached busy times are still used, so the
        // UI must be able to say when they were last synced.
        let selected: Vec<&CalendarDto> = accounts.iter().flat_map(|a| a.calendars.iter()).filter(|c| c.selected && !c.removed).collect();
        // Oldest success across selected calendars; None until every one has synced once.
        let last_success_at = if selected.iter().all(|c| c.last_success_at.is_some()) {
            selected.iter().filter_map(|c| c.last_success_at).min()
        } else {
            None
        };
        let (last_attempt_at, last_error): (Option<i64>, Option<String>) = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT max(s.last_attempt_at), (SELECT s2.error FROM sync_state s2 JOIN calendar c2 ON c2.id = s2.calendar_id
                     WHERE s2.status = 'error' AND c2.selected = 1 ORDER BY s2.last_attempt_at DESC LIMIT 1)
                 FROM sync_state s JOIN calendar cal ON cal.id = s.calendar_id JOIN calendar_account a ON a.id = cal.account_id
                 WHERE a.status = 'connected' AND cal.selected = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        })?;
        let account_error = accounts.iter().find_map(|a| a.last_error.clone());
        let state = if cfg.is_none() && accounts.is_empty() {
            "not_configured"
        } else if accounts.iter().any(|a| a.status == "needs_reauth") {
            "needs_reauth"
        } else if connected.is_empty() {
            "not_connected"
        } else if last_error.is_some() || account_error.is_some() {
            "error"
        } else {
            "connected"
        };
        let stale = !connected.is_empty() && last_success_at.map(|t| now - t > 2 * poll_minutes * 60_000).unwrap_or(true);
        let err_text = last_error.clone().or(account_error);
        let offline = err_text.as_deref().map(|e| e.contains("Could not reach")).unwrap_or(false);
        let error_kind = err_text.as_deref().map(|e| {
            if e.contains("Could not reach") {
                "offline"
            } else if e.contains("rate-limiting") {
                "rate_limited"
            } else {
                "provider"
            }
        });
        let events_cached: i64 = selected.iter().map(|c| c.event_count).sum();
        let calendars_synced = selected.iter().filter(|c| c.last_success_at.is_some()).count() as i64;
        let last_full: Option<i64> = self.db.with(|c| {
            Ok(c.query_row(
                "SELECT min(s.last_full_sync_at) FROM sync_state s JOIN calendar cal ON cal.id = s.calendar_id
                 JOIN calendar_account a ON a.id = cal.account_id WHERE a.status = 'connected' AND cal.selected = 1",
                [],
                |r| r.get(0),
            )?)
        })?;
        Ok(CalendarStatus {
            configured: cfg.is_some(),
            client_id_hint: cfg.as_ref().map(|c| {
                let id = c.client_id.trim();
                let short: String = id.chars().take(12).collect();
                format!("{short}…")
            }),
            has_client_secret: cfg.as_ref().map(|c| c.client_secret.is_some()).unwrap_or(false),
            state: state.to_string(),
            accounts,
            last_success_at,
            last_attempt_at,
            last_error: err_text,
            stale,
            offline,
            error_kind: error_kind.map(String::from),
            events_cached,
            calendars_synced,
            window_end_at: last_full.map(|t| t + WINDOW_FUTURE_MS),
            syncing,
            poll_minutes,
        })
    }
}

#[cfg(test)]
mod tests;
