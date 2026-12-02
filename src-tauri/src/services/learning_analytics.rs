//! Learning analytics (spec §13): question/attempt counts, first- vs latest-
//! independent accuracy, coverage and mastery with explicit denominators, and the
//! revision backlog. No productivity score, no predicted grade.
//!
//! * Accuracy is *weighted*: total earned points / total possible points over the
//!   selected attempts. "First independent" uses each question's earliest graded
//!   independent attempt; "latest independent" its most recent one. Hinted,
//!   revealed and immediate-correction attempts are excluded; a user's grade
//!   correction (dispute) replaces the model's score.
//! * Coverage = assessed confirmed in-scope topics / confirmed in-scope topics;
//!   mastery = mastered / confirmed in-scope. No denominator → `None` (N/A).
//! * Global views exclude the example course; its own course view includes it.

use crate::error::AppResult;
use crate::persistence::db::Db;
use crate::services::courses::StatusCounts;
use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Accuracy {
    /// Questions contributing an attempt.
    pub questions: i64,
    pub earned: f64,
    pub possible: f64,
    /// earned / possible; None when nothing was graded.
    pub ratio: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Backlog {
    pub overdue: i64,
    pub due_today: i64,
    pub next_7_days: i64,
    pub later: i64,
    pub undated: i64,
    pub open: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterLearning {
    pub chapter_id: String,
    pub number: i64,
    pub name: String,
    pub confirmed_topics: i64,
    pub assessed_topics: i64,
    pub mastered_topics: i64,
    pub first_independent: Accuracy,
    pub latest_independent: Accuracy,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningAnalytics {
    pub course_id: Option<String>,
    pub question_count: i64,
    pub graded_attempts: i64,
    pub independent_attempts: i64,
    pub assisted_attempts: i64,
    pub first_independent: Accuracy,
    pub latest_independent: Accuracy,
    pub confirmed_topics: i64,
    pub assessed_topics: i64,
    pub mastered_topics: i64,
    pub ambiguous_topics: i64,
    /// Topics whose current status was set without graded evidence (manual override or
    /// prior-progress entry) — disclosed next to coverage (design review #8, P1).
    pub unearned_topics: i64,
    pub mastery: StatusCounts,
    /// Mutually exclusive revision buckets that sum to `open`.
    pub backlog: Backlog,
    pub revision: crate::services::revision::Workload,
    pub chapters: Vec<ChapterLearning>,
    /// Plain-language statement of what the accuracy figures include.
    pub disclosure: String,
    pub excludes_example_course: bool,
}

/// SQL fragment selecting the course scope: one course, or all active non-example courses.
const SCOPE: &str = "(CASE WHEN ?1 IS NULL THEN co.archived_at IS NULL AND co.is_example = 0 ELSE co.id = ?1 END)";

fn accuracy(c: &Connection, course: Option<&str>, chapter: Option<&str>, latest: bool) -> AppResult<Accuracy> {
    let pick = if latest { "MAX" } else { "MIN" };
    // Effective score: the most recent grade correction, else the graded score.
    let sql = format!(
        "WITH eff AS (
            SELECT a.id, a.question_id, a.submitted_at, a.max_points,
                   COALESCE((SELECT g.new_score FROM grade_override g WHERE g.attempt_id = a.id ORDER BY g.created_at DESC LIMIT 1), a.score) AS score
            FROM question_attempt a JOIN question q ON q.id = a.question_id JOIN course co ON co.id = a.course_id
            WHERE {SCOPE} AND a.independent = 1 AND a.status = 'evaluated' AND a.score IS NOT NULL
              AND (?2 IS NULL OR q.round_id IN (SELECT id FROM study_round WHERE chapter_id = ?2)
                   OR q.id IN (SELECT qt.question_id FROM question_topic qt JOIN topic t ON t.id = qt.topic_id WHERE t.chapter_id = ?2))
         ),
         pick AS (SELECT question_id, {pick}(submitted_at) AS at FROM eff GROUP BY question_id)
         SELECT count(*), COALESCE(sum(e.score), 0), COALESCE(sum(e.max_points), 0)
         FROM pick p JOIN eff e ON e.question_id = p.question_id AND e.submitted_at = p.at"
    );
    let (n, earned, possible): (i64, f64, f64) = c.query_row(&sql, params![course, chapter], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(Accuracy { questions: n, earned, possible, ratio: (possible > 0.0).then(|| earned / possible) })
}

fn topic_counts(c: &Connection, course: Option<&str>, chapter: Option<&str>) -> AppResult<(StatusCounts, i64)> {
    let mut st = c.prepare(&format!(
        "SELECT COALESCE(m.status, 'not_tested'), COALESCE(m.ambiguous, 0)
         FROM topic t JOIN course co ON co.id = t.course_id
         LEFT JOIN mastery_record m ON m.subject_kind = 'topic' AND m.subject_id = t.id
         WHERE {SCOPE} AND t.archived_at IS NULL AND t.inventory_status = 'confirmed' AND t.scope = 'in_scope'
           AND (?2 IS NULL OR t.chapter_id = ?2)"
    ))?;
    let mut counts = StatusCounts::default();
    let mut ambiguous = 0;
    for row in st.query_map(params![course, chapter], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (status, amb) = row?;
        match status.as_str() {
            "relearn" => counts.relearn += 1,
            "redo" => counts.redo += 1,
            "mastered_revisit" => counts.mastered_revisit += 1,
            "mastered" => counts.mastered += 1,
            _ => counts.not_tested += 1,
        }
        ambiguous += amb;
    }
    Ok((counts, ambiguous))
}

fn totals(s: &StatusCounts) -> (i64, i64, i64) {
    let confirmed = s.not_tested + s.relearn + s.redo + s.mastered_revisit + s.mastered;
    (confirmed, confirmed - s.not_tested, s.mastered)
}

pub fn learning(db: &Db, course_id: Option<&str>, now: i64) -> AppResult<LearningAnalytics> {
    let revision = crate::services::revision::workload(db, course_id, now)?;
    db.with(|c| {
        let question_count: i64 = c.query_row(
            &format!("SELECT count(*) FROM question q JOIN course co ON co.id = q.course_id WHERE {SCOPE} AND q.archived_at IS NULL"),
            params![course_id],
            |r| r.get(0),
        )?;
        let (graded, independent): (i64, i64) = c.query_row(
            &format!(
                "SELECT count(*), COALESCE(sum(a.independent), 0) FROM question_attempt a JOIN course co ON co.id = a.course_id
                 WHERE {SCOPE} AND a.status = 'evaluated'"
            ),
            params![course_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let first = accuracy(c, course_id, None, false)?;
        let latest = accuracy(c, course_id, None, true)?;
        let (mastery, ambiguous) = topic_counts(c, course_id, None)?;
        let unearned_topics: i64 = c.query_row(
            &format!(
                "SELECT count(*) FROM topic t JOIN course co ON co.id = t.course_id
                 JOIN mastery_record m ON m.subject_kind = 'topic' AND m.subject_id = t.id
                 WHERE {SCOPE} AND t.archived_at IS NULL AND t.inventory_status = 'confirmed' AND t.scope = 'in_scope'
                   AND m.status <> 'not_tested'
                   AND (m.manual_override = 1 OR COALESCE(m.evidence_attempt_ids_json, '[]') IN ('', '[]'))"
            ),
            params![course_id],
            |r| r.get(0),
        )?;
        let backlog = {
            let (tz_name,): (String,) = c.query_row("SELECT timezone FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?,)))?;
            let tz = crate::domain::time::parse_tz(&tz_name).unwrap_or(chrono_tz::UTC);
            let today = crate::domain::time::local_date(now, tz);
            let d0 = crate::domain::time::local_day_start_ms(today, tz);
            let d1 = crate::domain::time::local_day_start_ms(today.succ_opt().unwrap_or(today), tz);
            let d8 = d1 + 7 * 86_400_000;
            let mut st = c.prepare(&format!(
                "SELECT r.due_at FROM revision_item r JOIN course co ON co.id = r.course_id
                 WHERE {SCOPE} AND (r.state = 'open' OR (r.state = 'snoozed' AND r.snoozed_until <= ?2))"
            ))?;
            let dues: Vec<Option<i64>> = st.query_map(params![course_id, now], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let mut b = Backlog { open: dues.len() as i64, ..Default::default() };
            for d in dues {
                match d {
                    None => b.undated += 1,
                    Some(x) if x < d0 => b.overdue += 1,
                    Some(x) if x < d1 => b.due_today += 1,
                    Some(x) if x < d8 => b.next_7_days += 1,
                    Some(_) => b.later += 1,
                }
            }
            b
        };
        let (confirmed, assessed, mastered) = totals(&mastery);
        let mut chapters = Vec::new();
        if let Some(course) = course_id {
            let mut st = c.prepare("SELECT id, name FROM chapter WHERE course_id = ?1 AND archived_at IS NULL ORDER BY sort_order, created_at")?;
            let rows: Vec<(String, String)> = st.query_map([course], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            for (i, (id, name)) in rows.into_iter().enumerate() {
                let (counts, _) = topic_counts(c, Some(course), Some(&id))?;
                let (cc, aa, mm) = totals(&counts);
                chapters.push(ChapterLearning {
                    number: i as i64 + 1,
                    first_independent: accuracy(c, Some(course), Some(&id), false)?,
                    latest_independent: accuracy(c, Some(course), Some(&id), true)?,
                    chapter_id: id,
                    name,
                    confirmed_topics: cc,
                    assessed_topics: aa,
                    mastered_topics: mm,
                });
            }
        }
        let disclosure = if first.questions == 0 {
            "Accuracy appears after your first graded independent answer. Hinted, revealed and immediate-correction attempts never count.".to_string()
        } else {
            format!(
                "Accuracy = earned ÷ possible points over {} question{} with at least one graded independent answer. \
                 Hinted, revealed and immediate-correction attempts are excluded; your grade corrections replace the original score.",
                first.questions,
                if first.questions == 1 { "" } else { "s" }
            )
        };
        Ok(LearningAnalytics {
            course_id: course_id.map(String::from),
            question_count,
            graded_attempts: graded,
            independent_attempts: independent,
            assisted_attempts: graded - independent,
            first_independent: first,
            latest_independent: latest,
            confirmed_topics: confirmed,
            assessed_topics: assessed,
            mastered_topics: mastered,
            ambiguous_topics: ambiguous,
            unearned_topics,
            mastery,
            backlog,
            revision,
            chapters,
            disclosure,
            excludes_example_course: course_id.is_none(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::services::{courses, settings};

    fn exec(db: &Db, sql: &str, p: &[&dyn rusqlite::ToSql]) {
        db.with(|c| Ok(c.execute(sql, p)?)).unwrap();
    }

    #[test]
    fn weighted_first_vs_latest_independent_with_overrides_and_exclusions() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(1_000_000);
        settings::ensure(&db, &clock, "UTC").unwrap();
        let co = courses::course_create(
            &db,
            &clock,
            courses::CourseInput { semester_id: None, code: "FIN301".into(), title: "F".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap();
        let cid = co.id.clone();
        exec(&db, "INSERT INTO question(id, course_id, text, normalized_text, qtype, max_points, created_at) VALUES ('q1', ?1, 'Q1', 'q1', 'written', 5, 0)", &[&cid]);
        exec(&db, "INSERT INTO question(id, course_id, text, normalized_text, qtype, max_points, created_at) VALUES ('q2', ?1, 'Q2', 'q2', 'written', 4, 0)", &[&cid]);
        let att = |id: &str, q: &str, t: &str, ind: i64, at: i64, score: f64, max: f64| {
            exec(
                &db,
                "INSERT INTO question_attempt(id, question_id, course_id, attempt_type, independent, submitted_at, status, score, max_points, request_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'evaluated', ?7, ?8, ?1)",
                &[&id, &q, &cid, &t, &ind, &at, &score, &max],
            )
        };
        att("a1", "q1", "first_independent", 1, 10, 3.0, 5.0); // T08: 3/5 then 5/5
        att("a2", "q1", "independent_retest", 1, 20, 5.0, 5.0);
        att("a3", "q2", "hinted", 0, 15, 4.0, 4.0); // assisted: excluded
        att("a4", "q2", "first_independent", 1, 30, 1.0, 4.0);
        exec(&db, "INSERT INTO grade_override(id, attempt_id, previous_score, new_score, reason, created_at) VALUES ('o1', 'a4', 1, 2, 'missed a point', 40)", &[]);
        let la = learning(&db, Some(&cid), 100).unwrap();
        assert_eq!(la.question_count, 2);
        assert_eq!(la.graded_attempts, 4);
        assert_eq!(la.assisted_attempts, 1);
        assert_eq!(la.first_independent, Accuracy { questions: 2, earned: 5.0, possible: 9.0, ratio: Some(5.0 / 9.0) });
        assert_eq!(la.latest_independent.earned, 7.0);
        assert!(la.disclosure.contains("2 questions"));
        // No confirmed topics → coverage denominators are zero (UI shows N/A).
        assert_eq!(la.confirmed_topics, 0);
        // Global view excludes example courses.
        exec(&db, "UPDATE course SET is_example = 1", &[]);
        let g = learning(&db, None, 100).unwrap();
        assert_eq!(g.question_count, 0);
        assert!(g.first_independent.ratio.is_none());
    }

    #[test]
    fn backlog_buckets_are_exclusive_and_unearned_statuses_are_disclosed() {
        let db = Db::open_in_memory().unwrap();
        let day = 86_400_000;
        let now = 400 * day + 12 * 3_600_000; // noon UTC
        let clock = FixedClock::new(now);
        settings::ensure(&db, &clock, "UTC").unwrap();
        let co = courses::course_create(
            &db,
            &clock,
            courses::CourseInput { semester_id: None, code: "FIN301".into(), title: "F".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap();
        let cid = co.id.clone();
        for (i, due) in [Some(now - 3 * day), Some(now - 3_600_000), Some(now + 2 * day), Some(now + 20 * day), None].into_iter().enumerate() {
            let t = courses::topic_create(&db, &clock, &cid, courses::TopicInput { chapter_id: None, title: format!("T{i}"), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: None }, "manual").unwrap();
            exec(&db, "INSERT INTO revision_item(id, course_id, topic_id, origin, reason, due_at, created_at, updated_at) VALUES (?1, ?2, ?3, 'manual', 'flagged', ?4, 0, 0)", &[&format!("r{i}"), &cid, &t, &due]);
            if i == 0 {
                exec(&db, "INSERT INTO mastery_record(subject_kind, subject_id, course_id, status, manual_override, updated_at) VALUES ('topic', ?1, ?2, 'mastered', 1, 0)", &[&t, &cid]);
            }
        }
        let la = learning(&db, Some(&cid), now).unwrap();
        let b = &la.backlog;
        assert_eq!((b.overdue, b.due_today, b.next_7_days, b.later, b.undated, b.open), (1, 1, 1, 1, 1, 5));
        assert_eq!(b.overdue + b.due_today + b.next_7_days + b.later + b.undated, b.open);
        assert_eq!(la.unearned_topics, 1, "a manually set status is disclosed, not presented as earned");
        assert_eq!(la.assessed_topics, 1);
    }
}
