//! Assignments with milestones (spec §4). Completion and progress are set by the
//! user and are independent of logged study time.

use crate::domain::clock::{new_id, Clock};
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use crate::services::assessments::resolve_due;
use crate::services::courses::ensure_course_exists;
use crate::services::planning_revision;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const STATUSES: [&str; 8] = ["backlog", "ready", "scheduled", "in_progress", "partial", "completed", "skipped", "cancelled"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Milestone {
    pub id: String,
    pub title: String,
    pub due_at: Option<i64>,
    pub done: bool,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    pub id: String,
    pub course_id: String,
    pub course_code: String,
    pub course_color: String,
    pub title: String,
    pub instructions: String,
    pub rubric: String,
    pub due_at: i64,
    pub date_only: bool,
    pub due_date: Option<String>,
    pub cutoff_minute: Option<i64>,
    pub timezone: String,
    pub weight: Option<f64>,
    pub score: Option<f64>,
    pub max_score: Option<f64>,
    pub estimate_s: Option<i64>,
    pub status: String,
    pub milestones: Vec<Milestone>,
    /// Sum over linked, non-cancelled tasks.
    pub task_estimate_s: i64,
    pub task_remaining_s: i64,
    pub task_count: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentInput {
    pub title: String,
    pub instructions: Option<String>,
    pub rubric: Option<String>,
    pub due_at: Option<i64>,
    pub date_only: bool,
    pub due_date: Option<String>,
    pub timezone: Option<String>,
    pub weight: Option<f64>,
    pub score: Option<f64>,
    pub max_score: Option<f64>,
    pub estimate_s: Option<i64>,
    pub status: Option<String>,
}

const COLS: &str = "a.id, a.course_id, co.code, co.color, a.title, a.instructions, a.rubric, a.due_at, a.date_only, a.due_date, a.cutoff_minute,
    a.timezone, a.weight, a.score, a.max_score, a.estimate_s, a.status,
    (SELECT COALESCE(sum(estimate_s),0) FROM study_task t WHERE t.assignment_id = a.id AND t.archived_at IS NULL AND t.status <> 'cancelled'),
    (SELECT COALESCE(sum(remaining_s),0) FROM study_task t WHERE t.assignment_id = a.id AND t.archived_at IS NULL AND t.status NOT IN ('cancelled','completed','skipped')),
    (SELECT count(*) FROM study_task t WHERE t.assignment_id = a.id AND t.archived_at IS NULL AND t.status <> 'cancelled')";

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Assignment> {
    Ok(Assignment {
        id: r.get(0)?,
        course_id: r.get(1)?,
        course_code: r.get(2)?,
        course_color: r.get(3)?,
        title: r.get(4)?,
        instructions: r.get(5)?,
        rubric: r.get(6)?,
        due_at: r.get(7)?,
        date_only: r.get::<_, i64>(8)? != 0,
        due_date: r.get(9)?,
        cutoff_minute: r.get(10)?,
        timezone: r.get(11)?,
        weight: r.get(12)?,
        score: r.get(13)?,
        max_score: r.get(14)?,
        estimate_s: r.get(15)?,
        status: r.get(16)?,
        milestones: vec![],
        task_estimate_s: r.get(17)?,
        task_remaining_s: r.get(18)?,
        task_count: r.get(19)?,
    })
}

fn load_milestones(c: &rusqlite::Connection, id: &str) -> AppResult<Vec<Milestone>> {
    let mut st = c.prepare("SELECT id, title, due_at, done_at, sort_order FROM assignment_milestone WHERE assignment_id = ?1 ORDER BY sort_order, created_at")?;
    let rows = st.query_map([id], |r| {
        Ok(Milestone { id: r.get(0)?, title: r.get(1)?, due_at: r.get(2)?, done: r.get::<_, Option<i64>>(3)?.is_some(), sort_order: r.get(4)? })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn list(db: &Db, course_id: Option<&str>, include_done: bool) -> AppResult<Vec<Assignment>> {
    db.with(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM assignment a JOIN course co ON co.id = a.course_id
             WHERE a.archived_at IS NULL AND (?1 IS NULL OR a.course_id = ?1) AND (?1 IS NOT NULL OR co.archived_at IS NULL)
               AND (?2 OR a.status NOT IN ('completed','skipped','cancelled'))
             ORDER BY a.due_at, a.id"
        ))?;
        let mut out: Vec<Assignment> = st.query_map(params![course_id, include_done], from_row)?.collect::<Result<_, _>>()?;
        for a in out.iter_mut() {
            a.milestones = load_milestones(c, &a.id)?;
        }
        Ok(out)
    })
}

pub fn get(db: &Db, id: &str) -> AppResult<Assignment> {
    db.with(|c| {
        let mut a = c
            .query_row(&format!("SELECT {COLS} FROM assignment a JOIN course co ON co.id = a.course_id WHERE a.id = ?1"), [id], from_row)
            .optional()?
            .ok_or_else(|| AppError::not_found("Assignment"))?;
        a.milestones = load_milestones(c, id)?;
        Ok(a)
    })
}

fn validate(i: &AssignmentInput) -> AppResult<String> {
    let t = i.title.trim();
    if t.is_empty() || t.chars().count() > 200 {
        return Err(AppError::invalid("Assignment title is required (max 200 characters)."));
    }
    if let Some(s) = &i.status {
        if !STATUSES.contains(&s.as_str()) {
            return Err(AppError::invalid("Unknown assignment status."));
        }
    }
    if let Some(w) = i.weight {
        if !(0.0..=100.0).contains(&w) {
            return Err(AppError::invalid("Weight must be between 0 and 100%."));
        }
    }
    if let Some(e) = i.estimate_s {
        if !(0..=1000 * 3600).contains(&e) {
            return Err(AppError::invalid("Estimate is out of range."));
        }
    }
    Ok(t.to_string())
}

pub fn save(db: &Db, clock: &dyn Clock, id: Option<&str>, course_id: &str, i: AssignmentInput) -> AppResult<Assignment> {
    let title = validate(&i)?;
    let id = id.map(str::to_string).unwrap_or_else(new_id);
    let now = clock.now_ms();
    db.tx(|tx| {
        ensure_course_exists(tx, course_id)?;
        let existing: Option<String> = tx.query_row("SELECT course_id FROM assignment WHERE id = ?1", [&id], |r| r.get(0)).optional()?;
        if let Some(owner) = &existing {
            if owner != course_id {
                return Err(AppError::invalid("That assignment belongs to a different course."));
            }
        }
        let due = resolve_due(tx, i.date_only, i.due_at, i.due_date.as_deref(), i.timezone.as_deref())?;
        let status = i.status.clone().unwrap_or_else(|| "backlog".into());
        if existing.is_some() {
            tx.execute(
                "UPDATE assignment SET title=?2, instructions=?3, rubric=?4, due_at=?5, date_only=?6, due_date=?7, cutoff_minute=?8, timezone=?9,
                        weight=?10, score=?11, max_score=?12, estimate_s=?13, status=?14, updated_at=?15 WHERE id=?1",
                params![id, title, i.instructions.clone().unwrap_or_default(), i.rubric.clone().unwrap_or_default(), due.due_at, i.date_only,
                        due.due_date, due.cutoff_minute, due.timezone, i.weight, i.score, i.max_score, i.estimate_s, status, now],
            )?;
        } else {
            tx.execute(
                "INSERT INTO assignment(id, course_id, title, instructions, rubric, due_at, date_only, due_date, cutoff_minute, timezone,
                                        weight, score, max_score, estimate_s, status, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?16)",
                params![id, course_id, title, i.instructions.clone().unwrap_or_default(), i.rubric.clone().unwrap_or_default(), due.due_at, i.date_only,
                        due.due_date, due.cutoff_minute, due.timezone, i.weight, i.score, i.max_score, i.estimate_s, status, now],
            )?;
        }
        planning_revision::bump(tx, &format!("assignment “{title}” changed"))?;
        Ok(())
    })?;
    get(db, &id)
}

pub fn archive(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.tx(|tx| {
        let n = tx.execute("UPDATE assignment SET archived_at = ?2, updated_at = ?2 WHERE id = ?1 AND archived_at IS NULL", params![id, clock.now_ms()])?;
        if n == 0 {
            return Err(AppError::not_found("Assignment"));
        }
        planning_revision::bump(tx, "assignment removed")?;
        Ok(())
    })
}

pub fn milestone_add(db: &Db, clock: &dyn Clock, assignment_id: &str, title: &str, due_at: Option<i64>) -> AppResult<String> {
    let t = title.trim();
    if t.is_empty() || t.chars().count() > 200 {
        return Err(AppError::invalid("Milestone title is required."));
    }
    let id = new_id();
    db.tx(|tx| {
        let found: Option<i64> = tx.query_row("SELECT 1 FROM assignment WHERE id = ?1", [assignment_id], |r| r.get(0)).optional()?;
        if found.is_none() {
            return Err(AppError::not_found("Assignment"));
        }
        let next: i64 = tx.query_row("SELECT COALESCE(max(sort_order), -1) + 1 FROM assignment_milestone WHERE assignment_id = ?1", [assignment_id], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO assignment_milestone(id, assignment_id, title, due_at, sort_order, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
            params![id, assignment_id, t, due_at, next, clock.now_ms()],
        )?;
        Ok(())
    })?;
    Ok(id)
}

pub fn milestone_set_done(db: &Db, clock: &dyn Clock, id: &str, done: bool) -> AppResult<()> {
    db.with(|c| {
        let now = clock.now_ms();
        let n = c.execute(
            "UPDATE assignment_milestone SET done_at = CASE WHEN ?2 THEN COALESCE(done_at, ?3) ELSE NULL END, updated_at = ?3 WHERE id = ?1",
            params![id, done, now],
        )?;
        if n == 0 {
            return Err(AppError::not_found("Milestone"));
        }
        Ok(())
    })
}

pub fn milestone_delete(db: &Db, id: &str) -> AppResult<()> {
    db.with(|c| {
        let n = c.execute("DELETE FROM assignment_milestone WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(AppError::not_found("Milestone"));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::assessments::tests::setup;

    #[test]
    fn create_with_milestones_and_status_independent_of_time() {
        let (db, clock, course) = setup();
        let a = save(
            &db,
            &clock,
            None,
            &course,
            AssignmentInput { title: "Essay".into(), instructions: None, rubric: None, due_at: Some(1_800_000_000_000), date_only: false, due_date: None, timezone: None, weight: Some(20.0), score: None, max_score: None, estimate_s: Some(3600 * 10), status: None },
        )
        .unwrap();
        assert_eq!(a.status, "backlog");
        let m = milestone_add(&db, &clock, &a.id, "Outline", None).unwrap();
        milestone_set_done(&db, &clock, &m, true).unwrap();
        let a = get(&db, &a.id).unwrap();
        assert!(a.milestones[0].done);
        assert_eq!(list(&db, Some(&course), false).unwrap().len(), 1);
    }
}
