//! Monotonic "planning input revision". Any change that can affect the schedule
//! (tasks, deadlines, availability, calendar busy time, preferences, mastery-driven
//! revision workload) bumps it inside the same transaction. A plan preview records
//! the revision it was computed from; applying a preview computed from an older
//! revision is rejected as `stale_revision` (spec §10.4).

use crate::error::AppResult;
use rusqlite::{params, Connection, OptionalExtension};

const KEY: &str = "planning_revision";
const REASON_KEY: &str = "planning_revision_reason";

pub fn current(c: &Connection) -> AppResult<i64> {
    let v: Option<String> = c.query_row("SELECT value FROM app_meta WHERE key = ?1", [KEY], |r| r.get(0)).optional()?;
    Ok(v.and_then(|s| s.parse().ok()).unwrap_or(0))
}

pub fn last_reason(c: &Connection) -> AppResult<Option<String>> {
    Ok(c.query_row("SELECT value FROM app_meta WHERE key = ?1", [REASON_KEY], |r| r.get(0)).optional()?)
}

pub fn bump(c: &Connection, reason: &str) -> AppResult<i64> {
    let next = current(c)? + 1;
    c.execute(
        "INSERT INTO app_meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![KEY, next.to_string()],
    )?;
    c.execute(
        "INSERT INTO app_meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![REASON_KEY, reason],
    )?;
    Ok(next)
}
