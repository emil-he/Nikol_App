//! Suggested study tasks (Phase 8). Closes the gap where assessments existed but
//! the planner had nothing to schedule.
//!
//! * Deterministic suggestions per upcoming assessment, derived from its scope and
//!   the current state: unread chapters → reading; confirmed in-scope topics that
//!   are not tested / relearn / redo → active recall (one task per chapter, so the
//!   planner isn't flooded). Revision items are handled by `revision_tasks`, and the
//!   final review by `assessments` — both appear as notes, never duplicated here.
//! * AI proposals for assignments via `provider.propose_tasks` (validated, Demo
//!   under the mock provider).
//! * Nothing is created until the user reviews and confirms (spec §4, §10.2).
//!   Confirmation is atomic and idempotent per request id; suggestions that already
//!   exist as tasks are never offered again.
//!
//! Estimates are documented defaults (SCHEDULING_ENGINE.md §12), not predictions.

use crate::domain::ai_contracts::validate_tasks;
use crate::domain::clock::{new_id, Clock};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::providers::ai::{Provider, TaskRequest};
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use crate::services::ai_context::{self, ContextRequest, Purpose};
use crate::services::planning_revision;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Default minutes when a topic has no `expected_minutes` (tunable, documented).
pub const READ_UNREAD_MIN: i64 = 45;
pub const READ_IN_PROGRESS_MIN: i64 = 20;
pub const RECALL_NOT_TESTED_MIN: i64 = 15;
pub const RECALL_RELEARN_MIN: i64 = 20;
pub const RECALL_REDO_MIN: i64 = 12;
const TASK_TYPES: [&str; 9] = ["reading", "active_recall", "review", "practice", "writing", "research", "mock", "final_review", "other"];

pub fn difficulty_factor(d: Option<i64>) -> f64 {
    match d {
        Some(1) => 0.8,
        Some(2) => 0.9,
        Some(4) => 1.2,
        Some(5) => 1.4,
        _ => 1.0,
    }
}

