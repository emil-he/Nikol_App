//! Cross-feature read models for the shell (sidebar counts) and Overview.

use crate::error::AppResult;
use crate::persistence::db::Db;
use rusqlite::params;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarCounts {
    /// Dated revision items that are due now in active courses — the same definition as
    /// `revision::Workload::due_now`, so the sidebar badge matches the Revision page.
    pub revision_due: i64,
    /// Unfinished assignments due within 7 days, in active courses.
    pub assignments_due_soon: i64,
}

pub fn sidebar_counts(db: &Db, now_ms: i64) -> AppResult<SidebarCounts> {
    db.with(|c| {
        let revision_due: i64 = c.query_row(
            "SELECT count(*) FROM revision_item r JOIN course co ON co.id = r.course_id
             WHERE co.archived_at IS NULL AND (r.state = 'open' OR (r.state = 'snoozed' AND r.snoozed_until <= ?1))
               AND r.due_at IS NOT NULL AND r.due_at <= ?1",
            params![now_ms],
            |r| r.get(0),
        )?;
        let assignments_due_soon: i64 = c.query_row(
            "SELECT count(*) FROM assignment a JOIN course co ON co.id = a.course_id
             WHERE co.archived_at IS NULL AND a.archived_at IS NULL
               AND a.status NOT IN ('completed','skipped','cancelled')
               AND a.due_at >= ?1 AND a.due_at < ?1 + 7 * 86400000",
            params![now_ms],
            |r| r.get(0),
        )?;
        Ok(SidebarCounts { revision_due, assignments_due_soon })
    })
}
