//! Courses, semesters, chapters and the topic inventory.

use crate::domain::clock::{new_id, Clock};
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

pub const COURSE_COLORS: [&str; 10] = ["ink", "sky", "lagoon", "pine", "moss", "ochre", "clay", "rose", "plum", "slate"];
const SOURCE_POLICIES: [&str; 3] = ["strict", "exam_only", "general"];
const CONCEPT_TYPES: [&str; 11] =
    ["definition", "comparison", "framework", "list", "case", "formula", "graph", "procedure", "exception", "application", "other"];

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Semester {
    pub id: String,
    pub label: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextAssessment {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub due_at: i64,
    pub date_only: bool,
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CourseSummary {
    pub id: String,
    pub code: String,
    pub title: String,
    pub color: String,
    pub semester_id: Option<String>,
    pub semester_label: Option<String>,
    pub pinned: bool,
    pub archived: bool,
    pub is_example: bool,
    pub chapter_count: i64,
    pub chapters_read: i64,
    pub confirmed_topics: i64,
    pub assessed_topics: i64,
    pub mastered_topics: i64,
    pub next_assessment: Option<NextAssessment>,
    pub last_opened_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub id: String,
    pub semester_id: Option<String>,
    pub code: String,
    pub title: String,
    pub professor: Option<String>,
    pub color: String,
    pub instructions: String,
    pub target_grade: Option<String>,
    pub study_hour_target_s: Option<i64>,
    pub exam_format: Option<String>,
    pub source_policy: String,
    pub pinned: bool,
    pub is_example: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived_at: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CourseInput {
    pub semester_id: Option<String>,
    pub code: String,
    pub title: String,
    pub professor: Option<String>,
    pub color: Option<String>,
    pub instructions: Option<String>,
    pub target_grade: Option<String>,
    pub study_hour_target_s: Option<i64>,
    pub exam_format: Option<String>,
    pub source_policy: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub id: String,
    pub course_id: String,
    pub name: String,
    pub sort_order: i64,
    pub reading_state: String,
    pub notes: String,
    pub archived: bool,
    pub topic_count: i64,
    pub confirmed_topics: i64,
    pub assessed_topics: i64,
    pub mastered_topics: i64,
    /// Per-status counts over confirmed in-scope topics (design review #1: never collapse to one status).
    pub status_counts: StatusCounts,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StatusCounts {
    pub not_tested: i64,
    pub relearn: i64,
    pub redo: i64,
    pub mastered_revisit: i64,
    pub mastered: i64,
}

impl StatusCounts {
    fn add(&mut self, status: &str) {
        match status {
            "relearn" => self.relearn += 1,
            "redo" => self.redo += 1,
            "mastered_revisit" => self.mastered_revisit += 1,
            "mastered" => self.mastered += 1,
            _ => self.not_tested += 1,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub id: String,
    pub course_id: String,
    pub chapter_id: Option<String>,
    pub title: String,
    pub concept_type: String,
    pub scope: String,
    pub difficulty: Option<i64>,
    pub expected_minutes: Option<i64>,
    pub inventory_status: String,
    pub origin: String,
    pub notes: String,
    pub sort_order: i64,
    pub mastery_status: String,
    pub mastery_ambiguous: bool,
    pub source_chunk_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicInput {
    pub chapter_id: Option<String>,
    pub title: String,
    pub concept_type: Option<String>,
    pub scope: Option<String>,
    pub difficulty: Option<i64>,
    pub expected_minutes: Option<i64>,
    pub notes: Option<String>,
    pub inventory_status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePreview {
    pub course_id: String,
    pub code: String,
    pub counts: Vec<(String, i64)>,
    pub sessions_kept_uncategorized: i64,
}

// ---------------------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------------------

fn clean(s: &str, field: &str, max: usize) -> AppResult<String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(AppError::invalid(format!("{field} is required.")));
    }
    if t.chars().count() > max {
        return Err(AppError::invalid(format!("{field} must be at most {max} characters.")));
    }
    Ok(t.to_string())
}

fn opt_clean(s: Option<String>, max: usize, field: &str) -> AppResult<Option<String>> {
    match s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        Some(v) if v.chars().count() > max => Err(AppError::invalid(format!("{field} must be at most {max} characters."))),
        other => Ok(other),
    }
}

pub fn ensure_course_exists(c: &Connection, course_id: &str) -> AppResult<()> {
    let found: Option<i64> = c.query_row("SELECT 1 FROM course WHERE id = ?1", [course_id], |r| r.get(0)).optional()?;
    found.map(|_| ()).ok_or_else(|| AppError::not_found("Course"))
}

/// Verify that a chapter belongs to the given course (cross-course integrity, spec §14).
pub fn ensure_chapter_in_course(c: &Connection, chapter_id: &str, course_id: &str) -> AppResult<()> {
    let owner: Option<String> = c.query_row("SELECT course_id FROM chapter WHERE id = ?1", [chapter_id], |r| r.get(0)).optional()?;
    match owner {
        Some(o) if o == course_id => Ok(()),
        Some(_) => Err(AppError::invalid("That chapter belongs to a different course.")),
        None => Err(AppError::not_found("Chapter")),
    }
}

pub fn ensure_topic_in_course(c: &Connection, topic_id: &str, course_id: &str) -> AppResult<()> {
    let owner: Option<String> = c.query_row("SELECT course_id FROM topic WHERE id = ?1", [topic_id], |r| r.get(0)).optional()?;
    match owner {
        Some(o) if o == course_id => Ok(()),
        Some(_) => Err(AppError::invalid("That topic belongs to a different course.")),
        None => Err(AppError::not_found("Topic")),
    }
}

// ---------------------------------------------------------------------------
// Semesters
// ---------------------------------------------------------------------------

pub fn semester_list(db: &Db) -> AppResult<Vec<Semester>> {
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT id, label, start_date, end_date, archived_at FROM semester ORDER BY COALESCE(start_date, '9999') DESC, label",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Semester {
                id: r.get(0)?,
                label: r.get(1)?,
                start_date: r.get(2)?,
                end_date: r.get(3)?,
                archived: r.get::<_, Option<i64>>(4)?.is_some(),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

pub fn semester_create(db: &Db, clock: &dyn Clock, label: &str, start: Option<String>, end: Option<String>) -> AppResult<Semester> {
    let label = clean(label, "Semester name", 80)?;
    for d in [&start, &end].into_iter().flatten() {
        crate::domain::time::parse_date(d)?;
    }
    if let (Some(s), Some(e)) = (&start, &end) {
        if e < s {
            return Err(AppError::invalid("The semester must end after it starts."));
        }
    }
    let id = new_id();
    let now = clock.now_ms();
    db.with(|c| {
        c.execute(
            "INSERT INTO semester(id, label, start_date, end_date, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, label, start, end, now],
        )?;
        Ok(())
    })?;
    Ok(Semester { id, label, start_date: start, end_date: end, archived: false })
}

// ---------------------------------------------------------------------------
// Courses
// ---------------------------------------------------------------------------

const COURSE_COLS: &str = "id, semester_id, code, title, professor, color, instructions, target_grade, study_hour_target_s,
     exam_format, source_policy, pinned, is_example, created_at, updated_at, archived_at";

fn course_from_row(r: &Row) -> rusqlite::Result<Course> {
    Ok(Course {
        id: r.get(0)?,
        semester_id: r.get(1)?,
        code: r.get(2)?,
        title: r.get(3)?,
        professor: r.get(4)?,
        color: r.get(5)?,
        instructions: r.get(6)?,
        target_grade: r.get(7)?,
        study_hour_target_s: r.get(8)?,
        exam_format: r.get(9)?,
        source_policy: r.get(10)?,
        pinned: r.get::<_, i64>(11)? != 0,
        is_example: r.get::<_, i64>(12)? != 0,
        created_at: r.get(13)?,
        updated_at: r.get(14)?,
        archived_at: r.get(15)?,
    })
}

pub fn course_get(db: &Db, id: &str) -> AppResult<Course> {
    db.with(|c| {
        c.query_row(&format!("SELECT {COURSE_COLS} FROM course WHERE id = ?1"), [id], course_from_row)
            .optional()?
            .ok_or_else(|| AppError::not_found("Course"))
    })
}

fn validate_course_input(c: &Connection, input: &CourseInput) -> AppResult<()> {
    if let Some(color) = &input.color {
        if !COURSE_COLORS.contains(&color.as_str()) {
            return Err(AppError::invalid("Choose one of the course colors."));
        }
    }
    if let Some(p) = &input.source_policy {
        if !SOURCE_POLICIES.contains(&p.as_str()) {
            return Err(AppError::invalid("Unknown source policy."));
        }
    }
    if let Some(h) = input.study_hour_target_s {
        if !(0..=10_000 * 3600).contains(&h) {
            return Err(AppError::invalid("Study-hour target is out of range."));
        }
    }
    if let Some(sid) = &input.semester_id {
        let found: Option<i64> = c.query_row("SELECT 1 FROM semester WHERE id = ?1", [sid], |r| r.get(0)).optional()?;
        if found.is_none() {
            return Err(AppError::not_found("Semester"));
        }
    }
    Ok(())
}

fn next_free_color(c: &Connection) -> AppResult<String> {
    let mut st = c.prepare("SELECT color FROM course WHERE archived_at IS NULL")?;
    let used: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let free = COURSE_COLORS.iter().find(|k| !used.iter().any(|u| u == *k));
    Ok(free.unwrap_or(&COURSE_COLORS[used.len() % COURSE_COLORS.len()]).to_string())
}

pub fn course_create(db: &Db, clock: &dyn Clock, input: CourseInput) -> AppResult<Course> {
    let code = clean(&input.code, "Course code", 32)?;
    let title = clean(&input.title, "Course title", 200)?;
    let id = new_id();
    let now = clock.now_ms();
    db.tx(|tx| {
        validate_course_input(tx, &input)?;
        let color = match &input.color {
            Some(c) => c.clone(),
            None => next_free_color(tx)?,
        };
        tx.execute(
            "INSERT INTO course(id, semester_id, code, title, professor, color, instructions, target_grade, study_hour_target_s,
                                exam_format, source_policy, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
            params![
                id,
                input.semester_id,
                code,
                title,
                opt_clean(input.professor.clone(), 120, "Professor")?,
                color,
                input.instructions.clone().unwrap_or_default().trim(),
                opt_clean(input.target_grade.clone(), 32, "Target grade")?,
                input.study_hour_target_s,
                opt_clean(input.exam_format.clone(), 500, "Exam format")?,
                input.source_policy.clone().unwrap_or_else(|| "strict".into()),
                now
            ],
        )?;
        tx.execute(
            "INSERT INTO cheat_sheet(id, course_id, title, created_at, updated_at) VALUES (?1, ?2, 'Course cheat sheet', ?3, ?3)",
            params![new_id(), id, now],
        )?;
        Ok(())
    })?;
    course_get(db, &id)
}

pub fn course_update(db: &Db, clock: &dyn Clock, id: &str, input: CourseInput) -> AppResult<Course> {
    let code = clean(&input.code, "Course code", 32)?;
    let title = clean(&input.title, "Course title", 200)?;
    db.tx(|tx| {
        ensure_course_exists(tx, id)?;
        validate_course_input(tx, &input)?;
        tx.execute(
            "UPDATE course SET semester_id = ?2, code = ?3, title = ?4, professor = ?5, color = COALESCE(?6, color),
                    instructions = ?7, target_grade = ?8, study_hour_target_s = ?9, exam_format = ?10,
                    source_policy = COALESCE(?11, source_policy), updated_at = ?12
             WHERE id = ?1",
            params![
                id,
                input.semester_id,
                code,
                title,
                opt_clean(input.professor.clone(), 120, "Professor")?,
                input.color,
                input.instructions.clone().unwrap_or_default().trim(),
                opt_clean(input.target_grade.clone(), 32, "Target grade")?,
                input.study_hour_target_s,
                opt_clean(input.exam_format.clone(), 500, "Exam format")?,
                input.source_policy,
                clock.now_ms()
            ],
        )?;
        Ok(())
    })?;
    course_get(db, id)
}

pub fn course_set_pinned(db: &Db, clock: &dyn Clock, id: &str, pinned: bool) -> AppResult<Course> {
    db.with(|c| {
        let n = c.execute("UPDATE course SET pinned = ?2, updated_at = ?3 WHERE id = ?1", params![id, pinned as i64, clock.now_ms()])?;
        if n == 0 {
            return Err(AppError::not_found("Course"));
        }
        Ok(())
    })?;
    course_get(db, id)
}

pub fn course_touch(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.with(|c| {
        c.execute("UPDATE course SET last_opened_at = ?2 WHERE id = ?1", params![id, clock.now_ms()])?;
        Ok(())
    })
}

/// Archive keeps every record (grades, hours, files) and removes the course from
/// planning and default views. Restore reverses it exactly.
pub fn course_set_archived(db: &Db, clock: &dyn Clock, id: &str, archived: bool) -> AppResult<Course> {
    db.tx(|tx| {
        ensure_course_exists(tx, id)?;
        let now = clock.now_ms();
        tx.execute(
            "UPDATE course SET archived_at = CASE WHEN ?2 THEN COALESCE(archived_at, ?3) ELSE NULL END, updated_at = ?3 WHERE id = ?1",
            params![id, archived, now],
        )?;
        crate::services::planning_revision::bump(tx, if archived { "course archived" } else { "course restored" })?;
        Ok(())
    })?;
    course_get(db, id)
}

pub fn course_list(db: &Db, include_archived: bool, now_ms: i64) -> AppResult<Vec<CourseSummary>> {
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT co.id, co.code, co.title, co.color, co.semester_id, s.label, co.pinned, co.archived_at, co.is_example,
                    co.last_opened_at, co.created_at,
                    (SELECT count(*) FROM chapter ch WHERE ch.course_id = co.id AND ch.archived_at IS NULL),
                    (SELECT count(*) FROM chapter ch WHERE ch.course_id = co.id AND ch.archived_at IS NULL AND ch.reading_state = 'read'),
                    (SELECT count(*) FROM topic t WHERE t.course_id = co.id AND t.archived_at IS NULL
                        AND t.inventory_status = 'confirmed' AND t.scope = 'in_scope'),
                    (SELECT count(*) FROM topic t JOIN mastery_record m ON m.subject_kind = 'topic' AND m.subject_id = t.id
                        WHERE t.course_id = co.id AND t.archived_at IS NULL AND t.inventory_status = 'confirmed'
                        AND t.scope = 'in_scope' AND m.status <> 'not_tested'),
                    (SELECT count(*) FROM topic t JOIN mastery_record m ON m.subject_kind = 'topic' AND m.subject_id = t.id
                        WHERE t.course_id = co.id AND t.archived_at IS NULL AND t.inventory_status = 'confirmed'
                        AND t.scope = 'in_scope' AND m.status = 'mastered')
             FROM course co LEFT JOIN semester s ON s.id = co.semester_id
             WHERE (?1 OR co.archived_at IS NULL)
             ORDER BY co.archived_at IS NOT NULL, co.code COLLATE NOCASE",
        )?;
        let mut out: Vec<CourseSummary> = st
            .query_map([include_archived], |r| {
                Ok(CourseSummary {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    title: r.get(2)?,
                    color: r.get(3)?,
                    semester_id: r.get(4)?,
                    semester_label: r.get(5)?,
                    pinned: r.get::<_, i64>(6)? != 0,
                    archived: r.get::<_, Option<i64>>(7)?.is_some(),
                    is_example: r.get::<_, i64>(8)? != 0,
                    last_opened_at: r.get(9)?,
                    created_at: r.get(10)?,
                    chapter_count: r.get(11)?,
                    chapters_read: r.get(12)?,
                    confirmed_topics: r.get(13)?,
                    assessed_topics: r.get(14)?,
                    mastered_topics: r.get(15)?,
                    next_assessment: None,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut na = c.prepare(
            "SELECT id, title, kind, due_at, date_only, due_date FROM assessment
             WHERE course_id = ?1 AND archived_at IS NULL AND status = 'upcoming' AND due_at >= ?2
             ORDER BY due_at LIMIT 1",
        )?;
        for course in out.iter_mut() {
            course.next_assessment = na
                .query_row(params![course.id, now_ms], |r| {
                    Ok(NextAssessment {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        kind: r.get(2)?,
                        due_at: r.get(3)?,
                        date_only: r.get::<_, i64>(4)? != 0,
                        due_date: r.get(5)?,
                    })
                })
                .optional()?;
        }
        Ok(out)
    })
}

/// Records that a permanent delete would remove (spec §4: preview before delete).
pub fn course_delete_preview(db: &Db, id: &str) -> AppResult<DeletePreview> {
    let course = course_get(db, id)?;
    db.with(|c| {
        let count = |sql: &str| -> AppResult<i64> { Ok(c.query_row(sql, [id], |r| r.get(0))?) };
        let counts = vec![
            ("chapters".to_string(), count("SELECT count(*) FROM chapter WHERE course_id = ?1")?),
            ("topics".to_string(), count("SELECT count(*) FROM topic WHERE course_id = ?1")?),
            ("documents".to_string(), count("SELECT count(*) FROM document WHERE course_id = ?1")?),
            ("questions".to_string(), count("SELECT count(*) FROM question WHERE course_id = ?1")?),
            ("graded attempts".to_string(), count("SELECT count(*) FROM question_attempt WHERE course_id = ?1")?),
            ("cheat-sheet entries".to_string(), count("SELECT count(*) FROM cheat_entry WHERE course_id = ?1")?),
            ("tutor conversations".to_string(), count("SELECT count(*) FROM conversation WHERE course_id = ?1")?),
            ("assessments".to_string(), count("SELECT count(*) FROM assessment WHERE course_id = ?1")?),
            ("assignments".to_string(), count("SELECT count(*) FROM assignment WHERE course_id = ?1")?),
            ("study tasks".to_string(), count("SELECT count(*) FROM study_task WHERE course_id = ?1")?),
            ("revision items".to_string(), count("SELECT count(*) FROM revision_item WHERE course_id = ?1")?),
        ];
        let sessions = count(
            "SELECT count(*) FROM study_session WHERE course_id = ?1
               OR id IN (SELECT session_id FROM session_segment WHERE course_id = ?1)",
        )?;
        Ok(DeletePreview { course_id: id.to_string(), code: course.code.clone(), counts, sessions_kept_uncategorized: sessions })
    })
}

/// Permanently delete a course and all course-scoped records. Logged study time is
/// preserved as uncategorized. Requires the caller to echo the course code.
/// Returns managed file paths (relative) that the caller must remove after commit.
pub fn course_delete_permanently(db: &Db, id: &str, confirm_code: &str) -> AppResult<Vec<String>> {
    let course = course_get(db, id)?;
    if confirm_code.trim() != course.code {
        return Err(AppError::invalid("Type the course code exactly to confirm permanent deletion."));
    }
    db.tx(|tx| {
        let mut st = tx.prepare("SELECT managed_path FROM document_version WHERE course_id = ?1 AND managed_path IS NOT NULL")?;
        let files: Vec<String> = st.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        drop(st);
        // Detach time logs (kept as uncategorized time).
        for sql in [
            "UPDATE study_session SET course_id = NULL, chapter_id = NULL, topic_id = NULL, assignment_id = NULL, task_id = NULL,
                    planned_block_id = NULL WHERE course_id = ?1",
            "UPDATE study_session SET planned_block_id = NULL WHERE planned_block_id IN (SELECT id FROM schedule_block WHERE course_id = ?1)",
            "UPDATE study_session SET task_id = NULL WHERE task_id IN (SELECT id FROM study_task WHERE course_id = ?1)",
            "UPDATE study_session SET chapter_id = NULL WHERE chapter_id IN (SELECT id FROM chapter WHERE course_id = ?1)",
            "UPDATE study_session SET topic_id = NULL WHERE topic_id IN (SELECT id FROM topic WHERE course_id = ?1)",
            "UPDATE study_session SET assignment_id = NULL WHERE assignment_id IN (SELECT id FROM assignment WHERE course_id = ?1)",
            "UPDATE session_segment SET course_id = NULL, chapter_id = NULL, topic_id = NULL, assignment_id = NULL WHERE course_id = ?1",
        ] {
            tx.execute(sql, [id])?;
        }
        // Delete children before parents (no ON DELETE CASCADE by design).
        for sql in [
            "DELETE FROM revision_task_item WHERE task_id IN (SELECT id FROM study_task WHERE course_id = ?1)
                OR revision_item_id IN (SELECT id FROM revision_item WHERE course_id = ?1)",
            "DELETE FROM chunk_fts WHERE course_id = ?1",
            "DELETE FROM message WHERE course_id = ?1",
            "DELETE FROM conversation WHERE course_id = ?1",
            "DELETE FROM cheat_entry WHERE course_id = ?1",
            "DELETE FROM cheat_sheet WHERE course_id = ?1",
            "DELETE FROM revision_item WHERE course_id = ?1",
            "DELETE FROM mastery_history WHERE course_id = ?1",
            "DELETE FROM mastery_record WHERE course_id = ?1",
            "DELETE FROM grade_override WHERE attempt_id IN (SELECT id FROM question_attempt WHERE course_id = ?1)",
            "DELETE FROM evaluation WHERE attempt_id IN (SELECT id FROM question_attempt WHERE course_id = ?1)",
            "DELETE FROM round_item WHERE round_id IN (SELECT id FROM study_round WHERE course_id = ?1)
                OR question_id IN (SELECT id FROM question WHERE course_id = ?1)",
            "UPDATE question_attempt SET parent_attempt_id = NULL WHERE course_id = ?1",
            "DELETE FROM question_attempt WHERE course_id = ?1",
            "DELETE FROM question_state WHERE question_id IN (SELECT id FROM question WHERE course_id = ?1)",
            "DELETE FROM rubric_item WHERE question_id IN (SELECT id FROM question WHERE course_id = ?1)",
            "DELETE FROM question_source WHERE question_id IN (SELECT id FROM question WHERE course_id = ?1)",
            "DELETE FROM question_topic WHERE question_id IN (SELECT id FROM question WHERE course_id = ?1)",
            "DELETE FROM question WHERE course_id = ?1",
            "DELETE FROM study_round WHERE course_id = ?1",
            "DELETE FROM topic_source WHERE topic_id IN (SELECT id FROM topic WHERE course_id = ?1)",
            "DELETE FROM assessment_topic WHERE assessment_id IN (SELECT id FROM assessment WHERE course_id = ?1)",
            "DELETE FROM assessment_chapter WHERE assessment_id IN (SELECT id FROM assessment WHERE course_id = ?1)",
            "DELETE FROM schedule_block WHERE course_id = ?1 OR task_id IN (SELECT id FROM study_task WHERE course_id = ?1)",
            "DELETE FROM task_dependency WHERE task_id IN (SELECT id FROM study_task WHERE course_id = ?1)
                OR prerequisite_id IN (SELECT id FROM study_task WHERE course_id = ?1)",
            "DELETE FROM study_task WHERE course_id = ?1",
            "DELETE FROM assignment_milestone WHERE assignment_id IN (SELECT id FROM assignment WHERE course_id = ?1)",
            "DELETE FROM assignment WHERE course_id = ?1",
            "DELETE FROM assessment WHERE course_id = ?1",
            "DELETE FROM document_chunk WHERE course_id = ?1",
            "DELETE FROM document_chapter WHERE document_id IN (SELECT id FROM document WHERE course_id = ?1)",
            "UPDATE document SET active_version_id = NULL WHERE course_id = ?1",
            "DELETE FROM document_version WHERE course_id = ?1",
            "DELETE FROM document WHERE course_id = ?1",
            "DELETE FROM topic WHERE course_id = ?1",
            "DELETE FROM chapter WHERE course_id = ?1",
            "DELETE FROM course WHERE id = ?1",
        ] {
            tx.execute(sql, [id])?;
        }
        crate::services::planning_revision::bump(tx, "course deleted")?;
        Ok(files)
    })
}

// ---------------------------------------------------------------------------
// Chapters
// ---------------------------------------------------------------------------

pub fn chapter_list(db: &Db, course_id: &str, include_archived: bool) -> AppResult<Vec<Chapter>> {
    db.with(|c| {
        ensure_course_exists(c, course_id)?;
        let mut st = c.prepare(
            "SELECT ch.id, ch.course_id, ch.name, ch.sort_order, ch.reading_state, ch.notes, ch.archived_at,
                    (SELECT count(*) FROM topic t WHERE t.chapter_id = ch.id AND t.archived_at IS NULL),
                    (SELECT count(*) FROM topic t WHERE t.chapter_id = ch.id AND t.archived_at IS NULL
                        AND t.inventory_status = 'confirmed' AND t.scope = 'in_scope'),
                    (SELECT count(*) FROM topic t JOIN mastery_record m ON m.subject_kind='topic' AND m.subject_id=t.id
                        WHERE t.chapter_id = ch.id AND t.archived_at IS NULL AND t.inventory_status = 'confirmed'
                        AND t.scope = 'in_scope' AND m.status <> 'not_tested'),
                    (SELECT count(*) FROM topic t JOIN mastery_record m ON m.subject_kind='topic' AND m.subject_id=t.id
                        WHERE t.chapter_id = ch.id AND t.archived_at IS NULL AND t.inventory_status = 'confirmed'
                        AND t.scope = 'in_scope' AND m.status = 'mastered'),
                    (SELECT group_concat(COALESCE(m.status, 'not_tested')) FROM topic t
                        LEFT JOIN mastery_record m ON m.subject_kind='topic' AND m.subject_id=t.id
                        WHERE t.chapter_id = ch.id AND t.archived_at IS NULL AND t.inventory_status = 'confirmed'
                        AND t.scope = 'in_scope')
             FROM chapter ch WHERE ch.course_id = ?1 AND (?2 OR ch.archived_at IS NULL)
             ORDER BY ch.sort_order, ch.created_at",
        )?;
        let rows = st.query_map(params![course_id, include_archived], |r| {
            let statuses: Option<String> = r.get(11)?;
            Ok(Chapter {
                id: r.get(0)?,
                course_id: r.get(1)?,
                name: r.get(2)?,
                sort_order: r.get(3)?,
                reading_state: r.get(4)?,
                notes: r.get(5)?,
                archived: r.get::<_, Option<i64>>(6)?.is_some(),
                topic_count: r.get(7)?,
                confirmed_topics: r.get(8)?,
                assessed_topics: r.get(9)?,
                mastered_topics: r.get(10)?,
                status_counts: count_statuses(statuses.as_deref()),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

fn count_statuses(s: Option<&str>) -> StatusCounts {
    let mut c = StatusCounts::default();
    for st in s.unwrap_or("").split(',').filter(|x| !x.is_empty()) {
        c.add(st);
    }
    c
}

pub fn chapter_create(db: &Db, clock: &dyn Clock, course_id: &str, name: &str) -> AppResult<String> {
    let name = clean(name, "Chapter name", 200)?;
    let id = new_id();
    db.tx(|tx| {
        ensure_course_exists(tx, course_id)?;
        let next: i64 = tx.query_row("SELECT COALESCE(max(sort_order), -1) + 1 FROM chapter WHERE course_id = ?1", [course_id], |r| r.get(0))?;
        let now = clock.now_ms();
        tx.execute(
            "INSERT INTO chapter(id, course_id, name, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, course_id, name, next, now],
        )?;
        Ok(())
    })?;
    Ok(id)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterPatch {
    pub name: Option<String>,
    pub reading_state: Option<String>,
    pub notes: Option<String>,
}

pub fn chapter_update(db: &Db, clock: &dyn Clock, id: &str, patch: ChapterPatch) -> AppResult<()> {
    let name = patch.name.as_deref().map(|n| clean(n, "Chapter name", 200)).transpose()?;
    if let Some(rs) = &patch.reading_state {
        if !matches!(rs.as_str(), "unread" | "in_progress" | "read") {
            return Err(AppError::invalid("Unknown reading state."));
        }
    }
    db.with(|c| {
        let n = c.execute(
            "UPDATE chapter SET name = COALESCE(?2, name), reading_state = COALESCE(?3, reading_state),
                    notes = COALESCE(?4, notes), updated_at = ?5 WHERE id = ?1",
            params![id, name, patch.reading_state, patch.notes, clock.now_ms()],
        )?;
        if n == 0 {
            return Err(AppError::not_found("Chapter"));
        }
        Ok(())
    })
}

pub fn chapter_reorder(db: &Db, clock: &dyn Clock, course_id: &str, ordered_ids: &[String]) -> AppResult<()> {
    db.tx(|tx| {
        for (i, id) in ordered_ids.iter().enumerate() {
            ensure_chapter_in_course(tx, id, course_id)?;
            tx.execute("UPDATE chapter SET sort_order = ?2, updated_at = ?3 WHERE id = ?1", params![id, i as i64, clock.now_ms()])?;
        }
        Ok(())
    })
}

pub fn chapter_set_archived(db: &Db, clock: &dyn Clock, id: &str, archived: bool) -> AppResult<()> {
    db.tx(|tx| {
        let now = clock.now_ms();
        let n = tx.execute(
            "UPDATE chapter SET archived_at = CASE WHEN ?2 THEN COALESCE(archived_at, ?3) ELSE NULL END, updated_at = ?3 WHERE id = ?1",
            params![id, archived, now],
        )?;
        if n == 0 {
            return Err(AppError::not_found("Chapter"));
        }
        crate::services::planning_revision::bump(tx, "chapter archived")?;
        Ok(())
    })
}

// ---------------------------------------------------------------------------
// Topics (knowledge inventory)
// ---------------------------------------------------------------------------

pub fn topic_list(db: &Db, course_id: &str, chapter_id: Option<&str>) -> AppResult<Vec<Topic>> {
    db.with(|c| {
        ensure_course_exists(c, course_id)?;
        let mut st = c.prepare(
            "SELECT t.id, t.course_id, t.chapter_id, t.title, t.concept_type, t.scope, t.difficulty, t.expected_minutes,
                    t.inventory_status, t.origin, t.notes, t.sort_order, COALESCE(m.status, 'not_tested'), COALESCE(m.ambiguous, 0),
                    (SELECT group_concat(chunk_id) FROM topic_source ts WHERE ts.topic_id = t.id)
             FROM topic t LEFT JOIN mastery_record m ON m.subject_kind = 'topic' AND m.subject_id = t.id
             WHERE t.course_id = ?1 AND t.archived_at IS NULL AND (?2 IS NULL OR t.chapter_id = ?2)
             ORDER BY t.chapter_id, t.sort_order, t.created_at",
        )?;
        let rows = st.query_map(params![course_id, chapter_id], |r| {
            let chunks: Option<String> = r.get(14)?;
            Ok(Topic {
                id: r.get(0)?,
                course_id: r.get(1)?,
                chapter_id: r.get(2)?,
                title: r.get(3)?,
                concept_type: r.get(4)?,
                scope: r.get(5)?,
                difficulty: r.get(6)?,
                expected_minutes: r.get(7)?,
                inventory_status: r.get(8)?,
                origin: r.get(9)?,
                notes: r.get(10)?,
                sort_order: r.get(11)?,
                mastery_status: r.get(12)?,
                mastery_ambiguous: r.get::<_, i64>(13)? != 0,
                source_chunk_ids: chunks.map(|s| s.split(',').map(String::from).collect()).unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

fn validate_topic(input: &TopicInput) -> AppResult<String> {
    let title = clean(&input.title, "Topic title", 300)?;
    if let Some(t) = &input.concept_type {
        if !CONCEPT_TYPES.contains(&t.as_str()) {
            return Err(AppError::invalid("Unknown concept type."));
        }
    }
    if let Some(s) = &input.scope {
        if !matches!(s.as_str(), "in_scope" | "out_of_scope" | "unknown") {
            return Err(AppError::invalid("Unknown scope."));
        }
    }
    if let Some(s) = &input.inventory_status {
        if !matches!(s.as_str(), "proposed" | "confirmed" | "rejected") {
            return Err(AppError::invalid("Unknown inventory status."));
        }
    }
    if let Some(d) = input.difficulty {
        if !(1..=5).contains(&d) {
            return Err(AppError::invalid("Difficulty must be 1–5."));
        }
    }
    if let Some(m) = input.expected_minutes {
        if !(0..=24 * 60).contains(&m) {
            return Err(AppError::invalid("Expected duration is out of range."));
        }
    }
    Ok(title)
}

/// Manually created topics are confirmed immediately (the user is the reviewer).
pub fn topic_create(db: &Db, clock: &dyn Clock, course_id: &str, input: TopicInput, origin: &str) -> AppResult<String> {
    let title = validate_topic(&input)?;
    let id = new_id();
    db.tx(|tx| {
        insert_topic(tx, clock, &id, course_id, &title, &input, origin)?;
        crate::services::planning_revision::bump(tx, "topic inventory changed")?;
        Ok(())
    })?;
    Ok(id)
}

pub fn insert_topic(c: &Connection, clock: &dyn Clock, id: &str, course_id: &str, title: &str, input: &TopicInput, origin: &str) -> AppResult<()> {
    ensure_course_exists(c, course_id)?;
    if let Some(ch) = &input.chapter_id {
        ensure_chapter_in_course(c, ch, course_id)?;
    }
    let status = input.inventory_status.clone().unwrap_or_else(|| if origin == "manual" { "confirmed".into() } else { "proposed".into() });
    let next: i64 = c.query_row(
        "SELECT COALESCE(max(sort_order), -1) + 1 FROM topic WHERE course_id = ?1 AND chapter_id IS ?2",
        params![course_id, input.chapter_id],
        |r| r.get(0),
    )?;
    c.execute(
        "INSERT INTO topic(id, course_id, chapter_id, title, concept_type, scope, difficulty, expected_minutes,
                           inventory_status, origin, notes, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
        params![
            id,
            course_id,
            input.chapter_id,
            title,
            input.concept_type.clone().unwrap_or_else(|| "other".into()),
            input.scope.clone().unwrap_or_else(|| "in_scope".into()),
            input.difficulty,
            input.expected_minutes,
            status,
            origin,
            input.notes.clone().unwrap_or_default(),
            next,
            clock.now_ms()
        ],
    )?;
    Ok(())
}

pub fn topic_update(db: &Db, clock: &dyn Clock, id: &str, input: TopicInput) -> AppResult<()> {
    let title = validate_topic(&input)?;
    db.tx(|tx| {
        let course_id: String = tx
            .query_row("SELECT course_id FROM topic WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| AppError::not_found("Topic"))?;
        if let Some(ch) = &input.chapter_id {
            ensure_chapter_in_course(tx, ch, &course_id)?;
        }
        tx.execute(
            "UPDATE topic SET chapter_id = ?2, title = ?3, concept_type = COALESCE(?4, concept_type), scope = COALESCE(?5, scope),
                    difficulty = ?6, expected_minutes = ?7, notes = COALESCE(?8, notes),
                    inventory_status = COALESCE(?9, inventory_status), updated_at = ?10
             WHERE id = ?1",
            params![
                id,
                input.chapter_id,
                title,
                input.concept_type,
                input.scope,
                input.difficulty,
                input.expected_minutes,
                input.notes,
                input.inventory_status,
                clock.now_ms()
            ],
        )?;
        crate::services::planning_revision::bump(tx, "topic inventory changed")?;
        Ok(())
    })
}

/// Bulk confirm/reject proposals (inventory changes require explicit confirmation, spec §5.3).
pub fn topic_set_status(db: &Db, clock: &dyn Clock, course_id: &str, ids: &[String], status: &str) -> AppResult<()> {
    if !matches!(status, "proposed" | "confirmed" | "rejected") {
        return Err(AppError::invalid("Unknown inventory status."));
    }
    db.tx(|tx| {
        for id in ids {
            ensure_topic_in_course(tx, id, course_id)?;
            tx.execute("UPDATE topic SET inventory_status = ?2, updated_at = ?3 WHERE id = ?1", params![id, status, clock.now_ms()])?;
        }
        crate::services::planning_revision::bump(tx, "topic inventory changed")?;
        Ok(())
    })
}

pub fn topic_archive(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.tx(|tx| {
        let n = tx.execute("UPDATE topic SET archived_at = ?2, updated_at = ?2 WHERE id = ?1 AND archived_at IS NULL", params![id, clock.now_ms()])?;
        if n == 0 {
            return Err(AppError::not_found("Topic"));
        }
        crate::services::planning_revision::bump(tx, "topic inventory changed")?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;

    fn input(code: &str) -> CourseInput {
        CourseInput {
            semester_id: None,
            code: code.into(),
            title: format!("{code} title"),
            professor: None,
            color: None,
            instructions: None,
            target_grade: None,
            study_hour_target_s: None,
            exam_format: None,
            source_policy: None,
        }
    }

    #[test]
    fn same_chapter_label_in_two_courses_stays_distinct() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(0);
        let a = course_create(&db, &clock, input("FIN301")).unwrap();
        let b = course_create(&db, &clock, input("LAW210")).unwrap();
        let ca = chapter_create(&db, &clock, &a.id, "Chapter 12").unwrap();
        let cb = chapter_create(&db, &clock, &b.id, "Chapter 12").unwrap();
        assert_ne!(ca, cb);
        assert_eq!(chapter_list(&db, &a.id, false).unwrap().len(), 1);
        assert_eq!(chapter_list(&db, &b.id, false).unwrap()[0].id, cb);
        // A topic cannot be attached to another course's chapter.
        let err = topic_create(
            &db,
            &clock,
            &a.id,
            TopicInput { chapter_id: Some(cb), title: "X".into(), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: None },
            "manual",
        )
        .unwrap_err();
        assert_eq!(err.code, crate::error::ErrorCode::InvalidInput);
        // Colors are assigned uniquely by default.
        assert_ne!(a.color, b.color);
    }

    #[test]
    fn archive_and_restore_preserve_records() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(0);
        let a = course_create(&db, &clock, input("FIN301")).unwrap();
        chapter_create(&db, &clock, &a.id, "Ch 1").unwrap();
        course_set_archived(&db, &clock, &a.id, true).unwrap();
        assert!(course_list(&db, false, 0).unwrap().is_empty());
        assert_eq!(course_list(&db, true, 0).unwrap().len(), 1);
        let restored = course_set_archived(&db, &clock, &a.id, false).unwrap();
        assert!(restored.archived_at.is_none());
        assert_eq!(chapter_list(&db, &a.id, false).unwrap().len(), 1);
    }

    #[test]
    fn permanent_delete_requires_code_and_keeps_sessions_uncategorized() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(0);
        let a = course_create(&db, &clock, input("FIN301")).unwrap();
        db.with(|c| {
            c.execute(
                "INSERT INTO study_session(id, course_id, state, timezone, started_at, ended_at, duration_s, created_at, updated_at)
                 VALUES ('s1', ?1, 'saved', 'UTC', 0, 3600000, 3600, 0, 0)",
                [&a.id],
            )?;
            Ok(())
        })
        .unwrap();
        assert!(course_delete_permanently(&db, &a.id, "WRONG").is_err());
        let preview = course_delete_preview(&db, &a.id).unwrap();
        assert_eq!(preview.sessions_kept_uncategorized, 1);
        course_delete_permanently(&db, &a.id, "FIN301").unwrap();
        let (n, course): (i64, Option<String>) = db
            .with(|c| Ok(c.query_row("SELECT count(*), max(course_id) FROM study_session", [], |r| Ok((r.get(0)?, r.get(1)?)))?))
            .unwrap();
        assert_eq!(n, 1);
        assert!(course.is_none());
    }

    #[test]
    fn permanent_delete_removes_planning_records_with_milestones() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(0);
        let a = course_create(&db, &clock, input("FIN301")).unwrap();
        db.with(|c| {
            c.execute(
                "INSERT INTO assignment(id, course_id, title, due_at, timezone, created_at, updated_at) VALUES ('as1', ?1, 'Essay', 1, 'UTC', 0, 0)",
                [&a.id],
            )?;
            c.execute(
                "INSERT INTO assignment_milestone(id, assignment_id, title, created_at, updated_at) VALUES ('m1', 'as1', 'Outline', 0, 0)",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        course_delete_permanently(&db, &a.id, "FIN301").unwrap();
        let left: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM assignment_milestone", [], |r| r.get(0))?)).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn coverage_counts_only_confirmed_in_scope_topics() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(0);
        let a = course_create(&db, &clock, input("FIN301")).unwrap();
        let t1 = topic_create(&db, &clock, &a.id, TopicInput { chapter_id: None, title: "A".into(), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: None }, "manual").unwrap();
        topic_create(&db, &clock, &a.id, TopicInput { chapter_id: None, title: "B".into(), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: Some("proposed".into()) }, "ai").unwrap();
        db.with(|c| {
            c.execute(
                "INSERT INTO mastery_record(subject_kind, subject_id, course_id, status, updated_at) VALUES ('topic', ?1, ?2, 'redo', 0)",
                params![t1, a.id],
            )?;
            Ok(())
        })
        .unwrap();
        let s = &course_list(&db, false, 0).unwrap()[0];
        assert_eq!(s.confirmed_topics, 1);
        assert_eq!(s.assessed_topics, 1);
        assert_eq!(s.mastered_topics, 0);
    }

    #[test]
    fn chapter_status_counts_keep_untested_topics_visible() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(0);
        let a = course_create(&db, &clock, input("FIN301")).unwrap();
        let ch = chapter_create(&db, &clock, &a.id, "Ch 1").unwrap();
        let mk = |title: &str| {
            topic_create(&db, &clock, &a.id, TopicInput { chapter_id: Some(ch.clone()), title: title.into(), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: None }, "manual").unwrap()
        };
        let t1 = mk("A");
        mk("B");
        mk("C");
        db.with(|c| {
            c.execute("INSERT INTO mastery_record(subject_kind, subject_id, course_id, status, updated_at) VALUES ('topic', ?1, ?2, 'mastered', 0)", params![t1, a.id])?;
            Ok(())
        })
        .unwrap();
        let chapters = chapter_list(&db, &a.id, false).unwrap();
        assert_eq!(chapters[0].status_counts, StatusCounts { not_tested: 2, mastered: 1, ..Default::default() });
    }
}
