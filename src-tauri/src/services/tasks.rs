//! Study tasks and their prerequisites (spec §10.2). Every write bumps the
//! planning revision. Dependency graphs are validated (no cycles, same course).

use crate::domain::clock::{new_id, Clock};
use crate::domain::scheduler::topo_order;
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use crate::services::courses::{ensure_chapter_in_course, ensure_course_exists, ensure_topic_in_course};
use crate::services::planning_revision;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const TASK_TYPES: [&str; 9] = ["reading", "active_recall", "review", "practice", "writing", "research", "mock", "final_review", "other"];
pub const STATUSES: [&str; 8] = ["backlog", "ready", "scheduled", "in_progress", "partial", "completed", "skipped", "cancelled"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub course_id: String,
    pub course_code: String,
    pub course_color: String,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub assignment_id: Option<String>,
    pub assessment_id: Option<String>,
    pub title: String,
    pub completion_criteria: String,
    pub task_type: String,
    pub estimate_s: i64,
    pub remaining_s: i64,
    pub earliest_start_at: Option<i64>,
    pub deadline_at: Option<i64>,
    pub importance: Option<f64>,
    pub splittable: bool,
    pub min_block_s: Option<i64>,
    pub status: String,
    pub origin: String,
    pub prerequisite_ids: Vec<String>,
    /// Future planned minutes currently on the calendar for this task.
    pub planned_s: i64,
    pub completed_at: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskInput {
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub assignment_id: Option<String>,
    pub assessment_id: Option<String>,
    pub title: String,
    pub completion_criteria: Option<String>,
    pub task_type: Option<String>,
    pub estimate_s: i64,
    pub remaining_s: Option<i64>,
    pub earliest_start_at: Option<i64>,
    pub deadline_at: Option<i64>,
    pub importance: Option<f64>,
    pub splittable: Option<bool>,
    pub min_block_s: Option<i64>,
    pub status: Option<String>,
    #[serde(default)]
    pub prerequisite_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskFilter {
    pub course_id: Option<String>,
    pub assignment_id: Option<String>,
    pub assessment_id: Option<String>,
    #[serde(default)]
    pub include_done: bool,
}

const COLS: &str = "t.id, t.course_id, co.code, co.color, t.chapter_id, t.topic_id, t.assignment_id, t.assessment_id, t.title, t.completion_criteria,
    t.task_type, t.estimate_s, t.remaining_s, t.earliest_start_at, t.deadline_at, t.importance, t.splittable, t.min_block_s, t.status, t.origin, t.completed_at";

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        course_id: r.get(1)?,
        course_code: r.get(2)?,
        course_color: r.get(3)?,
        chapter_id: r.get(4)?,
        topic_id: r.get(5)?,
        assignment_id: r.get(6)?,
        assessment_id: r.get(7)?,
        title: r.get(8)?,
        completion_criteria: r.get(9)?,
        task_type: r.get(10)?,
        estimate_s: r.get(11)?,
        remaining_s: r.get(12)?,
        earliest_start_at: r.get(13)?,
        deadline_at: r.get(14)?,
        importance: r.get(15)?,
        splittable: r.get::<_, i64>(16)? != 0,
        min_block_s: r.get(17)?,
        status: r.get(18)?,
        origin: r.get(19)?,
        prerequisite_ids: vec![],
        planned_s: 0,
        completed_at: r.get(20)?,
    })
}

fn fill(c: &Connection, t: &mut Task, now: i64) -> AppResult<()> {
    let mut st = c.prepare("SELECT prerequisite_id FROM task_dependency WHERE task_id = ?1 ORDER BY prerequisite_id")?;
    t.prerequisite_ids = st.query_map([&t.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    t.planned_s = c.query_row(
        "SELECT COALESCE(sum((end_at - max(start_at, ?2)) / 1000), 0) FROM schedule_block WHERE task_id = ?1 AND state = 'planned' AND end_at > ?2",
        params![t.id, now],
        |r| r.get(0),
    )?;
    Ok(())
}

pub fn list(db: &Db, f: &TaskFilter, now: i64) -> AppResult<Vec<Task>> {
    db.with(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM study_task t JOIN course co ON co.id = t.course_id
             WHERE t.archived_at IS NULL AND (?1 IS NULL OR t.course_id = ?1) AND (?2 IS NULL OR t.assignment_id = ?2)
               AND (?3 IS NULL OR t.assessment_id = ?3) AND (?1 IS NOT NULL OR co.archived_at IS NULL)
               AND (?4 OR t.status NOT IN ('completed','skipped','cancelled'))
             ORDER BY COALESCE(t.deadline_at, 9223372036854775807), t.sort_order, t.created_at, t.id"
        ))?;
        let mut out: Vec<Task> = st.query_map(params![f.course_id, f.assignment_id, f.assessment_id, f.include_done], from_row)?.collect::<Result<_, _>>()?;
        for t in out.iter_mut() {
            fill(c, t, now)?;
        }
        Ok(out)
    })
}

