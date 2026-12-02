//! Revision workload → planner work (Phase 8, spec §8 + §10: "weak topics create
//! revision workload").
//!
//! Decision (docs/SCHEDULING_ENGINE.md §12): open revision items become
//! system-managed review tasks rather than virtual scheduler inputs, so blocks
//! keep a real `task_id`, the timer can attribute time to them, and completion
//! frees the time exactly like any other task.
//!
//! * Items are grouped per course and local due day (`bucket`); undated manual
//!   flags share an `undated` bucket. One review task per group, estimated at
//!   `revision::MINUTES_PER_ITEM` per item.
//! * A task "covers" an item occurrence (`item_due_at`). A completed task keeps
//!   covering it, so the item is only re-tasked after its due time changes
//!   (a retest reschedules it). Nothing is ever resolved automatically: mastery
//!   still comes only from demonstrated answers.
//! * Not-yet-started tasks shrink or are cancelled when their items are
//!   resolved, snoozed or rescheduled. Started/completed tasks are never edited.
//! * Runs inside the planner preview transaction; deterministic for a given DB
//!   state and `now`.

use crate::domain::clock::new_id;
use crate::domain::time::{local_date, local_day_start_ms, parse_tz, MS_PER_DAY, MS_PER_HOUR};
use crate::error::AppResult;
use crate::services::revision::MINUTES_PER_ITEM;
use chrono::NaiveDate;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::BTreeMap;

pub const UNDATED: &str = "undated";
const ITEM_S: i64 = MINUTES_PER_ITEM * 60;
/// Grace after the due day within which a review should happen (default; tunable).
const REVIEW_WINDOW_DAYS: i64 = 3;

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub created: i64,
    pub extended: i64,
    pub reduced: i64,
    pub cancelled: i64,
}

#[derive(Debug, Clone)]
struct OpenItem {
    id: String,
    course_id: String,
    due_at: Option<i64>,
    chapter_id: Option<String>,
    topic_id: Option<String>,
}

const ELIGIBLE: &str = "(r.state = 'open' OR (r.state = 'snoozed' AND r.snoozed_until <= ?1))";

