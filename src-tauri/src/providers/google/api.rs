//! Calendar API v3 calls used for read-only busy-time sync.
//! Rules (verified 2026-12-01, docs/CALENDAR_SYNC.md §1):
//! * `syncToken` cannot be combined with timeMin/timeMax/updatedMin/q/orderBy/iCalUID/
//!   extended-property filters; other parameters must match the initial full sync.
//! * Incremental results always include deleted entries; `showDeleted=false` is not
//!   allowed with a sync token (we never send showDeleted).
//! * `nextPageToken` and `nextSyncToken` are mutually exclusive; the sync token is on the last page.
//! * An expired/invalid sync token returns HTTP 410 GONE → wipe and full resync.

use super::GoogleEndpoints;
use crate::error::{AppError, ErrorCode};
use serde::Deserialize;

/// Page size: the documented maximum for events.list.
pub const EVENTS_PAGE_SIZE: u32 = 2500;
pub const CALENDAR_LIST_PAGE_SIZE: u32 = 250;

#[derive(Debug)]
pub enum ApiError {
    /// 401: access token rejected (refresh once, then needs reauth).
    Unauthorized,
    /// 410: sync token invalid/expired → staged full resync.
    SyncTokenInvalid,
    /// 403 rateLimitExceeded/userRateLimitExceeded or 429.
    RateLimited,
    Other(AppError),
}

impl From<ApiError> for AppError {
    fn from(e: ApiError) -> Self {
        match e {
            ApiError::Unauthorized => AppError::new(ErrorCode::AuthRequired, "Google Calendar access was rejected. Reconnect to continue."),
            ApiError::SyncTokenInvalid => AppError::new(ErrorCode::ProviderError, "Google asked for a full resync."),
            ApiError::RateLimited => AppError::new(ErrorCode::QuotaExhausted, "Google Calendar is rate-limiting requests. StudySpace will retry later.").retryable(true),
            ApiError::Other(e) => e,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarListEntry {
    pub id: String,
    #[serde(default)]
    pub summary: String,
    pub summary_override: Option<String>,
    pub time_zone: Option<String>,
    pub access_role: Option<String>,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarListPage {
    #[serde(default)]
    pub items: Vec<CalendarListEntry>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GTime {
    pub date: Option<String>,
    pub date_time: Option<String>,
    pub time_zone: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attendee {
    #[serde(default, rename = "self")]
    pub is_self: bool,
    pub response_status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GEvent {
    pub id: String,
    pub status: Option<String>,
    pub summary: Option<String>,
    pub transparency: Option<String>,
    pub event_type: Option<String>,
    pub start: Option<GTime>,
    pub end: Option<GTime>,
    pub recurring_event_id: Option<String>,
    pub original_start_time: Option<GTime>,
    pub attendees: Option<Vec<Attendee>>,
    pub etag: Option<String>,
    pub updated: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventsPage {
    #[serde(default)]
    pub items: Vec<GEvent>,
    pub next_page_token: Option<String>,
    pub next_sync_token: Option<String>,
    pub time_zone: Option<String>,
}

/// Query for events.list. Exactly one of (`sync_token`) or (`time_min`/`time_max`) is used.
#[derive(Debug, Clone, Default)]
pub struct EventsQuery {
    pub sync_token: Option<String>,
    pub page_token: Option<String>,
    /// RFC 3339; full sync only.
    pub time_min: Option<String>,
    /// RFC 3339; full sync only.
    pub time_max: Option<String>,
}

async fn get_json<T: for<'de> Deserialize<'de>>(http: &reqwest::Client, url: url::Url, token: &str) -> Result<T, ApiError> {
    let resp = http
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| {
            tracing::debug!("google calendar request failed: {}", e.without_url());
            ApiError::Other(AppError::new(ErrorCode::Offline, "Could not reach Google Calendar. Check your internet connection; cached busy times are still used."))
        })?;
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return resp.json::<T>().await.map_err(|_| ApiError::Other(AppError::new(ErrorCode::ProviderError, "Unexpected response from Google Calendar.")));
    }
    let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
    let reason = body.pointer("/error/errors/0/reason").and_then(|v| v.as_str()).unwrap_or_default();
    Err(match status {
        401 => ApiError::Unauthorized,
        410 => ApiError::SyncTokenInvalid,
        429 => ApiError::RateLimited,
        403 if reason.contains("RateLimit") || reason.contains("rateLimit") || reason == "quotaExceeded" => ApiError::RateLimited,
        403 => ApiError::Other(AppError::new(ErrorCode::PermissionDenied, "Google Calendar denied access to this calendar.").retryable(false)),
        404 => ApiError::Other(AppError::new(ErrorCode::NotFound, "That calendar no longer exists or isn't shared with you.")),
        s => ApiError::Other(AppError::new(ErrorCode::ProviderError, format!("Google Calendar returned HTTP {s}.")).retryable(s >= 500)),
    })
}

pub async fn calendar_list(http: &reqwest::Client, ep: &GoogleEndpoints, token: &str, page_token: Option<&str>) -> Result<CalendarListPage, ApiError> {
    let mut url = url::Url::parse(&format!("{}/users/me/calendarList", ep.api_base)).map_err(|_| ApiError::Other(AppError::internal("bad api base")))?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("maxResults", &CALENDAR_LIST_PAGE_SIZE.to_string());
        if let Some(p) = page_token {
            q.append_pair("pageToken", p);
        }
    }
    get_json(http, url, token).await
}

/// Parameters shared by full and incremental syncs. Changing these requires a new
/// fingerprint (forces a full resync), because mixing parameter sets with a sync
/// token is undefined behaviour per the API docs.
pub const QUERY_FINGERPRINT: &str = "v1;singleEvents=true;maxResults=2500;window=-7d..+180d";

pub async fn events_list(http: &reqwest::Client, ep: &GoogleEndpoints, token: &str, calendar_id: &str, q: &EventsQuery) -> Result<EventsPage, ApiError> {
    let mut url = url::Url::parse(&format!("{}/calendars", ep.api_base)).map_err(|_| ApiError::Other(AppError::internal("bad api base")))?;
    url.path_segments_mut().map_err(|_| ApiError::Other(AppError::internal("bad api base")))?.push(calendar_id).push("events");
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("singleEvents", "true");
        qp.append_pair("maxResults", &EVENTS_PAGE_SIZE.to_string());
        if let Some(t) = &q.sync_token {
            qp.append_pair("syncToken", t);
        } else {
            if let Some(t) = &q.time_min {
                qp.append_pair("timeMin", t);
            }
            if let Some(t) = &q.time_max {
                qp.append_pair("timeMax", t);
            }
        }
        if let Some(p) = &q.page_token {
            qp.append_pair("pageToken", p);
        }
    }
    get_json(http, url, token).await
}
