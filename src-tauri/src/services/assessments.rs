//! Assessments (exams, quizzes, deadlines) and their examinable scope.
//!
//! Date-only deadlines resolve with the user's explicit local cutoff
//! (`preferences.schedule.dateOnlyCutoffMinute`), stored with the row so the UI
//! can always show it — never silently assumed midnight (spec §4).
//! Each assessment with a final-review buffer owns one system `final_review`
//! study task the scheduler places before the due date (SCHEDULING_ENGINE §5.3).

use crate::domain::clock::{new_id, Clock};
use crate::domain::time::{parse_date, parse_tz, resolve_date_only, MS_PER_HOUR};
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use crate::services::courses::{ensure_chapter_in_course, ensure_course_exists, ensure_topic_in_course};
use crate::services::planning_revision;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const KINDS: [&str; 6] = ["exam", "midterm", "final", "quiz", "presentation", "other"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assessment {
    pub id: String,
    pub course_id: String,
    pub course_code: String,
    pub course_color: String,
    pub title: String,
    pub kind: String,
    pub due_at: i64,
    pub date_only: bool,
    pub due_date: Option<String>,
    pub cutoff_minute: Option<i64>,
    pub timezone: String,
    pub weight: Option<f64>,
    pub score: Option<f64>,
    pub max_score: Option<f64>,
    pub format: Option<String>,
    pub scope_all: bool,
    pub chapter_ids: Vec<String>,
    pub topic_ids: Vec<String>,
    pub final_review_minutes: i64,
    pub status: String,
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssessmentInput {
    pub title: String,
    pub kind: Option<String>,
    /// Exact due instant (UTC ms) when `date_only` is false.
    pub due_at: Option<i64>,
    pub date_only: bool,
    /// Local date when `date_only` is true.
    pub due_date: Option<String>,
    pub timezone: Option<String>,
    pub weight: Option<f64>,
    pub score: Option<f64>,
    pub max_score: Option<f64>,
    pub format: Option<String>,
    pub scope_all: bool,
    #[serde(default)]
    pub chapter_ids: Vec<String>,
    #[serde(default)]
    pub topic_ids: Vec<String>,
    pub final_review_minutes: Option<i64>,
    pub status: Option<String>,
    pub notes: Option<String>,
}

/// Resolved due instant plus the stored date-only fields.
pub struct ResolvedDue {
    pub due_at: i64,
    pub due_date: Option<String>,
    pub cutoff_minute: Option<i64>,
    pub timezone: String,
}

/// Shared by assessments and assignments.
pub fn resolve_due(c: &Connection, date_only: bool, due_at: Option<i64>, due_date: Option<&str>, tz: Option<&str>) -> AppResult<ResolvedDue> {
    let (settings_tz, prefs_json): (String, String) =
        c.query_row("SELECT timezone, preferences_json FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let timezone = tz.map(str::to_string).unwrap_or(settings_tz);
    let zone = parse_tz(&timezone)?;
    if date_only {
        let d = parse_date(due_date.ok_or_else(|| AppError::invalid("Choose a due date."))?)?;
        let prefs: crate::services::settings::Preferences = serde_json::from_str(&prefs_json).unwrap_or_default();
        let cutoff = prefs.schedule.date_only_cutoff_minute;
        Ok(ResolvedDue { due_at: resolve_date_only(d, cutoff, zone), due_date: Some(d.format("%Y-%m-%d").to_string()), cutoff_minute: Some(cutoff), timezone })
    } else {
        let at = due_at.ok_or_else(|| AppError::invalid("Choose a due date and time."))?;
        Ok(ResolvedDue { due_at: at, due_date: None, cutoff_minute: None, timezone })
    }
}

fn validate(i: &AssessmentInput) -> AppResult<String> {
    let title = i.title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::invalid("Assessment title is required (max 200 characters)."));
    }
    if let Some(k) = &i.kind {
        if !KINDS.contains(&k.as_str()) {
            return Err(AppError::invalid("Unknown assessment type."));
        }
    }
    if let Some(w) = i.weight {
        if !(0.0..=100.0).contains(&w) {
            return Err(AppError::invalid("Weight must be between 0 and 100%."));
        }
    }
    if let Some(m) = i.max_score {
        if m <= 0.0 {
            return Err(AppError::invalid("Maximum score must be positive."));
        }
    }
    if let Some(s) = i.score {
        if s < 0.0 || i.max_score.map(|m| s > m).unwrap_or(false) {
            return Err(AppError::invalid("Score must be between 0 and the maximum score."));
        }
    }
    if let Some(m) = i.final_review_minutes {
        if !(0..=48 * 60).contains(&m) {
            return Err(AppError::invalid("Final review must be between 0 and 48 hours."));
        }
    }
    if let Some(s) = &i.status {
        if !matches!(s.as_str(), "upcoming" | "done" | "cancelled") {
            return Err(AppError::invalid("Unknown assessment status."));
        }
    }
    Ok(title.to_string())
}

fn load_scope(c: &Connection, id: &str) -> AppResult<(Vec<String>, Vec<String>)> {
    let mut st = c.prepare("SELECT chapter_id FROM assessment_chapter WHERE assessment_id = ?1 ORDER BY chapter_id")?;
    let ch: Vec<String> = st.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut st = c.prepare("SELECT topic_id FROM assessment_topic WHERE assessment_id = ?1 ORDER BY topic_id")?;
    let tp: Vec<String> = st.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok((ch, tp))
}

const COLS: &str = "a.id, a.course_id, co.code, co.color, a.title, a.kind, a.due_at, a.date_only, a.due_date, a.cutoff_minute, a.timezone,
    a.weight, a.score, a.max_score, a.format, a.scope_all, a.final_review_minutes, a.status, a.notes";

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Assessment> {
    Ok(Assessment {
        id: r.get(0)?,
        course_id: r.get(1)?,
        course_code: r.get(2)?,
        course_color: r.get(3)?,
        title: r.get(4)?,
        kind: r.get(5)?,
        due_at: r.get(6)?,
        date_only: r.get::<_, i64>(7)? != 0,
        due_date: r.get(8)?,
        cutoff_minute: r.get(9)?,
        timezone: r.get(10)?,
        weight: r.get(11)?,
        score: r.get(12)?,
        max_score: r.get(13)?,
        format: r.get(14)?,
        scope_all: r.get::<_, i64>(15)? != 0,
        chapter_ids: vec![],
        topic_ids: vec![],
        final_review_minutes: r.get(16)?,
        status: r.get(17)?,
        notes: r.get(18)?,
    })
}

/// List assessments for one course, or across active courses when `course_id` is None.
pub fn list(db: &Db, course_id: Option<&str>, from_ms: Option<i64>, to_ms: Option<i64>) -> AppResult<Vec<Assessment>> {
    db.with(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM assessment a JOIN course co ON co.id = a.course_id
             WHERE a.archived_at IS NULL AND (?1 IS NULL OR a.course_id = ?1) AND (?1 IS NOT NULL OR co.archived_at IS NULL)
               AND (?2 IS NULL OR a.due_at >= ?2) AND (?3 IS NULL OR a.due_at < ?3)
             ORDER BY a.due_at, a.id"
        ))?;
        let mut out: Vec<Assessment> = st.query_map(params![course_id, from_ms, to_ms], from_row)?.collect::<Result<_, _>>()?;
        for a in out.iter_mut() {
            let (ch, tp) = load_scope(c, &a.id)?;
            a.chapter_ids = ch;
            a.topic_ids = tp;
        }
        Ok(out)
    })
}

