//! Revision queue (spec §8, §17).
//!
//! * Manual flags ("Mark for revision") are per question, independent of mastery,
//!   and survive mastery promotion until the student resolves them (T09).
//! * Automatic items are created from graded attempts, deduplicated by
//!   (topic, reason) — or by (question, reason) for questions without topics —
//!   and superseded automatically when a newer result changes the reason.
//! * History is never deleted: items are resolved, not removed.

use crate::domain::clock::{new_id, Clock};
use crate::domain::mastery::{self, ReviewReason, Status};
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use crate::services::mastery as mastery_svc;
use crate::services::time_analytics::csv_cell;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Rough effort per open item, used for the backlog estimate (not a schedule).
pub const MINUTES_PER_ITEM: i64 = 10;

/// Next upcoming assessment of the course (for clamping review dates).
pub fn next_assessment(c: &Connection, course_id: &str, now_ms: i64) -> AppResult<Option<i64>> {
    Ok(c.query_row(
        "SELECT min(due_at) FROM assessment WHERE course_id = ?1 AND archived_at IS NULL AND status = 'upcoming' AND due_at > ?2",
        params![course_id, now_ms],
        |r| r.get::<_, Option<i64>>(0),
    )?)
}

/// Apply the automatic revision rule for one subject after a graded attempt.
/// Returns true if the open queue changed.
pub fn apply_auto(
    c: &Connection,
    clock: &dyn Clock,
    course_id: &str,
    topic_id: Option<&str>,
    question_id: Option<&str>,
    status: Status,
    assisted: bool,
) -> AppResult<bool> {
    let now = clock.now_ms();
    let next = mastery::next_review(status, assisted, now, next_assessment(c, course_id, now)?);
    let (subject_col, subject_id) = match (topic_id, question_id) {
        (Some(t), _) => ("topic_id", t),
        (None, Some(q)) => ("question_id", q),
        _ => return Ok(false),
    };
    let topic_scope = if subject_col == "topic_id" { "AND question_id IS NULL" } else { "AND topic_id IS NULL" };
    let mut changed = false;
    // Supersede open automatic items for this subject with a different reason.
    let keep = next.map(|(r, _)| r.as_str()).unwrap_or("");
    changed |= c.execute(
        &format!(
            "UPDATE revision_item SET state = 'resolved', resolved_at = ?2, updated_at = ?2,
                    note = CASE WHEN note = '' THEN 'Superseded by a newer result.' ELSE note END
             WHERE origin = 'automatic' AND state <> 'resolved' AND {subject_col} = ?1 {topic_scope} AND reason <> ?3"
        ),
        params![subject_id, now, keep],
    )? > 0;
    if let Some((reason, due)) = next {
        let existing: Option<String> = c
            .query_row(
                &format!("SELECT id FROM revision_item WHERE origin = 'automatic' AND state <> 'resolved' AND {subject_col} = ?1 {topic_scope} AND reason = ?2"),
                params![subject_id, reason.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        let priority = match reason {
            ReviewReason::Incorrect => 1,
            ReviewReason::Partial | ReviewReason::Guided => 2,
            ReviewReason::ScheduledReview => 3,
        };
        match existing {
            Some(id) => {
                c.execute("UPDATE revision_item SET due_at = ?2, priority = ?3, state = 'open', snoozed_until = NULL, updated_at = ?4 WHERE id = ?1", params![id, due, priority, now])?;
            }
            None => {
                c.execute(
                    "INSERT INTO revision_item(id, course_id, question_id, topic_id, origin, reason, priority, due_at, state, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 'automatic', ?5, ?6, ?7, 'open', ?8, ?8)",
                    params![new_id(), course_id, if subject_col == "question_id" { Some(subject_id) } else { None }, topic_id, reason.as_str(), priority, due, now],
                )?;
            }
        }
        changed = true;
    }
    Ok(changed)
}

/// Toggle the manual "Mark for revision" flag on a question. Returns the new flag state.
pub fn set_flag(db: &Db, clock: &dyn Clock, question_id: &str, flagged: bool, note: Option<String>) -> AppResult<bool> {
    db.tx(|tx| {
        let course_id: String = tx
            .query_row("SELECT course_id FROM question WHERE id = ?1", [question_id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| AppError::not_found("Question"))?;
        let now = clock.now_ms();
        let open: Option<String> = tx
            .query_row("SELECT id FROM revision_item WHERE origin = 'manual' AND state <> 'resolved' AND question_id = ?1", [question_id], |r| r.get(0))
            .optional()?;
        match (flagged, open) {
            (true, None) => {
                let topic: Option<String> = tx.query_row("SELECT topic_id FROM question_topic WHERE question_id = ?1 ORDER BY topic_id LIMIT 1", [question_id], |r| r.get(0)).optional()?;
                tx.execute(
                    "INSERT INTO revision_item(id, course_id, question_id, topic_id, origin, reason, priority, due_at, state, note, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 'manual', 'flagged', 2, NULL, 'open', ?5, ?6, ?6)",
                    params![new_id(), course_id, question_id, topic, note.unwrap_or_default(), now],
                )?;
            }
            (false, Some(id)) => {
                tx.execute("UPDATE revision_item SET state = 'resolved', resolved_at = ?2, updated_at = ?2 WHERE id = ?1", params![id, now])?;
            }
            _ => {}
        }
        crate::services::planning_revision::bump(tx, "revision flags changed")?;
        Ok(flagged)
    })
}

pub fn is_flagged(c: &Connection, question_id: &str) -> AppResult<bool> {
    Ok(c
        .query_row("SELECT 1 FROM revision_item WHERE origin = 'manual' AND state <> 'resolved' AND question_id = ?1", [question_id], |r| r.get::<_, i64>(0))
        .optional()?
        .is_some())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemUpdate {
    /// "resolve" | "reopen" | "snooze"
    pub action: String,
    pub snooze_until: Option<i64>,
    pub priority: Option<i64>,
    pub note: Option<String>,
}

pub fn update_item(db: &Db, clock: &dyn Clock, id: &str, u: ItemUpdate) -> AppResult<()> {
    let now = clock.now_ms();
    if let Some(p) = u.priority {
        if !(1..=3).contains(&p) {
            return Err(AppError::invalid("Priority must be 1–3."));
        }
    }
    db.tx(|tx| {
        let exists: Option<String> = tx.query_row("SELECT state FROM revision_item WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if exists.is_none() {
            return Err(AppError::not_found("Revision item"));
        }
        match u.action.as_str() {
            "resolve" => {
                tx.execute("UPDATE revision_item SET state = 'resolved', resolved_at = ?2, snoozed_until = NULL, updated_at = ?2 WHERE id = ?1", params![id, now])?;
            }
            "reopen" => {
                tx.execute("UPDATE revision_item SET state = 'open', resolved_at = NULL, snoozed_until = NULL, updated_at = ?2 WHERE id = ?1", params![id, now])?;
            }
            "snooze" => {
                let until = u.snooze_until.ok_or_else(|| AppError::invalid("Choose when to bring it back."))?;
                if until <= now {
                    return Err(AppError::invalid("Snooze until a time in the future."));
                }
                tx.execute("UPDATE revision_item SET state = 'snoozed', snoozed_until = ?2, updated_at = ?3 WHERE id = ?1", params![id, until, now])?;
            }
            "update" => {}
            _ => return Err(AppError::invalid("Unknown action.")),
        }
        if let Some(p) = u.priority {
            tx.execute("UPDATE revision_item SET priority = ?2, updated_at = ?3 WHERE id = ?1", params![id, p, now])?;
        }
        if let Some(n) = &u.note {
            tx.execute("UPDATE revision_item SET note = ?2, updated_at = ?3 WHERE id = ?1", params![id, n.trim(), now])?;
        }
        crate::services::planning_revision::bump(tx, "revision queue changed")?;
        Ok(())
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workload {
    pub open_items: i64,
    /// Dated items due at or before now.
    pub due_now: i64,
    /// Open items without a due date (e.g. manual flags).
    pub undated: i64,
    pub overdue: i64,
    pub due_next_7_days: i64,
    pub estimated_minutes: i64,
    pub minutes_per_item: i64,
}

/// Revision backlog for planning (Phase 8 turns this into scheduled work).
pub fn workload(db: &Db, course_id: Option<&str>, now_ms: i64) -> AppResult<Workload> {
    db.with(|c| {
        let base = "FROM revision_item r JOIN course co ON co.id = r.course_id
                    WHERE co.archived_at IS NULL AND (?1 IS NULL OR r.course_id = ?1)
                      AND (r.state = 'open' OR (r.state = 'snoozed' AND r.snoozed_until <= ?2))";
        let q = |extra: &str| -> AppResult<i64> { Ok(c.query_row(&format!("SELECT count(*) {base} {extra}"), params![course_id, now_ms], |r| r.get(0))?) };
        let open_items = q("")?;
        let due_now = q("AND r.due_at IS NOT NULL AND r.due_at <= ?2")?;
        let undated = q("AND r.due_at IS NULL")?;
        let overdue = q("AND r.due_at IS NOT NULL AND r.due_at < ?2 - 86400000")?;
        let due_next_7_days = q("AND r.due_at IS NOT NULL AND r.due_at <= ?2 + 7 * 86400000")?;
        Ok(Workload { open_items, due_now, undated, overdue, due_next_7_days, estimated_minutes: open_items * MINUTES_PER_ITEM, minutes_per_item: MINUTES_PER_ITEM })
    })
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RevisionFilter {
    pub course_id: Option<String>,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub round_id: Option<String>,
    /// Mastery status of the subject.
    pub status: Option<String>,
    /// Only items due at or before this instant.
    pub due_before: Option<i64>,
    pub manual_only: bool,
    pub include_resolved: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionRow {
    pub id: String,
    pub course_id: String,
    pub course_code: String,
    pub course_color: String,
    pub question_id: Option<String>,
    pub question_text: Option<String>,
    pub topic_id: Option<String>,
    pub topic_title: Option<String>,
    pub chapter_id: Option<String>,
    pub chapter_name: Option<String>,
    pub origin: String,
    pub reason: String,
    pub priority: i64,
    pub due_at: Option<i64>,
    pub state: String,
    pub snoozed_until: Option<i64>,
    pub note: String,
    pub status: String,
    pub ambiguous: bool,
    pub first_independent: Option<f64>,
    pub latest_independent: Option<f64>,
    /// Independent score ratios in chronological order (most recent 12).
    pub trend: Vec<f64>,
    pub attempts: i64,
    pub created_at: i64,
}

pub fn list(db: &Db, f: &RevisionFilter) -> AppResult<Vec<RevisionRow>> {
    db.with(|c| {
        let tz = mastery_svc::timezone(c);
        let mut st = c.prepare(
            "SELECT r.id, r.course_id, co.code, co.color, r.question_id, q.text, r.topic_id, t.title,
                    COALESCE(t.chapter_id, (SELECT rd.chapter_id FROM study_round rd WHERE rd.id = q.round_id)),
                    r.origin, r.reason, r.priority, r.due_at, r.state, r.snoozed_until, r.note, r.created_at, q.round_id
             FROM revision_item r JOIN course co ON co.id = r.course_id
             LEFT JOIN question q ON q.id = r.question_id
             LEFT JOIN topic t ON t.id = r.topic_id
             WHERE co.archived_at IS NULL
               AND (?1 IS NULL OR r.course_id = ?1)
               AND (?2 OR r.state <> 'resolved')
               AND (?3 = 0 OR r.origin = 'manual')
               AND (?4 IS NULL OR r.topic_id = ?4)
               AND (?5 IS NULL OR (r.due_at IS NOT NULL AND r.due_at <= ?5))
             ORDER BY r.state = 'resolved', COALESCE(r.due_at, 0), r.priority, r.created_at",
        )?;
        let raw: Vec<(String, String, String, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, String, String, i64, Option<i64>, String, Option<i64>, String, i64, Option<String>)> = st
            .query_map(params![f.course_id, f.include_resolved, f.manual_only as i64, f.topic_id, f.due_before], |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?,
                    r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?, r.get(16)?, r.get(17)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        let mut out = Vec::new();
        for (id, course_id, code, color, qid, qtext, tid, ttitle, chapter_id, origin, reason, priority, due_at, state, snoozed, note, created, round_id) in raw {
            if f.chapter_id.is_some() && chapter_id != f.chapter_id {
                continue;
            }
            if f.round_id.is_some() {
                let in_round = match &qid {
                    Some(q) => c.query_row("SELECT 1 FROM round_item WHERE round_id = ?1 AND question_id = ?2", params![f.round_id, q], |r| r.get::<_, i64>(0)).optional()?.is_some()
                        || round_id == f.round_id,
                    None => false,
                };
                if !in_round {
                    continue;
                }
            }
            let (kind, subject) = match (&tid, &qid) {
                (Some(t), _) if origin == "automatic" || qid.is_none() => ("topic", t.clone()),
                (_, Some(q)) => ("question", q.clone()),
                (Some(t), None) => ("topic", t.clone()),
                (None, None) => continue,
            };
            let rec: Option<(String, i64)> = c
                .query_row("SELECT status, ambiguous FROM mastery_record WHERE subject_kind = ?1 AND subject_id = ?2", params![kind, subject], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            let status = rec.as_ref().map(|r| r.0.clone()).unwrap_or_else(|| "not_tested".into());
            if let Some(s) = &f.status {
                if &status != s {
                    continue;
                }
            }
            let evidence = if kind == "topic" { mastery_svc::topic_evidence(c, tz, &subject)?.0 } else { mastery_svc::question_evidence(c, tz, &subject)? };
            let ind: Vec<f64> = evidence.iter().filter(|p| p.independent).map(|p| p.ratio).collect();
            let trend: Vec<f64> = ind.iter().rev().take(12).rev().copied().collect();
            let chapter_name: Option<String> = match &chapter_id {
                Some(ch) => c.query_row("SELECT name FROM chapter WHERE id = ?1", [ch], |r| r.get(0)).optional()?,
                None => None,
            };
            out.push(RevisionRow {
                id,
                course_id,
                course_code: code,
                course_color: color,
                question_id: qid,
                question_text: qtext.map(|t| if t.chars().count() > 160 { t.chars().take(160).collect::<String>() + "…" } else { t }),
                topic_id: tid,
                topic_title: ttitle,
                chapter_id,
                chapter_name,
                origin,
                reason,
                priority,
                due_at,
                state,
                snoozed_until: snoozed,
                note,
                status,
                ambiguous: rec.map(|r| r.1 != 0).unwrap_or(false),
                first_independent: ind.first().copied(),
                latest_independent: ind.last().copied(),
                trend,
                attempts: evidence.len() as i64,
                created_at: created,
            });
        }
        Ok(out)
    })
}

/// Revision tracker CSV (spec §8, §17) with formula-injection escaping.
pub fn export_csv(db: &Db, f: &RevisionFilter, tz_name: &str) -> AppResult<(String, i64)> {
    let rows = list(db, f)?;
    let tz = crate::domain::time::parse_tz(tz_name).unwrap_or(chrono_tz::UTC);
    let fmt = |ms: Option<i64>| {
        ms.and_then(|m| chrono::TimeZone::timestamp_millis_opt(&chrono::Utc, m).single())
            .map(|d| d.with_timezone(&tz).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default()
    };
    let pct = |r: Option<f64>| r.map(|v| format!("{}", (v * 100.0).round() as i64)).unwrap_or_default();
    let mut s = String::from("Course,Chapter,Topic,Question,Origin,Reason,Status,First independent %,Latest independent %,Independent attempts,Due,State,Note\r\n");
    for r in &rows {
        let cells = [
            r.course_code.clone(),
            r.chapter_name.clone().unwrap_or_default(),
            r.topic_title.clone().unwrap_or_default(),
            r.question_text.clone().unwrap_or_default(),
            r.origin.clone(),
            r.reason.clone(),
            r.status.clone(),
            pct(r.first_independent),
            pct(r.latest_independent),
            r.trend.len().to_string(),
            fmt(r.due_at),
            r.state.clone(),
            r.note.clone(),
        ];
        s.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        s.push_str("\r\n");
    }
    Ok((s, rows.len() as i64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::domain::mastery::DAY_MS;
    use crate::services::courses::{course_create, topic_create, CourseInput, TopicInput};

    fn setup() -> (Db, FixedClock, String, String) {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(100 * DAY_MS);
        crate::services::settings::ensure(&db, &clock, "UTC").unwrap();
        let c = course_create(
            &db,
            &clock,
            CourseInput { semester_id: None, code: "FIN301".into(), title: "F".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap()
        .id;
        let t = topic_create(&db, &clock, &c, TopicInput { chapter_id: None, title: "WACC".into(), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: None }, "manual").unwrap();
        (db, clock, c, t)
    }

    #[test]
    fn automatic_items_dedupe_by_topic_and_reason_and_supersede() {
        let (db, clock, c, t) = setup();
        db.tx(|tx| {
            assert!(apply_auto(tx, &clock, &c, Some(&t), None, Status::Relearn, false)?);
            assert!(apply_auto(tx, &clock, &c, Some(&t), None, Status::Relearn, false)?);
            Ok(())
        })
        .unwrap();
        let open = list(&db, &RevisionFilter { course_id: Some(c.clone()), ..Default::default() }).unwrap();
        assert_eq!(open.len(), 1, "same topic + reason deduplicates");
        assert_eq!(open[0].reason, "incorrect");
        assert_eq!(open[0].due_at, Some(clock.now_ms() + DAY_MS));
        // A pass supersedes the 'incorrect' item with a scheduled review.
        db.tx(|tx| apply_auto(tx, &clock, &c, Some(&t), None, Status::MasteredRevisit, false)).unwrap();
        let open = list(&db, &RevisionFilter { course_id: Some(c.clone()), ..Default::default() }).unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].reason, "scheduled_review");
        let all = list(&db, &RevisionFilter { course_id: Some(c), include_resolved: true, ..Default::default() }).unwrap();
        assert_eq!(all.len(), 2, "history is kept: the superseded item is resolved, not deleted");
    }

    #[test]
    fn review_dates_clamp_before_the_exam() {
        let (db, clock, c, t) = setup();
        let exam = clock.now_ms() + 2 * DAY_MS;
        db.with(|x| {
            x.execute(
                "INSERT INTO assessment(id, course_id, title, due_at, timezone, created_at, updated_at) VALUES ('a1', ?1, 'Midterm', ?2, 'UTC', 0, 0)",
                params![c, exam],
            )?;
            Ok(())
        })
        .unwrap();
        db.tx(|tx| apply_auto(tx, &clock, &c, Some(&t), None, Status::Mastered, false)).unwrap();
        let rows = list(&db, &RevisionFilter { course_id: Some(c), ..Default::default() }).unwrap();
        assert!(rows[0].due_at.unwrap() < exam && rows[0].due_at.unwrap() >= clock.now_ms());
    }

    #[test]
    fn workload_counts_open_items() {
        let (db, clock, c, t) = setup();
        db.tx(|tx| apply_auto(tx, &clock, &c, Some(&t), None, Status::Redo, false)).unwrap();
        let w = workload(&db, Some(&c), clock.now_ms() + 2 * DAY_MS).unwrap();
        assert_eq!(w.open_items, 1);
        assert_eq!(w.due_now, 1);
        assert_eq!(w.estimated_minutes, MINUTES_PER_ITEM);
    }

    #[test]
    fn csv_escapes_formula_cells() {
        let (db, clock, c, _) = setup();
        db.with(|x| {
            x.execute(
                "INSERT INTO question(id, course_id, text, normalized_text, qtype, max_points, origin, created_at) VALUES ('q1', ?1, '=HYPERLINK(\"x\")', 'hyperlink x', 'written', 2, 'manual', 0)",
                [&c],
            )?;
            Ok(())
        })
        .unwrap();
        set_flag(&db, &clock, "q1", true, None).unwrap();
        let (csv, n) = export_csv(&db, &RevisionFilter { course_id: Some(c), ..Default::default() }, "UTC").unwrap();
        assert_eq!(n, 1);
        assert!(csv.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{csv}");
    }
}