fn open_items(c: &Connection, now: i64, horizon_end: i64) -> AppResult<Vec<OpenItem>> {
    let mut st = c.prepare(&format!(
        "SELECT r.id, r.course_id, r.due_at, t.chapter_id, r.topic_id
         FROM revision_item r JOIN course co ON co.id = r.course_id
         LEFT JOIN topic t ON t.id = r.topic_id
         WHERE co.archived_at IS NULL AND {ELIGIBLE} AND (r.due_at IS NULL OR r.due_at <= ?2)
         ORDER BY r.course_id, r.due_at IS NULL, r.due_at, r.id"
    ))?;
    let rows = st.query_map(params![now, horizon_end], |r| {
        Ok(OpenItem { id: r.get(0)?, course_id: r.get(1)?, due_at: r.get(2)?, chapter_id: r.get(3)?, topic_id: r.get(4)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn bucket_of(due: Option<i64>, now: i64, tz: chrono_tz::Tz) -> String {
    match due {
        None => UNDATED.to_string(),
        Some(d) => local_date(d.max(now), tz).format("%Y-%m-%d").to_string(),
    }
}

/// Is this item occurrence already covered by a non-cancelled review task?
fn covered(c: &Connection, item: &OpenItem) -> AppResult<bool> {
    let n: i64 = c.query_row(
        "SELECT count(*) FROM revision_task_item m JOIN study_task t ON t.id = m.task_id
         WHERE m.revision_item_id = ?1 AND m.item_due_at IS ?2 AND t.status <> 'cancelled' AND t.archived_at IS NULL",
        params![item.id, item.due_at],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

fn not_started(status: &str, estimate: i64, remaining: i64) -> bool {
    matches!(status, "backlog" | "ready" | "scheduled") && estimate == remaining
}

/// Remove items that are no longer eligible (or were rescheduled) from tasks that haven't started.
fn shrink_stale(c: &Connection, now: i64, horizon_end: i64, report: &mut SyncReport) -> AppResult<Vec<String>> {
    let mut st = c.prepare(&format!(
        "SELECT m.task_id, m.revision_item_id, t.status, t.estimate_s, t.remaining_s,
                CASE WHEN co.archived_at IS NULL AND {ELIGIBLE} AND (r.due_at IS NULL OR r.due_at <= ?2) AND (m.item_due_at IS r.due_at) THEN 1 ELSE 0 END
         FROM revision_task_item m
         JOIN study_task t ON t.id = m.task_id
         JOIN revision_item r ON r.id = m.revision_item_id
         JOIN course co ON co.id = r.course_id
         WHERE t.status IN ('backlog','ready','scheduled') AND t.archived_at IS NULL"
    ))?;
    #[allow(clippy::type_complexity)]
    let rows: Vec<(String, String, String, i64, i64, i64)> =
        st.query_map(params![now, horizon_end], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<Result<_, _>>()?;
    let mut touched = Vec::new();
    for (task_id, item_id, status, est, rem, still) in rows {
        if still == 1 || !not_started(&status, est, rem) {
            continue;
        }
        c.execute("DELETE FROM revision_task_item WHERE task_id = ?1 AND revision_item_id = ?2", params![task_id, item_id])?;
        let left: i64 = c.query_row("SELECT count(*) FROM revision_task_item WHERE task_id = ?1", [&task_id], |r| r.get(0))?;
        if left == 0 {
            c.execute("UPDATE study_task SET status = 'cancelled', updated_at = ?2 WHERE id = ?1", params![task_id, now])?;
            report.cancelled += 1;
        } else {
            c.execute(
                "UPDATE study_task SET estimate_s = ?2, remaining_s = ?2, updated_at = ?3 WHERE id = ?1",
                params![task_id, left * ITEM_S, now],
            )?;
            report.reduced += 1;
            touched.push(task_id);
        }
    }
    Ok(touched)
}

fn day_label(bucket: &str, today: NaiveDate) -> String {
    match NaiveDate::parse_from_str(bucket, "%Y-%m-%d") {
        Ok(d) if d <= today => "due today".to_string(),
        Ok(d) if d == today.succ_opt().unwrap_or(today) => "due tomorrow".to_string(),
        Ok(d) => format!("due {}", d.format("%a %-d %b")),
        Err(_) => String::new(),
    }
}

fn retitle(c: &Connection, task_id: &str, today: NaiveDate) -> AppResult<()> {
    let (code, bucket, n): (String, String, i64) = c.query_row(
        "SELECT co.code, MIN(m.bucket), count(*) FROM revision_task_item m JOIN study_task t ON t.id = m.task_id
         JOIN course co ON co.id = t.course_id WHERE m.task_id = ?1",
        [task_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let title = if bucket == UNDATED {
        format!("{code} · Revision — {n} flagged item{}", if n == 1 { "" } else { "s" })
    } else {
        format!("{code} · Revision — {n} item{} {}", if n == 1 { "" } else { "s" }, day_label(&bucket, today))
    };
    let criteria = format!(
        "Answer the {n} revision item{} for this course from the Revision page (Start review round). Mastery updates only from your answers.",
        if n == 1 { "" } else { "s" }
    );
    c.execute("UPDATE study_task SET title = ?2, completion_criteria = ?3 WHERE id = ?1", params![task_id, title, criteria])?;
    Ok(())
}

/// Synchronize open revision items into review tasks. Call inside a transaction.
pub fn sync(c: &Connection, now: i64) -> AppResult<SyncReport> {
    let (tz_name, json): (String, String) = c.query_row("SELECT timezone, preferences_json FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let prefs: crate::services::settings::Preferences = serde_json::from_str(&json).unwrap_or_default();
    let tz = parse_tz(&tz_name).unwrap_or(chrono_tz::UTC);
    let horizon_end = now + prefs.schedule.horizon_days * MS_PER_DAY;
    let today = local_date(now, tz);
    let mut report = SyncReport::default();
    let mut touched: Vec<String> = shrink_stale(c, now, horizon_end, &mut report)?;

    // Group uncovered items by (course, bucket).
    let mut groups: BTreeMap<(String, String), Vec<OpenItem>> = BTreeMap::new();
    for item in open_items(c, now, horizon_end)? {
        if covered(c, &item)? {
            continue;
        }
        let b = bucket_of(item.due_at, now, tz);
        groups.entry((item.course_id.clone(), b)).or_default().push(item);
    }

    for ((course_id, bucket), items) in groups {
        let existing: Option<String> = c
            .query_row(
                "SELECT m.task_id FROM revision_task_item m JOIN study_task t ON t.id = m.task_id
                 WHERE t.course_id = ?1 AND m.bucket = ?2 AND t.status IN ('backlog','ready','scheduled')
                   AND t.remaining_s = t.estimate_s AND t.archived_at IS NULL
                 ORDER BY t.created_at, t.id LIMIT 1",
                params![course_id, bucket],
                |r| r.get(0),
            )
            .optional()?;
        let task_id = match existing {
            Some(id) => {
                report.extended += 1;
                id
            }
            None => {
                let id = new_id();
                let bucket_day = NaiveDate::parse_from_str(&bucket, "%Y-%m-%d").ok();
                let earliest = bucket_day.filter(|d| *d > today).map(|d| local_day_start_ms(d, tz));
                let base_day = bucket_day.map(|d| d.max(today)).unwrap_or(today);
                let mut deadline = local_day_start_ms(base_day, tz) + (REVIEW_WINDOW_DAYS + 1) * MS_PER_DAY;
                // Clamp to the course's next upcoming assessment when it falls earlier (spec §8).
                let next_exam: Option<i64> = c
                    .query_row(
                        "SELECT min(due_at) FROM assessment WHERE course_id = ?1 AND archived_at IS NULL AND status = 'upcoming' AND due_at > ?2",
                        params![course_id, now],
                        |r| r.get(0),
                    )
                    .optional()?
                    .flatten();
                if let Some(ex) = next_exam {
                    if ex < deadline && ex > earliest.unwrap_or(now) + MS_PER_HOUR {
                        deadline = ex;
                    }
                }
                let uniform = |f: fn(&OpenItem) -> &Option<String>| -> Option<String> {
                    let first = f(&items[0]).clone()?;
                    items.iter().all(|i| f(i).as_deref() == Some(first.as_str())).then_some(first)
                };
                let chapter = uniform(|i| &i.chapter_id);
                let topic = uniform(|i| &i.topic_id);
                c.execute(
                    "INSERT INTO study_task(id, course_id, chapter_id, topic_id, revision_item_id, title, completion_criteria, task_type,
                                            estimate_s, remaining_s, earliest_start_at, deadline_at, splittable, status, origin, created_at, updated_at)
                     VALUES (?1,?2,?3,?4,?5,'Revision','', 'review', 0, 0, ?6, ?7, 1, 'ready', 'revision', ?8, ?8)",
                    params![id, course_id, chapter, topic, items[0].id, earliest, deadline, now],
                )?;
                report.created += 1;
                id
            }
        };
        for item in &items {
            c.execute(
                "INSERT INTO revision_task_item(task_id, revision_item_id, item_due_at, bucket, created_at) VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT(task_id, revision_item_id) DO UPDATE SET item_due_at = excluded.item_due_at, bucket = excluded.bucket",
                params![task_id, item.id, item.due_at, bucket, now],
            )?;
        }
        let n: i64 = c.query_row("SELECT count(*) FROM revision_task_item WHERE task_id = ?1", [&task_id], |r| r.get(0))?;
        c.execute("UPDATE study_task SET estimate_s = ?2, remaining_s = ?2, updated_at = ?3 WHERE id = ?1", params![task_id, n * ITEM_S, now])?;
        touched.push(task_id);
    }
    touched.sort();
    touched.dedup();
    for t in touched {
        retitle(c, &t, today)?;
    }
    Ok(report)
}

/// Eligible revision items not yet covered by a review task (for planner empty states).
pub fn pending_count(c: &Connection, now: i64) -> AppResult<i64> {
    let json: String = c.query_row("SELECT preferences_json FROM settings WHERE id = 1", [], |r| r.get(0)).unwrap_or_else(|_| "{}".into());
    let prefs: crate::services::settings::Preferences = serde_json::from_str(&json).unwrap_or_default();
    let horizon_end = now + prefs.schedule.horizon_days * MS_PER_DAY;
    let mut n = 0;
    for item in open_items(c, now, horizon_end)? {
        if !covered(c, &item)? {
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::persistence::db::Db;
    use crate::services::{courses, settings};

    const NOW: i64 = 1_796_000_000_000; // 2026-12-01-ish, fixed

    fn setup() -> (Db, String, String) {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(NOW);
        settings::ensure(&db, &clock, "UTC").unwrap();
        let course = courses::course_create(
            &db,
            &clock,
            courses::CourseInput {
                semester_id: None,
                code: "FIN301".into(),
                title: "Finance".into(),
                professor: None,
                color: None,
                instructions: None,
                target_grade: None,
                study_hour_target_s: None,
                exam_format: None,
                source_policy: None,
            },
        )
        .unwrap();
        let topic = courses::topic_create(
            &db,
            &clock,
            &course.id,
            courses::TopicInput { chapter_id: None, title: "WACC".into(), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: None },
            "manual",
        )
        .unwrap();
        (db, course.id, topic)
    }

    fn add_item(db: &Db, course: &str, topic: &str, id: &str, due: Option<i64>) {
        // The automatic queue dedupes by (topic, reason), so vary the reason per item.
        let reason = match id { "r1" => "incorrect", "r2" => "partial", _ => "guided" };
        db.with(|c| {
            c.execute(
                "INSERT INTO revision_item(id, course_id, topic_id, origin, reason, due_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'automatic', ?5, ?4, 0, 0)",
                params![id, course, topic, due, reason],
            )?;
            Ok(())
        })
        .unwrap();
    }

    fn review_tasks(db: &Db) -> Vec<(String, String, i64, String)> {
        db.with(|c| {
            let mut st = c.prepare("SELECT id, title, remaining_s, status FROM study_task WHERE origin = 'revision' ORDER BY created_at, id")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
            Ok(v)
        })
        .unwrap()
    }

    #[test]
    fn groups_due_items_into_one_review_task_per_course_and_day_idempotently() {
        let (db, course, topic) = setup();
        add_item(&db, &course, &topic, "r1", Some(NOW - MS_PER_HOUR));
        add_item(&db, &course, &topic, "r2", Some(NOW - 2 * MS_PER_HOUR));
        add_item(&db, &course, &topic, "r3", Some(NOW + 2 * MS_PER_DAY));
        let rep = db.tx(|tx| sync(tx, NOW)).unwrap();
        assert_eq!(rep.created, 2);
        let tasks = review_tasks(&db);
        assert_eq!(tasks.len(), 2);
        assert!(tasks.iter().any(|t| t.1.contains("2 items due today") && t.2 == 2 * ITEM_S));
        // Second sync changes nothing.
        let rep2 = db.tx(|tx| sync(tx, NOW)).unwrap();
        assert_eq!(rep2, SyncReport::default());
        assert_eq!(review_tasks(&db).len(), 2);
    }

    #[test]
    fn resolved_items_shrink_or_cancel_unstarted_tasks_but_never_started_ones() {
        let (db, course, topic) = setup();
        add_item(&db, &course, &topic, "r1", Some(NOW - MS_PER_HOUR));
        add_item(&db, &course, &topic, "r2", Some(NOW - MS_PER_HOUR));
        db.tx(|tx| sync(tx, NOW)).unwrap();
        db.with(|c| Ok(c.execute("UPDATE revision_item SET state = 'resolved' WHERE id = 'r1'", [])?)).unwrap();
        let rep = db.tx(|tx| sync(tx, NOW)).unwrap();
        assert_eq!(rep.reduced, 1);
        let t = &review_tasks(&db)[0];
        assert_eq!(t.2, ITEM_S);
        assert!(t.1.contains("1 item due today"));
        // Once partially worked on, a task is left alone.
        db.with(|c| Ok(c.execute("UPDATE study_task SET status = 'partial', remaining_s = remaining_s - 60 WHERE origin = 'revision'", [])?)).unwrap();
        db.with(|c| Ok(c.execute("UPDATE revision_item SET state = 'resolved' WHERE id = 'r2'", [])?)).unwrap();
        db.tx(|tx| sync(tx, NOW)).unwrap();
        assert_eq!(review_tasks(&db)[0].3, "partial");
    }

    #[test]
    fn completed_review_covers_the_occurrence_until_the_item_is_rescheduled() {
        let (db, course, topic) = setup();
        add_item(&db, &course, &topic, "r1", Some(NOW - MS_PER_HOUR));
        db.tx(|tx| sync(tx, NOW)).unwrap();
        db.with(|c| Ok(c.execute("UPDATE study_task SET status = 'completed', remaining_s = 0 WHERE origin = 'revision'", [])?)).unwrap();
        // Same occurrence: no new task (completion freed the work).
        assert_eq!(db.tx(|tx| sync(tx, NOW)).unwrap().created, 0);
        assert_eq!(db.with(|c| pending_count(c, NOW)).unwrap(), 0);
        // A retest reschedules the item: new occurrence → new review task.
        db.with(|c| Ok(c.execute("UPDATE revision_item SET due_at = ?1 WHERE id = 'r1'", [NOW + 3 * MS_PER_DAY])?)).unwrap();
        assert_eq!(db.with(|c| pending_count(c, NOW)).unwrap(), 1);
        assert_eq!(db.tx(|tx| sync(tx, NOW)).unwrap().created, 1);
        let tasks = review_tasks(&db);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].3, "completed", "history is untouched");
    }

    #[test]
    fn deadline_clamps_to_next_assessment_and_archived_courses_are_ignored() {
        let (db, course, topic) = setup();
        db.with(|c| {
            c.execute(
                "INSERT INTO assessment(id, course_id, title, due_at, timezone, created_at, updated_at) VALUES ('a1', ?1, 'Quiz', ?2, 'UTC', 0, 0)",
                params![course, NOW + 30 * MS_PER_HOUR],
            )?;
            Ok(())
        })
        .unwrap();
        add_item(&db, &course, &topic, "r1", Some(NOW - MS_PER_HOUR));
        db.tx(|tx| sync(tx, NOW)).unwrap();
        let dl: i64 = db.with(|c| Ok(c.query_row("SELECT deadline_at FROM study_task WHERE origin='revision'", [], |r| r.get(0))?)).unwrap();
        assert_eq!(dl, NOW + 30 * MS_PER_HOUR);
        db.with(|c| Ok(c.execute("UPDATE course SET archived_at = 1", [])?)).unwrap();
        let rep = db.tx(|tx| sync(tx, NOW)).unwrap();
        assert_eq!(rep.cancelled, 1, "unstarted review work for archived courses is withdrawn");
    }
}