pub fn get(db: &Db, id: &str) -> AppResult<Assessment> {
    db.with(|c| {
        let mut a = c
            .query_row(&format!("SELECT {COLS} FROM assessment a JOIN course co ON co.id = a.course_id WHERE a.id = ?1"), [id], from_row)
            .optional()?
            .ok_or_else(|| AppError::not_found("Assessment"))?;
        let (ch, tp) = load_scope(c, id)?;
        a.chapter_ids = ch;
        a.topic_ids = tp;
        Ok(a)
    })
}

/// Create (id = None) or update an assessment. Bumps the planning revision.
pub fn save(db: &Db, clock: &dyn Clock, id: Option<&str>, course_id: &str, input: AssessmentInput) -> AppResult<Assessment> {
    let title = validate(&input)?;
    let now = clock.now_ms();
    let id = id.map(str::to_string).unwrap_or_else(new_id);
    db.tx(|tx| {
        ensure_course_exists(tx, course_id)?;
        let existing: Option<String> = tx.query_row("SELECT course_id FROM assessment WHERE id = ?1", [&id], |r| r.get(0)).optional()?;
        if let Some(owner) = &existing {
            if owner != course_id {
                return Err(AppError::invalid("That assessment belongs to a different course."));
            }
        }
        for ch in &input.chapter_ids {
            ensure_chapter_in_course(tx, ch, course_id)?;
        }
        for t in &input.topic_ids {
            ensure_topic_in_course(tx, t, course_id)?;
        }
        let due = resolve_due(tx, input.date_only, input.due_at, input.due_date.as_deref(), input.timezone.as_deref())?;
        let scope_all = input.scope_all || (input.chapter_ids.is_empty() && input.topic_ids.is_empty());
        let frm = input.final_review_minutes.unwrap_or(0);
        let kind = input.kind.clone().unwrap_or_else(|| "exam".into());
        let status = input.status.clone().unwrap_or_else(|| "upcoming".into());
        if existing.is_some() {
            tx.execute(
                "UPDATE assessment SET title=?2, kind=?3, due_at=?4, date_only=?5, due_date=?6, cutoff_minute=?7, timezone=?8, weight=?9,
                        score=?10, max_score=?11, format=?12, scope_all=?13, final_review_minutes=?14, status=?15, notes=?16, updated_at=?17
                 WHERE id=?1",
                params![id, title, kind, due.due_at, input.date_only, due.due_date, due.cutoff_minute, due.timezone, input.weight, input.score,
                        input.max_score, input.format, scope_all, frm, status, input.notes.clone().unwrap_or_default(), now],
            )?;
        } else {
            tx.execute(
                "INSERT INTO assessment(id, course_id, title, kind, due_at, date_only, due_date, cutoff_minute, timezone, weight, score, max_score,
                                        format, scope_all, final_review_minutes, status, notes, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?18)",
                params![id, course_id, title, kind, due.due_at, input.date_only, due.due_date, due.cutoff_minute, due.timezone, input.weight, input.score,
                        input.max_score, input.format, scope_all, frm, status, input.notes.clone().unwrap_or_default(), now],
            )?;
        }
        tx.execute("DELETE FROM assessment_chapter WHERE assessment_id = ?1", [&id])?;
        tx.execute("DELETE FROM assessment_topic WHERE assessment_id = ?1", [&id])?;
        if !scope_all {
            for ch in &input.chapter_ids {
                tx.execute("INSERT OR IGNORE INTO assessment_chapter(assessment_id, chapter_id) VALUES (?1, ?2)", params![id, ch])?;
            }
            for t in &input.topic_ids {
                tx.execute("INSERT OR IGNORE INTO assessment_topic(assessment_id, topic_id) VALUES (?1, ?2)", params![id, t])?;
            }
        }
        sync_final_review_task(tx, now, &id, course_id, &title, due.due_at, if status == "upcoming" { frm } else { 0 })?;
        planning_revision::bump(tx, &format!("assessment “{title}” changed"))?;
        Ok(())
    })?;
    get(db, &id)
}