pub fn get(db: &Db, id: &str, now: i64) -> AppResult<Task> {
    db.with(|c| {
        let mut t = c
            .query_row(&format!("SELECT {COLS} FROM study_task t JOIN course co ON co.id = t.course_id WHERE t.id = ?1"), [id], from_row)
            .optional()?
            .ok_or_else(|| AppError::not_found("Task"))?;
        fill(c, &mut t, now)?;
        Ok(t)
    })
}

fn validate(i: &TaskInput) -> AppResult<String> {
    let title = i.title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::invalid("Give the task a specific title (max 200 characters)."));
    }
    if let Some(t) = &i.task_type {
        if !TASK_TYPES.contains(&t.as_str()) {
            return Err(AppError::invalid("Unknown task type."));
        }
    }
    if let Some(s) = &i.status {
        if !STATUSES.contains(&s.as_str()) {
            return Err(AppError::invalid("Unknown task status."));
        }
    }
    if !(0..=500 * 3600).contains(&i.estimate_s) {
        return Err(AppError::invalid("Estimate must be between 0 and 500 hours."));
    }
    let rem = i.remaining_s.unwrap_or(i.estimate_s);
    if rem < 0 || rem > i.estimate_s {
        return Err(AppError::invalid("Remaining time must be between 0 and the estimate. Raise the estimate if the task grew."));
    }
    if let Some(m) = i.min_block_s {
        if !(5 * 60..=8 * 3600).contains(&m) {
            return Err(AppError::invalid("Minimum block must be between 5 minutes and 8 hours."));
        }
    }
    if let Some(imp) = i.importance {
        if !(0.0..=1.0).contains(&imp) {
            return Err(AppError::invalid("Importance must be between 0 and 1."));
        }
    }
    if let (Some(s), Some(d)) = (i.earliest_start_at, i.deadline_at) {
        if d <= s {
            return Err(AppError::invalid("The deadline must be after the earliest start."));
        }
    }
    Ok(title.to_string())
}

fn ensure_link_in_course(c: &Connection, table: &str, id: &str, course_id: &str, what: &str) -> AppResult<()> {
    let owner: Option<String> = c.query_row(&format!("SELECT course_id FROM {table} WHERE id = ?1"), [id], |r| r.get(0)).optional()?;
    match owner {
        Some(o) if o == course_id => Ok(()),
        Some(_) => Err(AppError::invalid(format!("That {what} belongs to a different course."))),
        None => Err(AppError::not_found(what)),
    }
}