fn round5(min: f64) -> i64 {
    ((min / 5.0).ceil() as i64 * 5).max(5)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// Stable key, e.g. "<assessment>:<chapter>:reading" (AI: "ai:<request>:<n>").
    pub key: String,
    pub course_id: String,
    pub course_code: String,
    pub course_color: String,
    pub assessment_id: Option<String>,
    pub assignment_id: Option<String>,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub title: String,
    pub completion_criteria: String,
    pub task_type: String,
    pub estimate_s: i64,
    /// Why this is suggested ("2 relearn · 1 not tested"), shown to the user.
    pub rationale: String,
    pub prerequisite_key: Option<String>,
    /// "suggested" (deterministic) | "ai"
    pub origin: String,
    pub is_demo: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionSet {
    pub course_id: String,
    pub course_code: String,
    pub course_color: String,
    pub assessment_id: Option<String>,
    pub assignment_id: Option<String>,
    pub title: String,
    pub due_at: i64,
    pub items: Vec<Suggestion>,
    /// Free study time from now until the deadline (windows − protected − busy − already
    /// planned blocks, daily cap). Other unscheduled work also competes for it.
    pub available_before_s: i64,
    /// Context the user should know (final review already scheduled, revision handled automatically, no topics…).
    pub notes: Vec<String>,
}

struct AssessmentRow {
    id: String,
    course_id: String,
    code: String,
    color: String,
    title: String,
    due_at: i64,
    scope_all: bool,
    final_review_minutes: i64,
}

fn upcoming_assessments(c: &Connection, now: i64, course_id: Option<&str>) -> AppResult<Vec<AssessmentRow>> {
    let mut st = c.prepare(
        "SELECT a.id, a.course_id, co.code, co.color, a.title, a.due_at, a.scope_all, a.final_review_minutes
         FROM assessment a JOIN course co ON co.id = a.course_id
         WHERE a.archived_at IS NULL AND co.archived_at IS NULL AND a.status = 'upcoming' AND a.due_at > ?1
           AND (?2 IS NULL OR a.course_id = ?2)
         ORDER BY a.due_at, a.id",
    )?;
    let rows = st.query_map(params![now, course_id], |r| {
        Ok(AssessmentRow {
            id: r.get(0)?,
            course_id: r.get(1)?,
            code: r.get(2)?,
            color: r.get(3)?,
            title: r.get(4)?,
            due_at: r.get(5)?,
            scope_all: r.get::<_, i64>(6)? != 0,
            final_review_minutes: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// A non-cancelled task already covers this (chapter, type) for the assessment (or unlinked).
fn already_tasked(c: &Connection, course: &str, assessment: &str, chapter: Option<&str>, task_type: &str) -> AppResult<bool> {
    let n: i64 = c.query_row(
        "SELECT count(*) FROM study_task WHERE course_id = ?1 AND chapter_id IS ?2 AND task_type = ?3
           AND archived_at IS NULL AND status <> 'cancelled' AND (assessment_id = ?4 OR assessment_id IS NULL)",
        params![course, chapter, task_type, assessment],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

struct ChapterRow {
    id: String,
    number: i64,
    name: String,
    reading_state: String,
}

fn suggest_one(c: &Connection, a: &AssessmentRow, now: i64) -> AppResult<SuggestionSet> {
    // Chapters (numbered by course order) and scope.
    let mut st = c.prepare("SELECT id, name, reading_state FROM chapter WHERE course_id = ?1 AND archived_at IS NULL ORDER BY sort_order, created_at")?;
    let all: Vec<ChapterRow> = st
        .query_map([&a.course_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .enumerate()
        .map(|(i, (id, name, rs))| ChapterRow { id, number: i as i64 + 1, name, reading_state: rs })
        .collect();
    let scoped_chapters: std::collections::BTreeSet<String> = if a.scope_all {
        all.iter().map(|ch| ch.id.clone()).collect()
    } else {
        let mut st = c.prepare(
            "SELECT chapter_id FROM assessment_chapter WHERE assessment_id = ?1
             UNION SELECT t.chapter_id FROM assessment_topic at JOIN topic t ON t.id = at.topic_id WHERE at.assessment_id = ?1 AND t.chapter_id IS NOT NULL",
        )?;
        let set: std::collections::BTreeSet<String> = st.query_map([&a.id], |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?;
        set
    };
    // In-scope confirmed topics with status, grouped by chapter.
    let topic_sql = if a.scope_all {
        "SELECT t.id, t.chapter_id, t.difficulty, t.expected_minutes, COALESCE(m.status,'not_tested')
         FROM topic t LEFT JOIN mastery_record m ON m.subject_kind='topic' AND m.subject_id=t.id
         WHERE t.course_id = ?1 AND t.archived_at IS NULL AND t.inventory_status='confirmed' AND t.scope='in_scope' AND ?2 IS NOT NULL
         ORDER BY t.chapter_id, t.sort_order, t.id"
    } else {
        "SELECT t.id, t.chapter_id, t.difficulty, t.expected_minutes, COALESCE(m.status,'not_tested')
         FROM topic t LEFT JOIN mastery_record m ON m.subject_kind='topic' AND m.subject_id=t.id
         WHERE t.course_id = ?1 AND t.archived_at IS NULL AND t.inventory_status='confirmed' AND t.scope='in_scope'
           AND (t.id IN (SELECT topic_id FROM assessment_topic WHERE assessment_id = ?2)
                OR t.chapter_id IN (SELECT chapter_id FROM assessment_chapter WHERE assessment_id = ?2))
         ORDER BY t.chapter_id, t.sort_order, t.id"
    };
    let mut st = c.prepare(topic_sql)?;
    #[allow(clippy::type_complexity)]
    let topics: Vec<(String, Option<String>, Option<i64>, Option<i64>, String)> =
        st.query_map(params![a.course_id, a.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_, _>>()?;

    let mut items = Vec::new();
    let mut notes = Vec::new();
    for ch in all.iter().filter(|ch| scoped_chapters.contains(&ch.id)) {
        let label = format!("Ch {} {}", ch.number, ch.name);
        let read_key = format!("{}:{}:reading", a.id, ch.id);
        let mut read_suggested = false;
        if ch.reading_state != "read" && !already_tasked(c, &a.course_id, &a.id, Some(&ch.id), "reading")? {
            let minutes = if ch.reading_state == "in_progress" { READ_IN_PROGRESS_MIN } else { READ_UNREAD_MIN };
            items.push(Suggestion {
                key: read_key.clone(),
                course_id: a.course_id.clone(),
                course_code: a.code.clone(),
                course_color: a.color.clone(),
                assessment_id: Some(a.id.clone()),
                assignment_id: None,
                chapter_id: Some(ch.id.clone()),
                topic_id: None,
                title: format!("{label} — read"),
                completion_criteria: "Read the chapter and mark it Read in Chapters & Materials.".into(),
                task_type: "reading".into(),
                estimate_s: minutes * 60,
                rationale: if ch.reading_state == "in_progress" { "Reading in progress".into() } else { "Not read yet".into() },
                prerequisite_key: None,
                origin: "suggested".into(),
                is_demo: false,
            });
            read_suggested = true;
        }
        let weak: Vec<_> = topics.iter().filter(|t| t.1.as_deref() == Some(ch.id.as_str()) && matches!(t.4.as_str(), "not_tested" | "relearn" | "redo")).collect();
        if weak.is_empty() || already_tasked(c, &a.course_id, &a.id, Some(&ch.id), "active_recall")? {
            continue;
        }
        let (mut relearn, mut redo, mut untested) = (0, 0, 0);
        let mut minutes = 0.0;
        for t in &weak {
            let base = match t.4.as_str() {
                "relearn" => {
                    relearn += 1;
                    RECALL_RELEARN_MIN
                }
                "redo" => {
                    redo += 1;
                    RECALL_REDO_MIN
                }
                _ => {
                    untested += 1;
                    RECALL_NOT_TESTED_MIN
                }
            };
            minutes += t.3.filter(|m| *m > 0).unwrap_or(base) as f64 * difficulty_factor(t.2);
        }
        let parts: Vec<String> = [(relearn, "relearn"), (redo, "redo"), (untested, "not tested")]
            .iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, l)| format!("{n} {l}"))
            .collect();
        let round: Option<String> = c
            .query_row(
                "SELECT title FROM study_round WHERE course_id = ?1 AND chapter_id = ?2 AND archived_at IS NULL AND status <> 'complete'
                 ORDER BY sequence_no, created_at LIMIT 1",
                params![a.course_id, ch.id],
                |r| r.get(0),
            )
            .optional()?;
        let title = match round {
            Some(r) => format!("{label} · {r}"),
            None => format!("{label} — active recall ({} topic{})", weak.len(), if weak.len() == 1 { "" } else { "s" }),
        };
        items.push(Suggestion {
            key: format!("{}:{}:active_recall", a.id, ch.id),
            course_id: a.course_id.clone(),
            course_code: a.code.clone(),
            course_color: a.color.clone(),
            assessment_id: Some(a.id.clone()),
            assignment_id: None,
            chapter_id: Some(ch.id.clone()),
            topic_id: None,
            title,
            completion_criteria: "Answer practice questions on every listed topic without hints.".into(),
            task_type: "active_recall".into(),
            estimate_s: round5(minutes) * 60,
            rationale: parts.join(" · "),
            prerequisite_key: read_suggested.then_some(read_key),
            origin: "suggested".into(),
            is_demo: false,
        });
    }
    if scoped_chapters.is_empty() {
        notes.push("This assessment has no chapters in scope yet. Add chapters (or set the scope) to get suggestions.".into());
    } else if topics.is_empty() {
        notes.push("No confirmed topics in scope yet — confirm the topic inventory to get practice suggestions.".into());
    }
    if a.final_review_minutes > 0 {
        notes.push(format!("A {}-minute final review is already scheduled automatically.", a.final_review_minutes));
    }
    notes.push("Due revision items are added to the plan automatically as review tasks.".into());
    Ok(SuggestionSet {
        course_id: a.course_id.clone(),
        course_code: a.code.clone(),
        course_color: a.color.clone(),
        assessment_id: Some(a.id.clone()),
        assignment_id: None,
        title: a.title.clone(),
        due_at: a.due_at,
        items,
        available_before_s: crate::services::dashboard::free_study_s(c, now, a.due_at)?,
        notes,
    })
}

/// Suggestions for every upcoming assessment (optionally one course). Sets with nothing to add are omitted.
pub fn suggest_all(db: &Db, now: i64, course_id: Option<&str>) -> AppResult<Vec<SuggestionSet>> {
    db.with(|c| {
        let mut out = Vec::new();
        for a in upcoming_assessments(c, now, course_id)? {
            let s = suggest_one(c, &a, now)?;
            if !s.items.is_empty() {
                out.push(s);
            }
        }
        Ok(out)
    })
}

pub fn suggest_for_assessment(db: &Db, now: i64, assessment_id: &str) -> AppResult<SuggestionSet> {
    db.with(|c| {
        let a = upcoming_assessments(c, now, None)?
            .into_iter()
            .find(|a| a.id == assessment_id)
            .ok_or_else(|| AppError::invalid("Suggestions are available for upcoming assessments only."))?;
        suggest_one(c, &a, now)
    })
}

/// Number of suggested tasks across all upcoming assessments.
pub fn count_all(c: &Connection, now: i64) -> AppResult<i64> {
    let mut n = 0;
    for a in upcoming_assessments(c, now, None)? {
        n += suggest_one(c, &a, now)?.items.len() as i64;
    }
    Ok(n)
}

// ---------------------------------------------------------------------------
// AI proposals for assignments
// ---------------------------------------------------------------------------

pub async fn propose_for_assignment(db: &Db, provider: Provider, now: i64, assignment_id: &str, request_id: &str, cancel: &CancelFlag) -> AppResult<SuggestionSet> {
    #[allow(clippy::type_complexity)]
    let (course_id, code, color, title, instructions, rubric, due_at, tz): (String, String, String, String, String, String, i64, String) = db.with(|c| {
        c.query_row(
            "SELECT g.course_id, co.code, co.color, g.title, g.instructions, g.rubric, g.due_at, s.timezone
             FROM assignment g JOIN course co ON co.id = g.course_id, settings s
             WHERE g.id = ?1 AND g.archived_at IS NULL AND s.id = 1",
            [assignment_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::not_found("Assignment"))
    })?;
    let mut req = ContextRequest::new(&course_id, Purpose::Tasks);
    req.query = Some(&title);
    req.max_evidence = 4;
    req.char_budget = 6_000;
    let (ctx, _) = ai_context::build(db, &req)?;
    let tzp = crate::domain::time::parse_tz(&tz).unwrap_or(chrono_tz::UTC);
    let due_description = {
        use chrono::TimeZone;
        let dt = chrono::Utc.timestamp_millis_opt(due_at).single().unwrap_or_default().with_timezone(&tzp);
        let days = ((due_at - now) as f64 / 86_400_000.0).floor() as i64;
        format!("Due {} ({} day{} from now)", dt.format("%a %-d %b %Y %H:%M"), days.max(0), if days == 1 { "" } else { "s" })
    };
    let out = provider
        .propose_tasks(&TaskRequest { request_id: request_id.into(), context: ctx, title: title.clone(), instructions, rubric, due_description }, cancel)
        .await?;
    if let Err(issues) = validate_tasks(&out.value) {
        let details: Vec<String> = issues.iter().map(|i| format!("{}: {}", i.field, i.problem)).collect();
        return Err(AppError::new(ErrorCode::ProviderError, "The proposed tasks didn't pass validation. Try again.").with_details(serde_json::json!({ "issues": details })));
    }
    let existing: Vec<String> = db.with(|c| {
        let mut st = c.prepare("SELECT lower(trim(title)) FROM study_task WHERE assignment_id = ?1 AND archived_at IS NULL AND status <> 'cancelled'")?;
        let v = st.query_map([assignment_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    })?;
    let items = out
        .value
        .tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| !existing.contains(&t.title.trim().to_lowercase()))
        .map(|(i, t)| Suggestion {
            key: format!("ai:{request_id}:{i}"),
            course_id: course_id.clone(),
            course_code: code.clone(),
            course_color: color.clone(),
            assessment_id: None,
            assignment_id: Some(assignment_id.to_string()),
            chapter_id: None,
            topic_id: None,
            title: t.title.trim().to_string(),
            completion_criteria: t.completion_criteria.trim().to_string(),
            task_type: t.task_type.clone(),
            estimate_s: t.estimate_minutes * 60,
            rationale: String::new(),
            prerequisite_key: None,
            origin: "ai".into(),
            is_demo: out.meta.is_demo,
        })
        .collect();
    Ok(SuggestionSet {
        course_id,
        course_code: code,
        course_color: color,
        assessment_id: None,
        assignment_id: Some(assignment_id.to_string()),
        title,
        due_at,
        items,
        available_before_s: db.with(|c| crate::services::dashboard::free_study_s(c, now, due_at))?,
        notes: vec![],
    })
}

// ---------------------------------------------------------------------------
// Confirmation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmItem {
    pub key: String,
    pub course_id: String,
    pub assessment_id: Option<String>,
    pub assignment_id: Option<String>,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub title: String,
    pub completion_criteria: String,
    pub task_type: String,
    pub estimate_s: i64,
    pub prerequisite_key: Option<String>,
    pub origin: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmResult {
    pub created_task_ids: Vec<String>,
    pub skipped: Vec<String>,
}

fn link_in_course(c: &Connection, table: &str, id: &str, course: &str) -> AppResult<()> {
    let owner: Option<String> = c.query_row(&format!("SELECT course_id FROM {table} WHERE id = ?1"), [id], |r| r.get(0)).optional()?;
    match owner {
        Some(o) if o == course => Ok(()),
        Some(_) => Err(AppError::invalid("A suggested task links to a different course.")),
        None => Err(AppError::not_found("Linked record")),
    }
}

/// Create the reviewed suggestions as tasks, atomically. Idempotent per `request_id`.
pub fn confirm(db: &Db, clock: &dyn Clock, request_id: &str, items: &[ConfirmItem]) -> AppResult<ConfirmResult> {
    if items.is_empty() {
        return Err(AppError::invalid("Choose at least one task to add."));
    }
    let now = clock.now_ms();
    db.tx(|tx| {
        if let Some(prev) = tx
            .query_row("SELECT result_ref FROM request_journal WHERE request_id = ?1 AND state = 'completed'", [request_id], |r| r.get::<_, Option<String>>(0))
            .optional()?
            .flatten()
        {
            let ids: Vec<String> = serde_json::from_str(&prev).unwrap_or_default();
            return Ok(ConfirmResult { created_task_ids: ids, skipped: vec![] });
        }
        let mut key_to_id = std::collections::HashMap::new();
        let mut created = Vec::new();
        let mut skipped = Vec::new();
        for it in items {
            let title = it.title.trim();
            if title.is_empty() || title.chars().count() > 200 {
                return Err(AppError::invalid("Task titles must be 1–200 characters."));
            }
            if !(5 * 60..=24 * 3600).contains(&it.estimate_s) {
                return Err(AppError::invalid("Estimates must be between 5 minutes and 24 hours."));
            }
            if !TASK_TYPES.contains(&it.task_type.as_str()) {
                return Err(AppError::invalid("Unknown task type."));
            }
            let origin = match it.origin.as_str() {
                "ai" => "ai",
                _ => "system",
            };
            crate::services::courses::ensure_course_exists(tx, &it.course_id)?;
            if let Some(ch) = &it.chapter_id {
                crate::services::courses::ensure_chapter_in_course(tx, ch, &it.course_id)?;
            }
            if let Some(t) = &it.topic_id {
                crate::services::courses::ensure_topic_in_course(tx, t, &it.course_id)?;
            }
            if let Some(a) = &it.assessment_id {
                link_in_course(tx, "assessment", a, &it.course_id)?;
                if origin == "system" && already_tasked(tx, &it.course_id, a, it.chapter_id.as_deref(), &it.task_type)? {
                    skipped.push(title.to_string());
                    continue;
                }
            }
            if let Some(g) = &it.assignment_id {
                link_in_course(tx, "assignment", g, &it.course_id)?;
            }
            let id = new_id();
            tx.execute(
                "INSERT INTO study_task(id, course_id, chapter_id, topic_id, assignment_id, assessment_id, title, completion_criteria, task_type,
                                        estimate_s, remaining_s, splittable, status, origin, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10,1,'ready',?11,?12,?12)",
                params![id, it.course_id, it.chapter_id, it.topic_id, it.assignment_id, it.assessment_id, title, it.completion_criteria.trim(), it.task_type, it.estimate_s, origin, now],
            )?;
            key_to_id.insert(it.key.clone(), (id.clone(), it.course_id.clone()));
            created.push(id);
        }
        for it in items {
            if let (Some((id, course)), Some(pk)) = (key_to_id.get(&it.key), &it.prerequisite_key) {
                if let Some((pid, pcourse)) = key_to_id.get(pk) {
                    if pcourse == course && pid != id {
                        tx.execute("INSERT OR IGNORE INTO task_dependency(task_id, prerequisite_id) VALUES (?1, ?2)", params![id, pid])?;
                    }
                }
            }
        }
        tx.execute(
            "INSERT INTO request_journal(request_id, operation, state, result_ref, created_at, completed_at) VALUES (?1, 'suggestions_confirm', 'completed', ?2, ?3, ?3)",
            params![request_id, serde_json::to_string(&created)?, now],
        )?;
        if !created.is_empty() {
            planning_revision::bump(tx, &format!("{} suggested task{} added", created.len(), if created.len() == 1 { "" } else { "s" }))?;
        }
        Ok(ConfirmResult { created_task_ids: created, skipped })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::services::{courses, settings};

    const NOW: i64 = 1_796_000_000_000;

    fn setup() -> (Db, FixedClock, String, Vec<String>) {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(NOW);
        settings::ensure(&db, &clock, "UTC").unwrap();
        let course = courses::course_create(
            &db,
            &clock,
            courses::CourseInput { semester_id: None, code: "FIN301".into(), title: "Finance".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap();
        let chs: Vec<String> = ["Intro", "Bonds", "Stocks"].iter().map(|n| courses::chapter_create(&db, &clock, &course.id, n).unwrap()).collect();
        (db, clock, course.id, chs)
    }

    fn topic(db: &Db, clock: &FixedClock, course: &str, ch: &str, title: &str, difficulty: Option<i64>) -> String {
        courses::topic_create(
            db,
            clock,
            course,
            courses::TopicInput { chapter_id: Some(ch.into()), title: title.into(), concept_type: None, scope: None, difficulty, expected_minutes: None, notes: None, inventory_status: None },
            "manual",
        )
        .unwrap()
    }

    fn assessment(db: &Db, course: &str, scope_chapters: &[&str]) -> String {
        db.with(|c| {
            c.execute(
                "INSERT INTO assessment(id, course_id, title, due_at, timezone, scope_all, final_review_minutes, created_at, updated_at)
                 VALUES ('a1', ?1, 'Midterm', ?2, 'UTC', ?3, 60, 0, 0)",
                params![course, NOW + 9 * 86_400_000, scope_chapters.is_empty() as i64],
            )?;
            for ch in scope_chapters {
                c.execute("INSERT INTO assessment_chapter(assessment_id, chapter_id) VALUES ('a1', ?1)", [ch])?;
            }
            Ok(())
        })
        .unwrap();
        "a1".into()
    }

    #[test]
    fn suggests_reading_and_recall_within_scope_with_specific_titles() {
        let (db, clock, course, chs) = setup();
        topic(&db, &clock, &course, &chs[1], "Yield", Some(4));
        let t2 = topic(&db, &clock, &course, &chs[1], "Duration", None);
        topic(&db, &clock, &course, &chs[2], "Dividend model", None);
        db.with(|c| Ok(c.execute("INSERT INTO mastery_record(subject_kind, subject_id, course_id, status, updated_at) VALUES ('topic', ?1, ?2, 'mastered', 0)", params![t2, course])?)).unwrap();
        courses::chapter_update(&db, &clock, &chs[0], courses::ChapterPatch { name: None, reading_state: Some("read".into()), notes: None }).unwrap();
        let a = assessment(&db, &course, &[&chs[0], &chs[1]]); // Stocks out of scope
        let set = suggest_for_assessment(&db, NOW, &a).unwrap();
        let titles: Vec<&str> = set.items.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, vec!["Ch 2 Bonds — read", "Ch 2 Bonds — active recall (1 topic)"]);
        let recall = &set.items[1];
        assert_eq!(recall.estimate_s, 20 * 60, "15 min × difficulty 1.2 = 18 → rounded up to 20");
        assert_eq!(recall.rationale, "1 not tested");
        assert_eq!(recall.prerequisite_key.as_deref(), Some(set.items[0].key.as_str()));
        assert!(set.notes.iter().any(|n| n.contains("final review")));
    }

    #[test]
    fn confirm_creates_tasks_once_and_they_are_never_resuggested() {
        let (db, clock, course, chs) = setup();
        topic(&db, &clock, &course, &chs[0], "NPV", None);
        let a = assessment(&db, &course, &[]);
        let set = suggest_for_assessment(&db, NOW, &a).unwrap();
        let n = set.items.len();
        assert!(n >= 4, "3 unread chapters + recall for chapter 1");
        let items: Vec<ConfirmItem> = set
            .items
            .iter()
            .map(|s| ConfirmItem {
                key: s.key.clone(),
                course_id: s.course_id.clone(),
                assessment_id: s.assessment_id.clone(),
                assignment_id: None,
                chapter_id: s.chapter_id.clone(),
                topic_id: None,
                title: s.title.clone(),
                completion_criteria: s.completion_criteria.clone(),
                task_type: s.task_type.clone(),
                estimate_s: s.estimate_s,
                prerequisite_key: s.prerequisite_key.clone(),
                origin: "suggested".into(),
            })
            .collect();
        let r1 = confirm(&db, &clock, "req-1", &items).unwrap();
        assert_eq!(r1.created_task_ids.len(), n);
        // Double click / retry with the same request id: no duplicates.
        let r2 = confirm(&db, &clock, "req-1", &items).unwrap();
        assert_eq!(r2.created_task_ids, r1.created_task_ids);
        // A different request also creates nothing (already tasked).
        let r3 = confirm(&db, &clock, "req-2", &items).unwrap();
        assert!(r3.created_task_ids.is_empty());
        assert_eq!(r3.skipped.len(), n);
        assert!(suggest_for_assessment(&db, NOW, &a).unwrap().items.is_empty());
        let deps: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM task_dependency", [], |r| r.get(0))?)).unwrap();
        assert_eq!(deps, 1, "recall depends on reading the same chapter");
        // Archiving the assessment cancels its suggested (system) tasks.
        crate::services::assessments::archive(&db, &clock, &a).unwrap();
        let open: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM study_task WHERE status <> 'cancelled' AND origin = 'system'", [], |r| r.get(0))?)).unwrap();
        assert_eq!(open, 0);
    }

    #[test]
    fn confirm_rejects_cross_course_links() {
        let (db, clock, course, _) = setup();
        let other = courses::course_create(
            &db,
            &clock,
            courses::CourseInput { semester_id: None, code: "LAW210".into(), title: "Law".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap();
        let foreign_ch = courses::chapter_create(&db, &clock, &other.id, "Offer").unwrap();
        let item = ConfirmItem {
            key: "k".into(),
            course_id: course,
            assessment_id: None,
            assignment_id: None,
            chapter_id: Some(foreign_ch),
            topic_id: None,
            title: "x".into(),
            completion_criteria: String::new(),
            task_type: "reading".into(),
            estimate_s: 1800,
            prerequisite_key: None,
            origin: "suggested".into(),
        };
        assert!(confirm(&db, &clock, "r", &[item]).is_err());
    }
}