/// Keep the assessment's system final-review task in sync (one per assessment).
fn sync_final_review_task(c: &Connection, now: i64, assessment_id: &str, course_id: &str, title: &str, due_at: i64, minutes: i64) -> AppResult<()> {
    let existing: Option<(String, i64, i64, String)> = c
        .query_row(
            "SELECT id, estimate_s, remaining_s, status FROM study_task
             WHERE assessment_id = ?1 AND task_type = 'final_review' AND origin = 'system' AND archived_at IS NULL",
            [assessment_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let secs = minutes * 60;
    let release = due_at - 72 * MS_PER_HOUR;
    let task_title = format!("Final review — {title}");
    match (existing, secs > 0) {
        (Some((tid, est, rem, status)), true) => {
            // Preserve progress already made: remaining shrinks/grows with the estimate delta.
            let done = (est - rem).max(0);
            let new_rem = (secs - done).max(0);
            let status = if status == "cancelled" { "ready".to_string() } else { status };
            c.execute(
                "UPDATE study_task SET title=?2, estimate_s=?3, remaining_s=?4, earliest_start_at=?5, deadline_at=?6, status=?7, updated_at=?8 WHERE id=?1",
                params![tid, task_title, secs, new_rem, release, due_at, status, now],
            )?;
        }
        (Some((tid, _, _, _)), false) => {
            c.execute("UPDATE study_task SET status='cancelled', updated_at=?2 WHERE id=?1 AND status NOT IN ('completed')", params![tid, now])?;
        }
        (None, true) => {
            c.execute(
                "INSERT INTO study_task(id, course_id, assessment_id, title, completion_criteria, task_type, estimate_s, remaining_s,
                                        earliest_start_at, deadline_at, splittable, status, origin, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,'Review the whole examinable scope one last time.','final_review',?5,?5,?6,?7,1,'ready','system',?8,?8)",
                params![new_id(), course_id, assessment_id, task_title, secs, release, due_at, now],
            )?;
        }
        (None, false) => {}
    }
    Ok(())
}

pub fn archive(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.tx(|tx| {
        let n = tx.execute("UPDATE assessment SET archived_at = ?2, updated_at = ?2 WHERE id = ?1 AND archived_at IS NULL", params![id, clock.now_ms()])?;
        if n == 0 {
            return Err(AppError::not_found("Assessment"));
        }
        tx.execute(
            "UPDATE study_task SET status = 'cancelled', updated_at = ?2 WHERE assessment_id = ?1 AND origin = 'system' AND status NOT IN ('completed')",
            params![id, clock.now_ms()],
        )?;
        planning_revision::bump(tx, "assessment removed")?;
        Ok(())
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::services::courses::{chapter_create, course_create, CourseInput};

    pub fn setup() -> (Db, FixedClock, String) {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(1_700_000_000_000);
        crate::services::settings::ensure(&db, &clock, "Europe/Amsterdam").unwrap();
        let c = course_create(
            &db,
            &clock,
            CourseInput { semester_id: None, code: "FIN301".into(), title: "Finance".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap();
        (db, clock, c.id)
    }

    fn input(title: &str) -> AssessmentInput {
        AssessmentInput {
            title: title.into(),
            kind: Some("midterm".into()),
            due_at: None,
            date_only: true,
            due_date: Some("2026-12-10".into()),
            timezone: None,
            weight: Some(30.0),
            score: None,
            max_score: None,
            format: None,
            scope_all: true,
            chapter_ids: vec![],
            topic_ids: vec![],
            final_review_minutes: Some(120),
            status: None,
            notes: None,
        }
    }

    #[test]
    fn date_only_uses_explicit_cutoff_and_scope_of_4_of_12_chapters() {
        let (db, clock, course) = setup();
        let chapters: Vec<String> = (0..12).map(|i| chapter_create(&db, &clock, &course, &format!("Ch {i}")).unwrap()).collect();
        let mut i = input("Midterm");
        i.scope_all = false;
        i.chapter_ids = chapters[..4].to_vec();
        let a = save(&db, &clock, None, &course, i).unwrap();
        assert!(a.date_only);
        assert_eq!(a.cutoff_minute, Some(23 * 60 + 59));
        assert_eq!(a.timezone, "Europe/Amsterdam");
        let tz = parse_tz("Europe/Amsterdam").unwrap();
        assert_eq!(crate::domain::time::local_minute(a.due_at, tz), 23 * 60 + 59);
        assert_eq!(a.chapter_ids.len(), 4);
        assert!(!a.scope_all);
    }

    #[test]
    fn editing_due_date_bumps_revision_and_syncs_final_review_task() {
        let (db, clock, course) = setup();
        let a = save(&db, &clock, None, &course, input("Midterm")).unwrap();
        let rev1 = db.with(|c| planning_revision::current(c)).unwrap();
        let mut i = input("Midterm");
        i.due_date = Some("2026-12-12".into());
        i.final_review_minutes = Some(180);
        save(&db, &clock, Some(&a.id), &course, i).unwrap();
        let rev2 = db.with(|c| planning_revision::current(c)).unwrap();
        assert!(rev2 > rev1);
        let (est, status): (i64, String) = db
            .with(|c| Ok(c.query_row("SELECT estimate_s, status FROM study_task WHERE assessment_id = ?1", [&a.id], |r| Ok((r.get(0)?, r.get(1)?)))?))
            .unwrap();
        assert_eq!(est, 180 * 60);
        assert_eq!(status, "ready");
        let mut i = input("Midterm");
        i.final_review_minutes = Some(0);
        save(&db, &clock, Some(&a.id), &course, i).unwrap();
        let status: String = db.with(|c| Ok(c.query_row("SELECT status FROM study_task WHERE assessment_id = ?1", [&a.id], |r| r.get(0))?)).unwrap();
        assert_eq!(status, "cancelled");
    }

    #[test]
    fn cross_course_scope_rejected() {
        let (db, clock, course) = setup();
        let other = course_create(
            &db,
            &clock,
            CourseInput { semester_id: None, code: "LAW".into(), title: "Law".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap();
        let foreign = chapter_create(&db, &clock, &other.id, "Ch").unwrap();
        let mut i = input("Midterm");
        i.scope_all = false;
        i.chapter_ids = vec![foreign];
        assert!(save(&db, &clock, None, &course, i).is_err());
    }
}