/// Replace a task's prerequisites, rejecting cycles and cross-course links (T19).
fn set_prerequisites(c: &Connection, task_id: &str, course_id: &str, prereqs: &[String]) -> AppResult<()> {
    for p in prereqs {
        if p == task_id {
            return Err(AppError::invalid("A task can't depend on itself."));
        }
        ensure_link_in_course(c, "study_task", p, course_id, "prerequisite task")?;
    }
    // Build the course's graph with the proposed edges and check for cycles.
    let mut st = c.prepare("SELECT id FROM study_task WHERE course_id = ?1 AND archived_at IS NULL ORDER BY id")?;
    let mut ids: Vec<String> = st.query_map([course_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    if !ids.iter().any(|i| i == task_id) {
        ids.push(task_id.to_string());
    }
    let mut st = c.prepare(
        "SELECT d.task_id, d.prerequisite_id FROM task_dependency d JOIN study_task t ON t.id = d.task_id WHERE t.course_id = ?1 AND d.task_id <> ?2",
    )?;
    let mut edges: Vec<(String, String)> = st.query_map(params![course_id, task_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    edges.extend(prereqs.iter().map(|p| (task_id.to_string(), p.clone())));
    if let Err(cycle) = topo_order(&ids, &edges) {
        return Err(AppError::invalid("These prerequisites would create a circular dependency.")
            .with_details(serde_json::json!({ "cycle": cycle })));
    }
    c.execute("DELETE FROM task_dependency WHERE task_id = ?1", [task_id])?;
    for p in prereqs {
        c.execute("INSERT OR IGNORE INTO task_dependency(task_id, prerequisite_id) VALUES (?1, ?2)", params![task_id, p])?;
    }
    Ok(())
}

pub fn save(db: &Db, clock: &dyn Clock, id: Option<&str>, course_id: &str, i: TaskInput) -> AppResult<Task> {
    let title = validate(&i)?;
    let id = id.map(str::to_string).unwrap_or_else(new_id);
    let now = clock.now_ms();
    db.tx(|tx| {
        ensure_course_exists(tx, course_id)?;
        let existing: Option<(String, String)> =
            tx.query_row("SELECT course_id, origin FROM study_task WHERE id = ?1", [&id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        if let Some((owner, _)) = &existing {
            if owner != course_id {
                return Err(AppError::invalid("That task belongs to a different course."));
            }
        }
        if let Some(ch) = &i.chapter_id {
            ensure_chapter_in_course(tx, ch, course_id)?;
        }
        if let Some(t) = &i.topic_id {
            ensure_topic_in_course(tx, t, course_id)?;
        }
        if let Some(a) = &i.assignment_id {
            ensure_link_in_course(tx, "assignment", a, course_id, "assignment")?;
        }
        if let Some(a) = &i.assessment_id {
            ensure_link_in_course(tx, "assessment", a, course_id, "assessment")?;
        }
        let rem = i.remaining_s.unwrap_or(i.estimate_s);
        let status = i.status.clone().unwrap_or_else(|| "ready".into());
        let completed_at: Option<i64> = if status == "completed" { Some(now) } else { None };
        if existing.is_some() {
            tx.execute(
                "UPDATE study_task SET chapter_id=?2, topic_id=?3, assignment_id=?4, assessment_id=?5, title=?6, completion_criteria=?7,
                        task_type=?8, estimate_s=?9, remaining_s=?10, earliest_start_at=?11, deadline_at=?12, importance=?13, splittable=?14,
                        min_block_s=?15, status=?16, completed_at = CASE WHEN ?16 = 'completed' THEN COALESCE(completed_at, ?17) ELSE NULL END,
                        updated_at=?17 WHERE id=?1",
                params![id, i.chapter_id, i.topic_id, i.assignment_id, i.assessment_id, title, i.completion_criteria.clone().unwrap_or_default(),
                        i.task_type.clone().unwrap_or_else(|| "other".into()), i.estimate_s, rem, i.earliest_start_at, i.deadline_at, i.importance,
                        i.splittable.unwrap_or(true), i.min_block_s, status, now],
            )?;
        } else {
            tx.execute(
                "INSERT INTO study_task(id, course_id, chapter_id, topic_id, assignment_id, assessment_id, title, completion_criteria, task_type,
                                        estimate_s, remaining_s, earliest_start_at, deadline_at, importance, splittable, min_block_s, status,
                                        origin, created_at, updated_at, completed_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,'manual',?18,?18,?19)",
                params![id, course_id, i.chapter_id, i.topic_id, i.assignment_id, i.assessment_id, title, i.completion_criteria.clone().unwrap_or_default(),
                        i.task_type.clone().unwrap_or_else(|| "other".into()), i.estimate_s, rem, i.earliest_start_at, i.deadline_at, i.importance,
                        i.splittable.unwrap_or(true), i.min_block_s, status, now, completed_at],
            )?;
        }
        set_prerequisites(tx, &id, course_id, &i.prerequisite_ids)?;
        planning_revision::bump(tx, &format!("task “{title}” changed"))?;
        Ok(())
    })?;
    get(db, &id, now)
}

/// Status change. Completing a task never happens automatically from logged time.
pub fn set_status(db: &Db, clock: &dyn Clock, id: &str, status: &str) -> AppResult<Task> {
    if !STATUSES.contains(&status) {
        return Err(AppError::invalid("Unknown task status."));
    }
    let now = clock.now_ms();
    db.tx(|tx| {
        let n = tx.execute(
            "UPDATE study_task SET status = ?2, completed_at = CASE WHEN ?2 = 'completed' THEN COALESCE(completed_at, ?3) ELSE NULL END,
                    remaining_s = CASE WHEN ?2 = 'completed' THEN 0 ELSE remaining_s END, updated_at = ?3
             WHERE id = ?1 AND archived_at IS NULL",
            params![id, status, now],
        )?;
        if n == 0 {
            return Err(AppError::not_found("Task"));
        }
        if matches!(status, "completed" | "skipped" | "cancelled") {
            // Free its future planned time (history untouched).
            tx.execute(
                "UPDATE schedule_block SET state = 'cancelled', updated_at = ?2 WHERE task_id = ?1 AND state = 'planned' AND start_at >= ?2 AND locked = 0",
                params![id, now],
            )?;
        }
        planning_revision::bump(tx, if status == "completed" { "task completed" } else { "task status changed" })?;
        Ok(())
    })?;
    get(db, id, now)
}

pub fn archive(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let n = tx.execute("UPDATE study_task SET archived_at = ?2, updated_at = ?2 WHERE id = ?1 AND archived_at IS NULL", params![id, now])?;
        if n == 0 {
            return Err(AppError::not_found("Task"));
        }
        tx.execute("DELETE FROM task_dependency WHERE task_id = ?1 OR prerequisite_id = ?1", [id])?;
        tx.execute("UPDATE schedule_block SET state = 'cancelled', updated_at = ?2 WHERE task_id = ?1 AND state = 'planned' AND start_at >= ?2", params![id, now])?;
        planning_revision::bump(tx, "task removed")?;
        Ok(())
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::services::assessments::tests::setup;
    use crate::services::courses::{course_create, CourseInput};

    pub fn input(title: &str, prereqs: Vec<String>) -> TaskInput {
        TaskInput {
            chapter_id: None,
            topic_id: None,
            assignment_id: None,
            assessment_id: None,
            title: title.into(),
            completion_criteria: None,
            task_type: Some("active_recall".into()),
            estimate_s: 3600,
            remaining_s: None,
            earliest_start_at: None,
            deadline_at: None,
            importance: None,
            splittable: None,
            min_block_s: None,
            status: None,
            prerequisite_ids: prereqs,
        }
    }

    #[test]
    fn t19_dependency_cycle_rejected_without_corruption() {
        let (db, clock, course) = setup();
        let a = save(&db, &clock, None, &course, input("Ch 12 Round 1 — definitions", vec![])).unwrap();
        let b = save(&db, &clock, None, &course, input("Ch 12 Round 2 — comparisons", vec![a.id.clone()])).unwrap();
        let err = save(&db, &clock, Some(&a.id), &course, input("Ch 12 Round 1 — definitions", vec![b.id.clone()])).unwrap_err();
        assert_eq!(err.code, crate::error::ErrorCode::InvalidInput);
        // Original edges intact.
        assert_eq!(get(&db, &b.id, 0).unwrap().prerequisite_ids, vec![a.id.clone()]);
        assert!(get(&db, &a.id, 0).unwrap().prerequisite_ids.is_empty());
    }

    #[test]
    fn cross_course_prerequisite_and_bad_remaining_rejected() {
        let (db, clock, course) = setup();
        let other = course_create(
            &db,
            &clock,
            CourseInput { semester_id: None, code: "LAW".into(), title: "Law".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap();
        let foreign = save(&db, &clock, None, &other.id, input("Read ch 1", vec![])).unwrap();
        assert!(save(&db, &clock, None, &course, input("X", vec![foreign.id])).is_err());
        let mut bad = input("Y", vec![]);
        bad.remaining_s = Some(7200);
        assert!(save(&db, &clock, None, &course, bad).is_err());
    }

    #[test]
    fn completing_sets_remaining_zero_and_cancels_future_blocks() {
        let (db, clock, course) = setup();
        let t = save(&db, &clock, None, &course, input("Read ch 3", vec![])).unwrap();
        let now = clock.now_ms();
        db.with(|c| {
            c.execute(
                "INSERT INTO schedule_block(id, task_id, course_id, title, start_at, end_at, state, created_at, updated_at) VALUES ('b', ?1, ?2, 'x', ?3, ?4, 'planned', 0, 0)",
                params![t.id, course, now + 3_600_000, now + 7_200_000],
            )?;
            Ok(())
        })
        .unwrap();
        let t = set_status(&db, &clock, &t.id, "completed").unwrap();
        assert_eq!(t.remaining_s, 0);
        let st: String = db.with(|c| Ok(c.query_row("SELECT state FROM schedule_block WHERE id='b'", [], |r| r.get(0))?)).unwrap();
        assert_eq!(st, "cancelled");
    }
}
