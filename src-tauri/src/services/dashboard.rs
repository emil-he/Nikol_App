//! Cross-feature read models for the shell (sidebar counts) and Overview.

use crate::domain::intervals as iv;
use crate::domain::time::{local_date, local_day_start_ms, parse_tz};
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

/// Today's study capacity for the Overview (spec §3.1). Every number traces to
/// stored rules, calendar busy time and planned blocks.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodaySummary {
    pub date: String,
    pub day_start: i64,
    pub day_end: i64,
    /// Free study-window time today (windows − protected − calendar busy), capped by the daily maximum.
    pub available_s: i64,
    /// The same, from now until the end of the day.
    pub remaining_available_s: i64,
    pub daily_max_s: i64,
    /// Planned blocks today (planned, in progress, completed).
    pub planned_s: i64,
    pub completed_planned_s: i64,
    pub has_study_windows: bool,
}

/// Free study time between `from` and `to`: study windows − protected time − calendar busy −
/// already planned blocks, each local day capped at the daily maximum. Used for the
/// suggestions footer ("of about X h available before Midterm").
pub fn free_study_s(c: &rusqlite::Connection, from: i64, to: i64) -> AppResult<i64> {
    if to <= from {
        return Ok(0);
    }
    let (tz_name, json): (String, String) = c.query_row("SELECT timezone, preferences_json FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let prefs: crate::services::settings::Preferences = serde_json::from_str(&json).unwrap_or_default();
    let tz = parse_tz(&tz_name)?;
    let (rules, exceptions) = crate::services::planner::load_rules(c)?;
    let ex = crate::domain::availability::expand(&rules, &exceptions, tz, from - 86_400_000, to + 86_400_000);
    let busy: Vec<(i64, i64)> = crate::services::planner::load_events(c, from, to, tz)?.into_iter().map(|(b, _, _)| (b.start, b.end)).collect();
    let mut st = c.prepare("SELECT start_at, end_at FROM schedule_block WHERE state IN ('planned','in_progress') AND end_at > ?1 AND start_at < ?2")?;
    let planned: Vec<(i64, i64)> = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let free = iv::subtract(&iv::subtract(&iv::subtract(&iv::clip(&ex.windows, from, to), &ex.protected), &iv::normalize(busy)), &iv::normalize(planned));
    let cap = prefs.schedule.max_study_minutes_per_day * 60;
    let mut total = 0;
    let mut day = local_date(from, tz);
    loop {
        let d0 = local_day_start_ms(day, tz);
        if d0 >= to {
            break;
        }
        let next = day.succ_opt().unwrap_or(day);
        let d1 = local_day_start_ms(next, tz);
        total += (iv::total(&iv::clip(&free, d0.max(from), d1.min(to))) / 1000).min(cap);
        if next == day {
            break;
        }
        day = next;
    }
    Ok(total)
}

pub fn today(db: &Db, now: i64) -> AppResult<TodaySummary> {
    db.with(|c| {
        let (tz_name, json): (String, String) = c.query_row("SELECT timezone, preferences_json FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let prefs: crate::services::settings::Preferences = serde_json::from_str(&json).unwrap_or_default();
        let tz = parse_tz(&tz_name)?;
        let date = local_date(now, tz);
        let d0 = local_day_start_ms(date, tz);
        let d1 = local_day_start_ms(date.succ_opt().unwrap_or(date), tz);
        let (rules, exceptions) = crate::services::planner::load_rules(c)?;
        let ex = crate::domain::availability::expand(&rules, &exceptions, tz, d0 - 86_400_000, d1 + 86_400_000);
        let busy: Vec<(i64, i64)> = crate::services::planner::load_events(c, d0, d1, tz)?.into_iter().map(|(b, _, _)| (b.start, b.end)).collect();
        let free = iv::subtract(&iv::subtract(&iv::clip(&ex.windows, d0, d1), &ex.protected), &iv::normalize(busy));
        let daily_max_s = prefs.schedule.max_study_minutes_per_day * 60;
        let available_s = (iv::total(&free) / 1000).min(daily_max_s);
        let remaining_available_s = (iv::total(&iv::clip(&free, now.max(d0), d1)) / 1000).min(daily_max_s);
        let (planned_s, completed_planned_s): (i64, i64) = c.query_row(
            "SELECT COALESCE(sum(min(end_at, ?2) - max(start_at, ?1)), 0) / 1000,
                    COALESCE(sum(CASE WHEN state = 'completed' THEN min(end_at, ?2) - max(start_at, ?1) ELSE 0 END), 0) / 1000
             FROM schedule_block WHERE state IN ('planned','in_progress','completed') AND end_at > ?1 AND start_at < ?2",
            params![d0, d1],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(TodaySummary {
            date: date.format("%Y-%m-%d").to_string(),
            day_start: d0,
            day_end: d1,
            available_s,
            remaining_available_s,
            daily_max_s,
            planned_s,
            completed_planned_s,
            has_study_windows: !ex.windows.is_empty(),
        })
    })
}
