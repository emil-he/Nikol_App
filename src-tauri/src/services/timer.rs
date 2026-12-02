//! Global stopwatch and study-session log (spec §12).
//!
//! State machine: idle → running ⇄ paused → stopped_pending_save → saved | discarded.
//! Every transition is one SQLite transaction; displayed time is always derived
//! from persisted timestamps (`domain::timer`), never from UI counters.
//!
//! * One active session globally: `study_session.active_slot` is UNIQUE and set
//!   to 1 while a session is running, paused or awaiting save.
//! * Mutations that a user can double-trigger take a client `request_id`; the
//!   `request_journal` makes retries return the original result.
//! * Uncertain time (app not running, machine suspended, clock jumps) is
//!   recorded as `session_gap` rows and excluded until the user includes it.

use crate::domain::clock::{new_id, Clock};
use crate::domain::time::parse_tz;
use crate::domain::timer::{validate_allocations, Gap, GapReason, GapResolution, Interval, SessionTimes, MAX_SESSION_MS};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const ACTIVITIES: [&str; 9] = ["reading", "refresh", "active_recall", "review", "mock", "research", "writing", "group_work", "other"];

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PauseDto {
    pub start: i64,
    pub end: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GapDto {
    pub id: String,
    pub start: i64,
    pub end: i64,
    pub reason: String,
    pub resolution: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SegmentDto {
    pub id: String,
    pub ordinal: i64,
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
    pub allocation_s: i64,
    pub course_id: Option<String>,
    pub course_code: Option<String>,
    pub course_color: Option<String>,
    pub chapter_id: Option<String>,
    pub chapter_name: Option<String>,
    pub topic_id: Option<String>,
    pub assignment_id: Option<String>,
    pub activity: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    pub id: String,
    pub title: String,
    pub course_id: Option<String>,
    pub course_code: Option<String>,
    pub course_title: Option<String>,
    pub course_color: Option<String>,
    pub chapter_id: Option<String>,
    pub chapter_name: Option<String>,
    pub topic_id: Option<String>,
    pub topic_title: Option<String>,
    pub assignment_id: Option<String>,
    pub task_id: Option<String>,
    pub planned_block_id: Option<String>,
    pub activity: String,
    pub notes: String,
    pub focus_goal: String,
    pub state: String,
    pub origin: String,
    pub timezone: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    /// Measured net seconds at `snapshot_at` (pauses and uncertain time excluded).
    pub net_s: i64,
    /// Total paused seconds at `snapshot_at`.
    pub paused_s: i64,
    pub revision: i64,
    pub edited: bool,
    pub pauses: Vec<PauseDto>,
    pub gaps: Vec<GapDto>,
    pub segments: Vec<SegmentDto>,
}

/// Snapshot of the global timer. The UI adds `Date.now() - snapshotAt` to
/// `session.netS` only while `state == "running"` (repaint only).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimerState {
    pub session: Option<SessionDto>,
    pub snapshot_at: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attribution {
    pub title: Option<String>,
    pub course_id: Option<String>,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub assignment_id: Option<String>,
    pub task_id: Option<String>,
    pub planned_block_id: Option<String>,
    pub activity: Option<String>,
    pub notes: Option<String>,
    pub focus_goal: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProgress {
    pub task_id: String,
    pub remaining_s: Option<i64>,
    /// in_progress | partial | completed — set only when the user chooses it.
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInput {
    pub attribution: Option<Attribution>,
    pub task_progress: Option<TaskProgress>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualInput {
    pub attribution: Attribution,
    pub started_at: i64,
    pub ended_at: i64,
    /// Break minutes inside the entry; recorded as one pause at the end of the
    /// entry (documented rule for day-boundary attribution).
    pub break_s: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEdit {
    pub expected_revision: i64,
    pub attribution: Attribution,
    pub started_at: i64,
    pub ended_at: i64,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentInput {
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
    /// Required for allocation-only segments; ignored (derived) for time-ranged ones.
    pub allocation_s: Option<i64>,
    pub course_id: Option<String>,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub assignment_id: Option<String>,
    pub activity: Option<String>,
}

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

pub fn load_times(c: &Connection, id: &str) -> AppResult<SessionTimes> {
    let (started_at, ended_at): (i64, Option<i64>) =
        c.query_row("SELECT started_at, ended_at FROM study_session WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut st = c.prepare("SELECT start_at, end_at FROM pause_interval WHERE session_id = ?1 ORDER BY start_at")?;
    let pauses = st.query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    let mut st = c.prepare("SELECT start_at, end_at, reason, resolution FROM session_gap WHERE session_id = ?1 ORDER BY start_at")?;
    let gaps = st
        .query_map([id], |r| {
            Ok(Gap {
                interval: Interval::new(r.get(0)?, r.get(1)?),
                reason: match r.get::<_, String>(2)?.as_str() {
                    "app_not_running" => GapReason::AppNotRunning,
                    "clock_jump" => GapReason::ClockJump,
                    _ => GapReason::Suspended,
                },
                resolution: match r.get::<_, String>(3)?.as_str() {
                    "included" => GapResolution::Included,
                    "excluded" => GapResolution::Excluded,
                    _ => GapResolution::Pending,
                },
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SessionTimes { started_at, ended_at, pauses, gaps })
}

pub fn load_session(c: &Connection, id: &str, now: i64) -> AppResult<SessionDto> {
    let mut dto = c
        .query_row(
            "SELECT s.id, s.title, s.course_id, co.code, co.title, co.color, s.chapter_id, ch.name, s.topic_id, t.title,
                    s.assignment_id, s.task_id, s.planned_block_id, s.activity, s.notes, s.focus_goal, s.state, s.origin,
                    s.timezone, s.started_at, s.ended_at, s.revision, co.archived_at
             FROM study_session s
             LEFT JOIN course co ON co.id = s.course_id
             LEFT JOIN chapter ch ON ch.id = s.chapter_id
             LEFT JOIN topic t ON t.id = s.topic_id
             WHERE s.id = ?1",
            [id],
            |r| {
                let archived: Option<i64> = r.get(22)?;
                let color: Option<String> = r.get(5)?;
                Ok(SessionDto {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    course_id: r.get(2)?,
                    course_code: r.get(3)?,
                    course_title: r.get(4)?,
                    course_color: if archived.is_some() { color.map(|_| "slate".to_string()) } else { color },
                    chapter_id: r.get(6)?,
                    chapter_name: r.get(7)?,
                    topic_id: r.get(8)?,
                    topic_title: r.get(9)?,
                    assignment_id: r.get(10)?,
                    task_id: r.get(11)?,
                    planned_block_id: r.get(12)?,
                    activity: r.get(13)?,
                    notes: r.get(14)?,
                    focus_goal: r.get(15)?,
                    state: r.get(16)?,
                    origin: r.get(17)?,
                    timezone: r.get(18)?,
                    started_at: r.get(19)?,
                    ended_at: r.get(20)?,
                    revision: r.get(21)?,
                    edited: r.get::<_, i64>(21)? > 1,
                    net_s: 0,
                    paused_s: 0,
                    pauses: vec![],
                    gaps: vec![],
                    segments: vec![],
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::not_found("Study session"))?;
    let times = load_times(c, id)?;
    dto.net_s = times.net_seconds(now);
    let end = times.span_end(now);
    dto.paused_s = times.pauses.iter().map(|(s, e)| (e.unwrap_or(end) - s).max(0)).sum::<i64>() / 1000;
    dto.pauses = times.pauses.iter().map(|(s, e)| PauseDto { start: *s, end: *e }).collect();
    let mut st = c.prepare("SELECT id, start_at, end_at, reason, resolution FROM session_gap WHERE session_id = ?1 ORDER BY start_at")?;
    dto.gaps = st
        .query_map([id], |r| Ok(GapDto { id: r.get(0)?, start: r.get(1)?, end: r.get(2)?, reason: r.get(3)?, resolution: r.get(4)? }))?
        .collect::<Result<_, _>>()?;
    let mut st = c.prepare(
        "SELECT sg.id, sg.ordinal, sg.start_at, sg.end_at, sg.allocation_s, sg.course_id, co.code, co.color, sg.chapter_id, ch.name,
                sg.topic_id, sg.assignment_id, sg.activity
         FROM session_segment sg LEFT JOIN course co ON co.id = sg.course_id LEFT JOIN chapter ch ON ch.id = sg.chapter_id
         WHERE sg.session_id = ?1 ORDER BY sg.ordinal",
    )?;
    dto.segments = st
        .query_map([id], |r| {
            Ok(SegmentDto {
                id: r.get(0)?,
                ordinal: r.get(1)?,
                start_at: r.get(2)?,
                end_at: r.get(3)?,
                allocation_s: r.get(4)?,
                course_id: r.get(5)?,
                course_code: r.get(6)?,
                course_color: r.get(7)?,
                chapter_id: r.get(8)?,
                chapter_name: r.get(9)?,
                topic_id: r.get(10)?,
                assignment_id: r.get(11)?,
                activity: r.get(12)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(dto)
}

fn active_id(c: &Connection) -> AppResult<Option<String>> {
    Ok(c.query_row("SELECT id FROM study_session WHERE active_slot = 1", [], |r| r.get(0)).optional()?)
}

fn active_state(c: &Connection) -> AppResult<Option<(String, String)>> {
    Ok(c.query_row("SELECT id, state FROM study_session WHERE active_slot = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}

pub fn state(db: &Db, clock: &dyn Clock) -> AppResult<TimerState> {
    let now = clock.now_ms();
    db.with(|c| snapshot(c, now))
}

fn snapshot(c: &Connection, now: i64) -> AppResult<TimerState> {
    let session = match active_id(c)? {
        Some(id) => Some(load_session(c, &id, now)?),
        None => None,
    };
    Ok(TimerState { session, snapshot_at: now })
}

// ---------------------------------------------------------------------------
// Idempotency journal
// ---------------------------------------------------------------------------

fn journal_lookup(c: &Connection, request_id: &str, op: &str) -> AppResult<Option<Option<String>>> {
    let row: Option<(String, Option<String>)> = c
        .query_row("SELECT operation, result_ref FROM request_journal WHERE request_id = ?1", [request_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    match row {
        Some((o, _)) if o != op => Err(AppError::conflict("This request id was already used for a different action.")),
        Some((_, result)) => Ok(Some(result)),
        None => Ok(None),
    }
}

fn journal_record(c: &Connection, request_id: &str, op: &str, result_ref: Option<&str>, now: i64) -> AppResult<()> {
    if request_id.trim().is_empty() || request_id.len() > 100 {
        return Err(AppError::invalid("A valid request id is required."));
    }
    c.execute(
        "INSERT INTO request_journal(request_id, operation, state, result_ref, created_at, completed_at) VALUES (?1, ?2, 'completed', ?3, ?4, ?4)",
        params![request_id, op, result_ref, now],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Attribution validation (cross-course integrity, spec §14)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
struct Resolved {
    title: String,
    course_id: Option<String>,
    chapter_id: Option<String>,
    topic_id: Option<String>,
    assignment_id: Option<String>,
    task_id: Option<String>,
    planned_block_id: Option<String>,
    activity: String,
    notes: String,
    focus_goal: String,
}

fn owner(c: &Connection, table: &str, id: &str) -> AppResult<Option<String>> {
    let sql = format!("SELECT course_id FROM {table} WHERE id = ?1");
    let r: Option<Option<String>> = c.query_row(&sql, [id], |r| r.get(0)).optional()?;
    match r {
        Some(o) => Ok(o),
        None => Err(AppError::not_found(match table {
            "chapter" => "Chapter",
            "topic" => "Topic",
            "assignment" => "Assignment",
            "study_task" => "Task",
            "schedule_block" => "Planned block",
            _ => "Record",
        })),
    }
}

fn clean_opt(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn resolve(c: &Connection, a: &Attribution) -> AppResult<Resolved> {
    let title = a.title.clone().unwrap_or_default().trim().to_string();
    if title.chars().count() > 200 {
        return Err(AppError::invalid("Session titles must be at most 200 characters."));
    }
    let activity = a.activity.clone().unwrap_or_else(|| "other".into());
    if !ACTIVITIES.contains(&activity.as_str()) {
        return Err(AppError::invalid("Unknown activity type."));
    }
    let mut course_id = clean_opt(a.course_id.clone());
    let chapter_id = clean_opt(a.chapter_id.clone());
    let topic_id = clean_opt(a.topic_id.clone());
    let assignment_id = clean_opt(a.assignment_id.clone());
    let task_id = clean_opt(a.task_id.clone());
    let planned_block_id = clean_opt(a.planned_block_id.clone());
    // Infer the course from the most specific link when absent, then require consistency.
    for (table, id) in [("chapter", &chapter_id), ("topic", &topic_id), ("assignment", &assignment_id), ("study_task", &task_id), ("schedule_block", &planned_block_id)] {
        if let Some(id) = id {
            let o = owner(c, table, id)?;
            match (&course_id, o) {
                (None, Some(o)) => course_id = Some(o),
                (Some(cid), Some(o)) if *cid != o => {
                    return Err(AppError::invalid("The chapter, topic, assignment or task belongs to a different course."))
                }
                _ => {}
            }
        }
    }
    if let Some(cid) = &course_id {
        crate::services::courses::ensure_course_exists(c, cid)?;
    }
    let notes = a.notes.clone().unwrap_or_default();
    let focus_goal = a.focus_goal.clone().unwrap_or_default().trim().to_string();
    if notes.len() > 20_000 || focus_goal.chars().count() > 300 {
        return Err(AppError::invalid("Notes or focus goal are too long."));
    }
    Ok(Resolved { title, course_id, chapter_id, topic_id, assignment_id, task_id, planned_block_id, activity, notes, focus_goal })
}

// ---------------------------------------------------------------------------
// Transitions
// ---------------------------------------------------------------------------

fn require_active(c: &Connection) -> AppResult<(String, String)> {
    active_state(c)?.ok_or_else(|| AppError::new(ErrorCode::Conflict, "No timer is running."))
}

pub fn start(db: &Db, clock: &dyn Clock, request_id: &str, a: Attribution, timezone: &str) -> AppResult<TimerState> {
    let now = clock.now_ms();
    parse_tz(timezone)?;
    db.tx(|tx| {
        if journal_lookup(tx, request_id, "timer_start")?.is_some() {
            return snapshot(tx, now);
        }
        if let Some((_, st)) = active_state(tx)? {
            return Err(AppError::conflict(match st.as_str() {
                "stopped_pending_save" => "Save or discard the stopped session before starting a new one.",
                _ => "A timer is already running. Pause or stop it first.",
            }));
        }
        let r = resolve(tx, &a)?;
        let id = new_id();
        tx.execute(
            "INSERT INTO study_session(id, title, course_id, chapter_id, topic_id, assignment_id, task_id, planned_block_id, activity,
                                       notes, focus_goal, state, active_slot, origin, timezone, started_at, last_checkpoint_at, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'running', 1, 'timer', ?12, ?13, ?13, ?13, ?13)",
            params![id, r.title, r.course_id, r.chapter_id, r.topic_id, r.assignment_id, r.task_id, r.planned_block_id, r.activity, r.notes, r.focus_goal, timezone, now],
        )
        .map_err(|e| match AppError::from(e) {
            e if e.code == ErrorCode::Conflict => AppError::conflict("A timer is already running."),
            e => e,
        })?;
        journal_record(tx, request_id, "timer_start", Some(&id), now)?;
        snapshot(tx, now)
    })
}

pub fn pause(db: &Db, clock: &dyn Clock, request_id: &str) -> AppResult<TimerState> {
    let now = clock.now_ms();
    db.tx(|tx| {
        if journal_lookup(tx, request_id, "timer_pause")?.is_some() {
            return snapshot(tx, now);
        }
        detect_gap_before_transition(tx, now)?;
        let (id, st) = require_active(tx)?;
        if st == "running" {
            tx.execute("INSERT INTO pause_interval(id, session_id, start_at) VALUES (?1, ?2, ?3)", params![new_id(), id, now])?;
            tx.execute("UPDATE study_session SET state = 'paused', last_checkpoint_at = ?2, updated_at = ?2 WHERE id = ?1", params![id, now])?;
        } else if st != "paused" {
            return Err(AppError::conflict("Only a running timer can be paused."));
        }
        journal_record(tx, request_id, "timer_pause", Some(&id), now)?;
        snapshot(tx, now)
    })
}

pub fn resume(db: &Db, clock: &dyn Clock, request_id: &str) -> AppResult<TimerState> {
    let now = clock.now_ms();
    db.tx(|tx| {
        if journal_lookup(tx, request_id, "timer_resume")?.is_some() {
            return snapshot(tx, now);
        }
        let (id, st) = require_active(tx)?;
        if st == "paused" {
            close_open_pause(tx, &id, now)?;
            tx.execute("UPDATE study_session SET state = 'running', last_checkpoint_at = ?2, updated_at = ?2 WHERE id = ?1", params![id, now])?;
        } else if st != "running" {
            return Err(AppError::conflict("Only a paused timer can be resumed."));
        }
        journal_record(tx, request_id, "timer_resume", Some(&id), now)?;
        snapshot(tx, now)
    })
}

fn close_open_pause(c: &Connection, id: &str, now: i64) -> AppResult<()> {
    // Never let a pause end before it started (clock moved backwards): clamp.
    c.execute(
        "UPDATE pause_interval SET end_at = MAX(start_at, ?2) WHERE session_id = ?1 AND end_at IS NULL",
        params![id, now],
    )?;
    Ok(())
}

/// Stop the clock. The session waits in `stopped_pending_save` for the user to
/// review attribution and save or discard. Repeated stops are harmless.
pub fn stop(db: &Db, clock: &dyn Clock, request_id: &str) -> AppResult<TimerState> {
    let now = clock.now_ms();
    db.tx(|tx| {
        if journal_lookup(tx, request_id, "timer_stop")?.is_some() {
            return snapshot(tx, now);
        }
        detect_gap_before_transition(tx, now)?;
        let (id, st) = require_active(tx)?;
        match st.as_str() {
            "running" | "paused" => {
                let started: i64 = tx.query_row("SELECT started_at FROM study_session WHERE id = ?1", [&id], |r| r.get(0))?;
                let end = now.max(started);
                close_open_pause(tx, &id, end)?;
                tx.execute(
                    "UPDATE study_session SET state = 'stopped_pending_save', ended_at = ?2, last_checkpoint_at = ?3, updated_at = ?3 WHERE id = ?1",
                    params![id, end, now],
                )?;
            }
            "stopped_pending_save" => {}
            _ => return Err(AppError::conflict("This session can't be stopped.")),
        }
        journal_record(tx, request_id, "timer_stop", Some(&id), now)?;
        snapshot(tx, now)
    })
}

/// Persist the stopped session. Optionally finalize attribution and record task
/// progress the user chose (never automatic completion or mastery).
pub fn save(db: &Db, clock: &dyn Clock, request_id: &str, input: SaveInput) -> AppResult<SessionDto> {
    let now = clock.now_ms();
    db.tx(|tx| {
        if let Some(Some(id)) = journal_lookup(tx, request_id, "timer_save")? {
            return load_session(tx, &id, now);
        }
        let (id, st) = require_active(tx)?;
        if st != "stopped_pending_save" {
            return Err(AppError::conflict("Stop the timer before saving."));
        }
        if let Some(a) = &input.attribution {
            apply_attribution(tx, &id, a, now, "Attribution set when saving")?;
        }
        let net = load_times(tx, &id)?.net_seconds(now);
        tx.execute(
            "UPDATE study_session SET state = 'saved', active_slot = NULL, duration_s = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, net, now],
        )?;
        if let Some(tp) = &input.task_progress {
            apply_task_progress(tx, &id, tp, now)?;
        }
        journal_record(tx, request_id, "timer_save", Some(&id), now)?;
        load_session(tx, &id, now)
    })
}

fn apply_task_progress(c: &Connection, session_id: &str, tp: &TaskProgress, now: i64) -> AppResult<()> {
    let course: Option<String> = c.query_row("SELECT course_id FROM study_session WHERE id = ?1", [session_id], |r| r.get(0))?;
    let task_course: Option<String> = c.query_row("SELECT course_id FROM study_task WHERE id = ?1", [&tp.task_id], |r| r.get(0)).optional()?;
    let task_course = task_course.ok_or_else(|| AppError::not_found("Task"))?;
    if course.is_some() && course.as_deref() != Some(task_course.as_str()) {
        return Err(AppError::invalid("That task belongs to a different course than the session."));
    }
    if let Some(r) = tp.remaining_s {
        if r < 0 {
            return Err(AppError::invalid("Remaining time can't be negative."));
        }
        c.execute("UPDATE study_task SET remaining_s = ?2, updated_at = ?3 WHERE id = ?1", params![tp.task_id, r, now])?;
    }
    if let Some(s) = &tp.status {
        if !matches!(s.as_str(), "in_progress" | "partial" | "completed") {
            return Err(AppError::invalid("Unsupported task status."));
        }
        c.execute(
            "UPDATE study_task SET status = ?2, completed_at = CASE WHEN ?2 = 'completed' THEN ?3 ELSE NULL END,
                    remaining_s = CASE WHEN ?2 = 'completed' THEN 0 ELSE remaining_s END, updated_at = ?3 WHERE id = ?1",
            params![tp.task_id, s, now],
        )?;
    }
    crate::services::planning_revision::bump(c, "task progress recorded")?;
    Ok(())
}

pub fn discard(db: &Db, clock: &dyn Clock, request_id: &str) -> AppResult<TimerState> {
    let now = clock.now_ms();
    db.tx(|tx| {
        if journal_lookup(tx, request_id, "timer_discard")?.is_some() {
            return snapshot(tx, now);
        }
        detect_gap_before_transition(tx, now)?;
        let (id, st) = require_active(tx)?;
        if st == "running" || st == "paused" {
            close_open_pause(tx, &id, now)?;
            tx.execute("UPDATE study_session SET ended_at = ?2 WHERE id = ?1 AND ended_at IS NULL", params![id, now])?;
        }
        // Kept (not deleted) so the discard can be audited; excluded from all totals.
        tx.execute("UPDATE study_session SET state = 'discarded', active_slot = NULL, updated_at = ?2 WHERE id = ?1", params![id, now])?;
        journal_record(tx, request_id, "timer_discard", Some(&id), now)?;
        snapshot(tx, now)
    })
}

fn apply_attribution(c: &Connection, id: &str, a: &Attribution, now: i64, reason: &str) -> AppResult<()> {
    let r = resolve(c, a)?;
    let before = load_session(c, id, now)?;
    c.execute(
        "UPDATE study_session SET title = ?2, course_id = ?3, chapter_id = ?4, topic_id = ?5, assignment_id = ?6, task_id = ?7,
                planned_block_id = ?8, activity = ?9, notes = ?10, focus_goal = ?11, updated_at = ?12 WHERE id = ?1",
        params![id, r.title, r.course_id, r.chapter_id, r.topic_id, r.assignment_id, r.task_id, r.planned_block_id, r.activity, r.notes, r.focus_goal, now],
    )?;
    let changed = before.title != r.title
        || before.course_id != r.course_id
        || before.chapter_id != r.chapter_id
        || before.topic_id != r.topic_id
        || before.activity != r.activity;
    if changed && before.state == "saved" {
        audit(c, id, now, serde_json::json!({ "attribution": { "before": { "title": before.title, "courseId": before.course_id, "chapterId": before.chapter_id, "activity": before.activity } } }), reason)?;
    }
    Ok(())
}

/// Explicit edit of the running session's attribution (switching course
/// elsewhere in the app never changes it — only this command does).
pub fn update_active(db: &Db, clock: &dyn Clock, a: Attribution) -> AppResult<TimerState> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let (id, _) = require_active(tx)?;
        apply_attribution(tx, &id, &a, now, "")?;
        snapshot(tx, now)
    })
}

/// Move the running session's start earlier/later ("I actually started at 11:30").
pub fn set_active_start(db: &Db, clock: &dyn Clock, started_at: i64) -> AppResult<TimerState> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let (id, _) = require_active(tx)?;
        let mut times = load_times(tx, &id)?;
        times.started_at = started_at;
        if let Some(first) = times.pauses.first() {
            if first.0 < started_at {
                return Err(AppError::invalid("The new start is after a recorded pause."));
            }
        }
        times.validate(now)?;
        if started_at > now {
            return Err(AppError::invalid("The start can't be in the future."));
        }
        let end = times.span_end(now);
        check_overlap(tx, Some(&id), started_at, end)?;
        let old: i64 = tx.query_row("SELECT started_at FROM study_session WHERE id = ?1", [&id], |r| r.get(0))?;
        tx.execute("UPDATE study_session SET started_at = ?2, updated_at = ?3 WHERE id = ?1", params![id, started_at, now])?;
        tx.execute("DELETE FROM session_gap WHERE session_id = ?1 AND end_at <= ?2", params![id, started_at])?;
        audit(tx, &id, now, serde_json::json!({ "startedAt": { "before": old, "after": started_at } }), "Start time adjusted")?;
        snapshot(tx, now)
    })
}

/// Include or exclude an uncertain gap. Saved sessions get their duration recomputed.
pub fn resolve_gap(db: &Db, clock: &dyn Clock, gap_id: &str, resolution: &str) -> AppResult<SessionDto> {
    if !matches!(resolution, "included" | "excluded") {
        return Err(AppError::invalid("Choose include or exclude."));
    }
    let now = clock.now_ms();
    db.tx(|tx| {
        let session_id: String = tx
            .query_row("SELECT session_id FROM session_gap WHERE id = ?1", [gap_id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| AppError::not_found("Uncertain time"))?;
        tx.execute("UPDATE session_gap SET resolution = ?2, resolved_at = ?3 WHERE id = ?1", params![gap_id, resolution, now])?;
        recompute_saved_duration(tx, &session_id, now)?;
        audit(tx, &session_id, now, serde_json::json!({ "gap": gap_id, "resolution": resolution }), "Uncertain time reviewed")?;
        load_session(tx, &session_id, now)
    })
}

fn recompute_saved_duration(c: &Connection, id: &str, now: i64) -> AppResult<()> {
    let st: String = c.query_row("SELECT state FROM study_session WHERE id = ?1", [id], |r| r.get(0))?;
    if st == "saved" {
        let net = load_times(c, id)?.net_seconds(now);
        c.execute("UPDATE study_session SET duration_s = ?2 WHERE id = ?1", params![id, net])?;
        // Allocation segments may no longer fit if time was excluded.
        let alloc: i64 = c.query_row(
            "SELECT COALESCE(sum(allocation_s), 0) FROM session_segment WHERE session_id = ?1 AND start_at IS NULL",
            [id],
            |r| r.get(0),
        )?;
        if alloc > net {
            return Err(AppError::conflict("This change would leave less time than is already split across topics. Adjust the split first."));
        }
    }
    Ok(())
}

fn audit(c: &Connection, id: &str, now: i64, change: serde_json::Value, reason: &str) -> AppResult<()> {
    let rev: i64 = c.query_row("SELECT revision + 1 FROM study_session WHERE id = ?1", [id], |r| r.get(0))?;
    c.execute("UPDATE study_session SET revision = ?2, updated_at = ?3 WHERE id = ?1", params![id, rev, now])?;
    c.execute(
        "INSERT INTO session_audit(id, session_id, revision, change_json, reason, changed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![new_id(), id, rev, change.to_string(), reason, now],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Checkpoints and recovery
// ---------------------------------------------------------------------------

/// Periodic checkpoint while the process is alive. Returns true when a gap was
/// recorded (the caller should emit a state event).
pub fn checkpoint(db: &Db, clock: &dyn Clock, gap_threshold_s: i64) -> AppResult<bool> {
    let now = clock.now_ms();
    db.tx(|tx| detect_gap(tx, now, gap_threshold_s, "suspended"))
}

/// On launch: an active running session whose last checkpoint is stale gets an
/// `app_not_running` gap; the user reviews it before it counts.
pub fn recover_on_startup(db: &Db, clock: &dyn Clock, gap_threshold_s: i64) -> AppResult<bool> {
    let now = clock.now_ms();
    db.tx(|tx| detect_gap(tx, now, gap_threshold_s, "app_not_running"))
}

/// The user's gap threshold (preferences.timer.gapThresholdSeconds), read inside the
/// caller's transaction so every state change can detect a suspend first.
fn gap_threshold_s(c: &Connection) -> AppResult<i64> {
    let json: Option<String> = c.query_row("SELECT preferences_json FROM settings WHERE id = 1", [], |r| r.get(0)).optional()?;
    let prefs: crate::services::settings::Preferences = json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    Ok(prefs.timer.gap_threshold_seconds.max(1))
}

/// Run gap detection before acting on a user transition (review H1): a Stop/Pause/
/// Discard/quit right after waking must not absorb the suspended time.
fn detect_gap_before_transition(c: &Connection, now: i64) -> AppResult<bool> {
    let t = gap_threshold_s(c)?;
    detect_gap(c, now, t, "suspended")
}

fn detect_gap(c: &Connection, now: i64, threshold_s: i64, reason: &str) -> AppResult<bool> {
    let row: Option<(String, String, Option<i64>, i64)> = c
        .query_row(
            "SELECT id, state, last_checkpoint_at, started_at FROM study_session WHERE active_slot = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((id, st, last, started)) = row else { return Ok(false) };
    let last = last.unwrap_or(started);
    let mut recorded = false;
    if st == "running" {
        if now < last {
            // Wall clock moved backwards: measured time may be short by (last - now).
            c.execute(
                "INSERT INTO session_gap(id, session_id, start_at, end_at, reason, detected_at) VALUES (?1, ?2, ?3, ?4, 'clock_jump', ?5)",
                params![new_id(), id, now.max(started), last, now],
            )?;
            recorded = true;
        } else if now - last > threshold_s * 1000 {
            c.execute(
                "INSERT INTO session_gap(id, session_id, start_at, end_at, reason, detected_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![new_id(), id, last, now, reason, now],
            )?;
            recorded = true;
        }
    }
    if st == "running" || st == "paused" {
        c.execute("UPDATE study_session SET last_checkpoint_at = ?2 WHERE id = ?1", params![id, now])?;
    }
    Ok(recorded)
}

/// Explicit checkpoint just before the app quits so the uncertain gap starts at quit time.
/// A suspend that happened since the last tick is recorded first (review H1), so quitting
/// right after waking never erases the evidence of the gap.
pub fn checkpoint_now(db: &Db, clock: &dyn Clock) -> AppResult<()> {
    let now = clock.now_ms();
    db.tx(|tx| {
        detect_gap_before_transition(tx, now)?;
        tx.execute(
            "UPDATE study_session SET last_checkpoint_at = ?1 WHERE active_slot = 1 AND state IN ('running','paused') AND COALESCE(last_checkpoint_at, 0) <= ?1",
            [now],
        )?;
        Ok(())
    })
}

// ---------------------------------------------------------------------------
// Manual entries, edits, deletes, segments
// ---------------------------------------------------------------------------

/// Other saved/active sessions intersecting [start, end).
fn check_overlap(c: &Connection, exclude: Option<&str>, start: i64, end: i64) -> AppResult<()> {
    let mut st = c.prepare(
        "SELECT id, title, started_at, ended_at, state FROM study_session
         WHERE state IN ('running','paused','stopped_pending_save','saved') AND id IS NOT ?1
           AND started_at < ?3 AND COALESCE(ended_at, ?4) > ?2",
    )?;
    let far_future = i64::MAX / 4;
    let hits: Vec<serde_json::Value> = st
        .query_map(params![exclude, start, end, far_future], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "title": r.get::<_, String>(1)?,
                "startedAt": r.get::<_, i64>(2)?,
                "endedAt": r.get::<_, Option<i64>>(3)?,
                "state": r.get::<_, String>(4)?,
            }))
        })?
        .collect::<Result<_, _>>()?;
    if hits.is_empty() {
        Ok(())
    } else {
        Err(AppError::conflict("This time overlaps another study session. Adjust the times so each minute is logged once.")
            .with_details(serde_json::json!({ "overlaps": hits })))
    }
}

pub fn create_manual(db: &Db, clock: &dyn Clock, request_id: &str, input: ManualInput, timezone: &str) -> AppResult<SessionDto> {
    let now = clock.now_ms();
    parse_tz(timezone)?;
    db.tx(|tx| {
        if let Some(Some(id)) = journal_lookup(tx, request_id, "session_manual")? {
            return load_session(tx, &id, now);
        }
        let brk = input.break_s.unwrap_or(0);
        let span = input.ended_at - input.started_at;
        if brk < 0 || brk * 1000 > span {
            return Err(AppError::invalid("Breaks must be shorter than the entry."));
        }
        let pauses = if brk > 0 { vec![(input.ended_at - brk * 1000, Some(input.ended_at))] } else { vec![] };
        let times = SessionTimes { started_at: input.started_at, ended_at: Some(input.ended_at), pauses: pauses.clone(), gaps: vec![] };
        times.validate(now)?;
        if span <= 0 {
            return Err(AppError::invalid("The entry must end after it starts."));
        }
        check_overlap(tx, None, input.started_at, input.ended_at)?;
        let r = resolve(tx, &input.attribution)?;
        let id = new_id();
        let origin = if input.ended_at > now - 15 * 60_000 { "retroactive" } else { "manual" };
        tx.execute(
            "INSERT INTO study_session(id, title, course_id, chapter_id, topic_id, assignment_id, task_id, planned_block_id, activity, notes,
                                       focus_goal, state, origin, timezone, started_at, ended_at, duration_s, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'saved', ?12, ?13, ?14, ?15, ?16, ?17, ?17)",
            params![
                id, r.title, r.course_id, r.chapter_id, r.topic_id, r.assignment_id, r.task_id, r.planned_block_id, r.activity, r.notes,
                r.focus_goal, origin, timezone, input.started_at, input.ended_at, times.net_seconds(now), now
            ],
        )?;
        for (s, e) in pauses {
            tx.execute("INSERT INTO pause_interval(id, session_id, start_at, end_at) VALUES (?1, ?2, ?3, ?4)", params![new_id(), id, s, e])?;
        }
        journal_record(tx, request_id, "session_manual", Some(&id), now)?;
        load_session(tx, &id, now)
    })
}

/// Edit a saved session: attribution plus start/end. Pauses outside the new
/// span are rejected (edit them first). Optimistic concurrency via revision.
pub fn update_session(db: &Db, clock: &dyn Clock, id: &str, edit: SessionEdit) -> AppResult<SessionDto> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let (st, rev, old_start, old_end): (String, i64, i64, Option<i64>) = tx
            .query_row("SELECT state, revision, started_at, ended_at FROM study_session WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?
            .ok_or_else(|| AppError::not_found("Study session"))?;
        if st != "saved" {
            return Err(AppError::conflict("Only saved sessions can be edited here. Use the timer controls for the active session."));
        }
        if rev != edit.expected_revision {
            return Err(AppError::new(ErrorCode::StaleRevision, "This session changed since you opened it. Reload and try again."));
        }
        let mut times = load_times(tx, id)?;
        times.started_at = edit.started_at;
        times.ended_at = Some(edit.ended_at);
        times.validate(now)?;
        if edit.ended_at - edit.started_at > MAX_SESSION_MS {
            return Err(AppError::invalid("Sessions are limited to 16 hours."));
        }
        check_overlap(tx, Some(id), edit.started_at, edit.ended_at)?;
        // Time-ranged segments must stay inside the session.
        let outside: i64 = tx.query_row(
            "SELECT count(*) FROM session_segment WHERE session_id = ?1 AND start_at IS NOT NULL AND (start_at < ?2 OR end_at > ?3)",
            params![id, edit.started_at, edit.ended_at],
            |r| r.get(0),
        )?;
        if outside > 0 {
            return Err(AppError::conflict("Part of this session is split into time ranges outside the new times. Adjust the split first."));
        }
        tx.execute("DELETE FROM session_gap WHERE session_id = ?1 AND (end_at <= ?2 OR start_at >= ?3)", params![id, edit.started_at, edit.ended_at])?;
        apply_attribution(tx, id, &edit.attribution, now, edit.reason.as_deref().unwrap_or("Edited"))?;
        tx.execute("UPDATE study_session SET started_at = ?2, ended_at = ?3, updated_at = ?4 WHERE id = ?1", params![id, edit.started_at, edit.ended_at, now])?;
        if old_start != edit.started_at || old_end != Some(edit.ended_at) {
            audit(
                tx,
                id,
                now,
                serde_json::json!({ "times": { "before": [old_start, old_end], "after": [edit.started_at, edit.ended_at] } }),
                edit.reason.as_deref().unwrap_or("Edited"),
            )?;
        } else if tx.query_row("SELECT revision FROM study_session WHERE id = ?1", [id], |r| r.get::<_, i64>(0))? == rev {
            audit(tx, id, now, serde_json::json!({ "details": "updated" }), edit.reason.as_deref().unwrap_or("Edited"))?;
        }
        recompute_saved_duration(tx, id, now)?;
        load_session(tx, id, now)
    })
}

/// Soft delete (state → discarded); `restore` reverses it. Hidden from totals.
pub fn set_deleted(db: &Db, clock: &dyn Clock, id: &str, deleted: bool) -> AppResult<()> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let st: String = tx
            .query_row("SELECT state FROM study_session WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| AppError::not_found("Study session"))?;
        match (deleted, st.as_str()) {
            (true, "saved") => {
                tx.execute("UPDATE study_session SET state = 'discarded', updated_at = ?2 WHERE id = ?1", params![id, now])?;
                audit(tx, id, now, serde_json::json!({ "state": "discarded" }), "Deleted")?;
            }
            (false, "discarded") => {
                let (s, e): (i64, Option<i64>) = tx.query_row("SELECT started_at, ended_at FROM study_session WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
                let e = e.ok_or_else(|| AppError::conflict("This session can't be restored."))?;
                check_overlap(tx, Some(id), s, e)?;
                tx.execute("UPDATE study_session SET state = 'saved', updated_at = ?2 WHERE id = ?1", params![id, now])?;
                audit(tx, id, now, serde_json::json!({ "state": "saved" }), "Restored")?;
                recompute_saved_duration(tx, id, now)?;
            }
            _ => return Err(AppError::conflict("This session can't be changed that way.")),
        }
        Ok(())
    })
}

/// Replace a saved session's split. Time-ranged segments must be non-overlapping
/// and inside the session; allocation segments must fit in the net time that
/// is not already covered by time ranges. Nothing is ever double-counted.
pub fn set_segments(db: &Db, clock: &dyn Clock, id: &str, segments: Vec<SegmentInput>) -> AppResult<SessionDto> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let st: String = tx
            .query_row("SELECT state FROM study_session WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| AppError::not_found("Study session"))?;
        if st != "saved" {
            return Err(AppError::conflict("Save the session before splitting it."));
        }
        let session_course: Option<String> = tx.query_row("SELECT course_id FROM study_session WHERE id = ?1", [id], |r| r.get(0))?;
        let times = load_times(tx, id)?;
        let active = times.active_intervals(now);
        let net = times.net_seconds(now);
        let mut ranged: Vec<Interval> = Vec::new();
        let mut ranged_s = 0;
        let mut allocations = Vec::new();
        let mut rows = Vec::new();
        for seg in &segments {
            let a = Attribution {
                title: None,
                course_id: seg.course_id.clone().or_else(|| session_course.clone()),
                chapter_id: seg.chapter_id.clone(),
                topic_id: seg.topic_id.clone(),
                assignment_id: seg.assignment_id.clone(),
                task_id: None,
                planned_block_id: None,
                activity: seg.activity.clone(),
                notes: None,
                focus_goal: None,
            };
            let r = resolve(tx, &a)?;
            let (alloc, s, e) = match (seg.start_at, seg.end_at) {
                (Some(s), Some(e)) => {
                    if e <= s {
                        return Err(AppError::invalid("Each time range must end after it starts."));
                    }
                    let iv = Interval::new(s, e);
                    if ranged.iter().any(|x| x.intersect(&iv).is_some()) {
                        return Err(AppError::invalid("Split time ranges can't overlap."));
                    }
                    if s < times.started_at || e > times.span_end(now) {
                        return Err(AppError::invalid("Split time ranges must fall inside the session."));
                    }
                    ranged.push(iv);
                    let secs = crate::domain::timer::total_ms(&crate::domain::timer::clip(&active, iv)) / 1000;
                    ranged_s += secs;
                    (secs, Some(s), Some(e))
                }
                (None, None) => {
                    let a = seg.allocation_s.ok_or_else(|| AppError::invalid("Enter minutes for each part of the split."))?;
                    allocations.push(a);
                    (a, None, None)
                }
                _ => return Err(AppError::invalid("Give each time range both a start and an end.")),
            };
            rows.push((alloc, s, e, r, seg.activity.clone()));
        }
        validate_allocations(net - ranged_s, &allocations)?;
        tx.execute("DELETE FROM session_segment WHERE session_id = ?1", [id])?;
        for (i, (alloc, s, e, r, activity)) in rows.into_iter().enumerate() {
            tx.execute(
                "INSERT INTO session_segment(id, session_id, ordinal, start_at, end_at, allocation_s, course_id, chapter_id, topic_id, assignment_id, activity)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![new_id(), id, i as i64, s, e, alloc, r.course_id, r.chapter_id, r.topic_id, r.assignment_id, activity],
            )?;
        }
        audit(tx, id, now, serde_json::json!({ "segments": segments.len() }), "Split updated")?;
        load_session(tx, id, now)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::domain::time::{MS_PER_HOUR as H, MS_PER_MIN as M};
    use crate::services::courses::{self, CourseInput};

    /// Most tests jump the clock without running the checkpoint loop, so they use a
    /// very large gap threshold. Gap-specific tests use `setup_default_gap` instead.
    fn setup() -> (Db, FixedClock) {
        let (db, clock) = setup_default_gap();
        let mut p = crate::services::settings::get(&db).unwrap().preferences;
        p.timer.gap_threshold_seconds = 30 * 86_400;
        crate::services::settings::update(
            &db,
            &clock,
            crate::services::settings::SettingsPatch { profile_name: None, timezone: None, theme: None, week_start: None, landing_page: None, preferences: Some(p) },
        )
        .unwrap();
        (db, clock)
    }

    /// Default preferences (gap threshold 120 s), as in the real app.
    fn setup_default_gap() -> (Db, FixedClock) {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(1_800_000_000_000);
        crate::services::settings::ensure(&db, &clock, "UTC").unwrap();
        (db, clock)
    }

    /// Advance the clock while the 30 s checkpoint loop is running (no suspend).
    fn run_for(db: &Db, clock: &FixedClock, secs: i64) {
        let mut left = secs;
        while left > 0 {
            let step = left.min(30);
            clock.advance_s(step);
            checkpoint(db, clock, 120).unwrap();
            left -= step;
        }
    }

    fn pending_gaps(db: &Db) -> Vec<(i64, i64)> {
        db.with(|c| {
            let mut st = c.prepare("SELECT start_at, end_at FROM session_gap WHERE resolution = 'pending' ORDER BY start_at")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
            Ok(v)
        })
        .unwrap()
    }

    /// Review H1: an 8 h suspend followed by Stop before any loop tick must not count
    /// the sleep as study time (spec §12: never add hours of sleep automatically).
    #[test]
    fn stop_right_after_suspend_excludes_the_gap() {
        let (db, clock) = setup_default_gap();
        let t0 = clock.now_ms();
        start(&db, &clock, &rid(), Attribution::default(), "UTC").unwrap();
        run_for(&db, &clock, 20 * 60); // last tick at t0+20m, then the lid closes
        clock.set(t0 + 20 * M + 8 * H); // wake; no tick yet
        let st = stop(&db, &clock, &rid()).unwrap();
        assert_eq!(st.session.as_ref().unwrap().net_s, 20 * 60, "sleep must not be counted");
        assert_eq!(pending_gaps(&db), vec![(t0 + 20 * M, t0 + 20 * M + 8 * H)]);
        let saved = save(&db, &clock, &rid(), SaveInput::default()).unwrap();
        assert_eq!(saved.net_s, 20 * 60);
    }

    #[test]
    fn pause_right_after_suspend_excludes_the_gap() {
        let (db, clock) = setup_default_gap();
        let t0 = clock.now_ms();
        start(&db, &clock, &rid(), Attribution::default(), "UTC").unwrap();
        run_for(&db, &clock, 10 * 60);
        clock.set(t0 + 10 * M + 8 * H);
        pause(&db, &clock, &rid()).unwrap();
        clock.set(t0 + 10 * M + 9 * H);
        let st = stop(&db, &clock, &rid()).unwrap();
        assert_eq!(st.session.as_ref().unwrap().net_s, 10 * 60);
        assert_eq!(pending_gaps(&db).len(), 1);
    }

    #[test]
    fn quit_checkpoint_right_after_suspend_keeps_the_gap() {
        let (db, clock) = setup_default_gap();
        let t0 = clock.now_ms();
        start(&db, &clock, &rid(), Attribution::default(), "UTC").unwrap();
        run_for(&db, &clock, 5 * 60);
        clock.set(t0 + 5 * M + 8 * H);
        checkpoint_now(&db, &clock).unwrap(); // app quits right after waking
        assert_eq!(pending_gaps(&db), vec![(t0 + 5 * M, t0 + 5 * M + 8 * H)]);
        let st = state(&db, &clock).unwrap();
        assert_eq!(st.session.unwrap().net_s, 5 * 60);
    }

    #[test]
    fn discard_right_after_suspend_records_the_gap_for_the_audit() {
        let (db, clock) = setup_default_gap();
        let t0 = clock.now_ms();
        start(&db, &clock, &rid(), Attribution::default(), "UTC").unwrap();
        clock.set(t0 + 8 * H);
        discard(&db, &clock, &rid()).unwrap();
        assert_eq!(pending_gaps(&db).len(), 1);
    }

    fn course(db: &Db, clock: &FixedClock, code: &str) -> String {
        courses::course_create(
            db,
            clock,
            CourseInput { semester_id: None, code: code.into(), title: code.into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap()
        .id
    }

    fn rid() -> String {
        new_id()
    }

    #[test]
    fn full_cycle_with_pause_matches_spec_example() {
        let (db, clock) = setup();
        let t0 = clock.now_ms();
        start(&db, &clock, &rid(), Attribution::default(), "UTC").unwrap();
        clock.set(t0 + 30 * M);
        pause(&db, &clock, &rid()).unwrap();
        clock.set(t0 + 45 * M);
        resume(&db, &clock, &rid()).unwrap();
        clock.set(t0 + 135 * M);
        let st = stop(&db, &clock, &rid()).unwrap();
        assert_eq!(st.session.as_ref().unwrap().net_s, 120 * 60);
        assert_eq!(st.session.as_ref().unwrap().state, "stopped_pending_save");
        let saved = save(&db, &clock, &rid(), SaveInput::default()).unwrap();
        assert_eq!(saved.net_s, 120 * 60);
        assert!(state(&db, &clock).unwrap().session.is_none());
        let d: i64 = db.with(|c| Ok(c.query_row("SELECT duration_s FROM study_session", [], |r| r.get(0))?)).unwrap();
        assert_eq!(d, 7200);
    }

    #[test]
    fn repeated_stop_and_save_yield_one_record() {
        let (db, clock) = setup();
        start(&db, &clock, "s1", Attribution::default(), "UTC").unwrap();
        clock.advance_s(600);
        stop(&db, &clock, "stop1").unwrap();
        stop(&db, &clock, "stop1").unwrap();
        stop(&db, &clock, "stop2").unwrap(); // already stopped: harmless
        let a = save(&db, &clock, "save1", SaveInput::default()).unwrap();
        let b = save(&db, &clock, "save1", SaveInput::default()).unwrap();
        assert_eq!(a.id, b.id);
        let n: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM study_session", [], |r| r.get(0))?)).unwrap();
        assert_eq!(n, 1);
        // A different save request with nothing active is a clear conflict, not a second record.
        assert_eq!(save(&db, &clock, "save2", SaveInput::default()).unwrap_err().code, ErrorCode::Conflict);
    }

    #[test]
    fn concurrent_starts_produce_one_active_session() {
        let (db, clock) = setup();
        let db = std::sync::Arc::new(db);
        let handles: Vec<_> = (0..4)
            .map(|i| {
                let db = db.clone();
                let clock = clock.clone();
                std::thread::spawn(move || start(&db, &clock, &format!("req-{i}"), Attribution::default(), "UTC").is_ok())
            })
            .collect();
        let ok = handles.into_iter().map(|h| h.join().unwrap()).filter(|b| *b).count();
        assert_eq!(ok, 1);
        let n: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM study_session WHERE active_slot = 1", [], |r| r.get(0))?)).unwrap();
        assert_eq!(n, 1);
        // Same request id retried → same session, no error.
        let again = start(&db, &clock, "req-0", Attribution::default(), "UTC");
        assert!(again.is_ok() || again.unwrap_err().code == ErrorCode::Conflict);
    }

    #[test]
    fn pause_survives_reopening_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite3");
        let clock = FixedClock::new(1_800_000_000_000);
        {
            let db = Db::open(&path, None).unwrap();
            crate::services::settings::ensure(&db, &clock, "UTC").unwrap();
            start(&db, &clock, "a", Attribution::default(), "UTC").unwrap();
            run_for(&db, &clock, 600); // the checkpoint loop ran while the app was open
            pause(&db, &clock, "b").unwrap();
        }
        clock.advance_s(3600);
        let db = Db::open(&path, None).unwrap();
        assert!(!recover_on_startup(&db, &clock, 120).unwrap(), "paused sessions get no gap");
        let st = state(&db, &clock).unwrap();
        let s = st.session.unwrap();
        assert_eq!(s.state, "paused");
        assert_eq!(s.net_s, 600);
    }

    #[test]
    fn crash_recovery_records_pending_gap_and_excludes_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite3");
        let clock = FixedClock::new(1_800_000_000_000);
        {
            let db = Db::open(&path, None).unwrap();
            crate::services::settings::ensure(&db, &clock, "UTC").unwrap();
            start(&db, &clock, "a", Attribution::default(), "UTC").unwrap();
            clock.advance_s(30);
            checkpoint(&db, &clock, 120).unwrap();
            clock.advance_s(30);
            // process "crashes" here without further checkpoints
        }
        clock.advance_s(2 * 3600);
        let db = Db::open(&path, None).unwrap();
        assert!(recover_on_startup(&db, &clock, 120).unwrap());
        let s = state(&db, &clock).unwrap().session.unwrap();
        assert_eq!(s.gaps.len(), 1);
        assert_eq!(s.gaps[0].reason, "app_not_running");
        assert_eq!(s.gaps[0].resolution, "pending");
        // Known time = 30 s until the last checkpoint; the 2h01m30s gap is not counted.
        assert_eq!(s.net_s, 30);
        let s2 = resolve_gap(&db, &clock, &s.gaps[0].id, "included").unwrap();
        assert_eq!(s2.net_s, 30 + 30 + 2 * 3600);
    }

    #[test]
    fn suspend_and_backward_clock_jump_detection() {
        let (db, clock) = setup();
        start(&db, &clock, "a", Attribution::default(), "UTC").unwrap();
        clock.advance_s(30);
        assert!(!checkpoint(&db, &clock, 120).unwrap());
        clock.advance_s(3600); // laptop slept
        assert!(checkpoint(&db, &clock, 120).unwrap());
        clock.advance_s(-600); // clock moved back 10 minutes
        assert!(checkpoint(&db, &clock, 120).unwrap());
        let s = state(&db, &clock).unwrap().session.unwrap();
        let reasons: Vec<_> = s.gaps.iter().map(|g| g.reason.as_str()).collect();
        assert_eq!(reasons, vec!["suspended", "clock_jump"]);
    }

    #[test]
    fn manual_entries_reject_overlap_and_future_times() {
        let (db, clock) = setup();
        let now = clock.now_ms();
        let a = ManualInput { attribution: Attribution::default(), started_at: now - 3 * H, ended_at: now - H, break_s: Some(15 * 60) };
        let s = create_manual(&db, &clock, "m1", a, "UTC").unwrap();
        assert_eq!(s.net_s, 105 * 60);
        let overlap = ManualInput { attribution: Attribution::default(), started_at: now - 2 * H, ended_at: now - 30 * M, break_s: None };
        let err = create_manual(&db, &clock, "m2", overlap, "UTC").unwrap_err();
        assert_eq!(err.code, ErrorCode::Conflict);
        assert!(err.details.is_some());
        let future = ManualInput { attribution: Attribution::default(), started_at: now, ended_at: now + 2 * H, break_s: None };
        assert!(create_manual(&db, &clock, "m3", future, "UTC").is_err());
        // Retried request returns the same record.
        let again = create_manual(&db, &clock, "m1", ManualInput { attribution: Attribution::default(), started_at: 0, ended_at: 1, break_s: None }, "UTC").unwrap();
        assert_eq!(again.id, s.id);
    }

    #[test]
    fn split_180_into_60_and_120_keeps_global_180() {
        let (db, clock) = setup();
        let c = course(&db, &clock, "FIN301");
        let ch1 = courses::chapter_create(&db, &clock, &c, "Ch 1").unwrap();
        let ch2 = courses::chapter_create(&db, &clock, &c, "Ch 2").unwrap();
        let now = clock.now_ms();
        let s = create_manual(
            &db,
            &clock,
            "m",
            ManualInput { attribution: Attribution { course_id: Some(c.clone()), ..Default::default() }, started_at: now - 4 * H, ended_at: now - H, break_s: None },
            "UTC",
        )
        .unwrap();
        let seg = |ch: &str, mins: i64| SegmentInput { start_at: None, end_at: None, allocation_s: Some(mins * 60), course_id: None, chapter_id: Some(ch.into()), topic_id: None, assignment_id: None, activity: None };
        let s2 = set_segments(&db, &clock, &s.id, vec![seg(&ch1, 60), seg(&ch2, 120)]).unwrap();
        assert_eq!(s2.net_s, 180 * 60);
        assert_eq!(s2.segments.iter().map(|x| x.allocation_s).sum::<i64>(), 180 * 60);
        assert!(set_segments(&db, &clock, &s.id, vec![seg(&ch1, 100), seg(&ch2, 100)]).is_err());
        // Chapter from another course is rejected.
        let other = course(&db, &clock, "LAW210");
        let foreign = courses::chapter_create(&db, &clock, &other, "Ch X").unwrap();
        assert!(set_segments(&db, &clock, &s.id, vec![seg(&foreign, 10)]).is_err());
    }

    #[test]
    fn edits_are_audited_and_revision_checked() {
        let (db, clock) = setup();
        let now = clock.now_ms();
        let s = create_manual(&db, &clock, "m", ManualInput { attribution: Attribution::default(), started_at: now - 2 * H, ended_at: now - H, break_s: None }, "UTC").unwrap();
        let edit = SessionEdit { expected_revision: s.revision, attribution: Attribution { title: Some("Fixed".into()), ..Default::default() }, started_at: now - 3 * H, ended_at: now - H, reason: Some("Forgot to start".into()) };
        let s2 = update_session(&db, &clock, &s.id, edit.clone()).unwrap();
        assert_eq!(s2.net_s, 2 * 3600);
        assert!(s2.edited);
        assert_eq!(update_session(&db, &clock, &s.id, edit).unwrap_err().code, ErrorCode::StaleRevision);
        let audits: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM session_audit", [], |r| r.get(0))?)).unwrap();
        assert!(audits >= 1);
        set_deleted(&db, &clock, &s.id, true).unwrap();
        set_deleted(&db, &clock, &s.id, false).unwrap();
    }

    #[test]
    fn attribution_switching_requires_explicit_edit_and_validates_course() {
        let (db, clock) = setup();
        let a = course(&db, &clock, "FIN301");
        let b = course(&db, &clock, "LAW210");
        let ch_b = courses::chapter_create(&db, &clock, &b, "Ch").unwrap();
        start(&db, &clock, "s", Attribution { course_id: Some(a.clone()), ..Default::default() }, "UTC").unwrap();
        let err = update_active(&db, &clock, Attribution { course_id: Some(a.clone()), chapter_id: Some(ch_b.clone()), ..Default::default() }).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput);
        let st = update_active(&db, &clock, Attribution { chapter_id: Some(ch_b), ..Default::default() }).unwrap();
        assert_eq!(st.session.unwrap().course_id.as_deref(), Some(b.as_str()), "course inferred from chapter");
    }
}
