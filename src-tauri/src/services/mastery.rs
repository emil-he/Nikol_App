//! Persisted mastery (spec §8): question-level and topic-level records computed
//! from graded attempts by `domain::mastery`, with an append-only history.
//! Grade overrides (disputes) are applied before computing. Manual status
//! overrides append a reason and stay until new independent evidence arrives.

use crate::domain::clock::{new_id, Clock};
use crate::domain::mastery::{self, EvidencePoint, Outcome, RubricOutcome, Status, Thresholds, HOUR_MS};
use crate::domain::time::{local_date, parse_tz};
use crate::error::{AppError, AppResult};
use crate::services::settings;
use chrono_tz::Tz;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use std::collections::HashMap;

pub fn thresholds(c: &Connection) -> Thresholds {
    let prefs = settings_prefs(c).mastery;
    Thresholds { relearn_below: prefs.relearn_below, pass_at: prefs.pass_at, min_gap_ms: prefs.mastered_min_gap_hours * HOUR_MS }
}

fn settings_prefs(c: &Connection) -> settings::Preferences {
    c.query_row("SELECT preferences_json FROM settings WHERE id = 1", [], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn timezone(c: &Connection) -> Tz {
    c.query_row("SELECT timezone FROM settings WHERE id = 1", [], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .and_then(|t| parse_tz(&t).ok())
        .unwrap_or(chrono_tz::UTC)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredResult {
    rubric_item_id: String,
    awarded_points: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RubricOverride {
    pub rubric_item_id: String,
    pub points: f64,
}

/// A graded attempt with per-rubric awards after applying the latest override.
#[derive(Debug, Clone)]
pub struct GradedAttempt {
    pub attempt_id: String,
    pub question_id: String,
    pub independent: bool,
    pub submitted_at: i64,
    pub max_points: f64,
    pub effective_score: f64,
    /// (rubric item id, topic id, points, awarded)
    pub items: Vec<(String, Option<String>, f64, f64)>,
}

fn load_graded(c: &Connection, where_sql: &str, arg: &str) -> AppResult<Vec<GradedAttempt>> {
    let sql = format!(
        "SELECT a.id, a.question_id, a.independent, a.submitted_at, a.max_points, a.score, e.rubric_results_json,
                (SELECT o.new_score FROM grade_override o WHERE o.attempt_id = a.id ORDER BY o.created_at DESC, o.id DESC LIMIT 1),
                (SELECT o.rubric_overrides_json FROM grade_override o WHERE o.attempt_id = a.id ORDER BY o.created_at DESC, o.id DESC LIMIT 1)
         FROM question_attempt a JOIN evaluation e ON e.attempt_id = a.id
         WHERE a.status = 'evaluated' AND {where_sql}
         ORDER BY a.submitted_at, a.id"
    );
    let mut st = c.prepare(&sql)?;
    let rows: Vec<(String, String, i64, i64, f64, Option<f64>, String, Option<f64>, Option<String>)> = st
        .query_map([arg], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)))?
        .collect::<Result<_, _>>()?;
    let mut rubric_cache: HashMap<String, Vec<(String, Option<String>, f64)>> = HashMap::new();
    let mut out = Vec::new();
    for (id, qid, ind, at, max_points, score, results_json, ov_score, ov_json) in rows {
        if !rubric_cache.contains_key(&qid) {
            let mut rs = c.prepare("SELECT id, topic_id, points FROM rubric_item WHERE question_id = ?1 ORDER BY ordinal")?;
            let items: Vec<(String, Option<String>, f64)> = rs.query_map([&qid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
            rubric_cache.insert(qid.clone(), items);
        }
        let rubric = &rubric_cache[&qid];
        let results: Vec<StoredResult> = serde_json::from_str(&results_json).unwrap_or_default();
        let overrides: Vec<RubricOverride> = ov_json.as_deref().and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
        let items = rubric
            .iter()
            .map(|(rid, topic, pts)| {
                let mut awarded = results.iter().find(|x| &x.rubric_item_id == rid).map(|x| x.awarded_points).unwrap_or(0.0);
                if let Some(o) = overrides.iter().find(|o| &o.rubric_item_id == rid) {
                    awarded = o.points;
                }
                (rid.clone(), topic.clone(), *pts, awarded.clamp(0.0, *pts))
            })
            .collect::<Vec<_>>();
        let effective = ov_score.or(score).unwrap_or(0.0);
        out.push(GradedAttempt { attempt_id: id, question_id: qid, independent: ind != 0, submitted_at: at, max_points, effective_score: effective, items });
    }
    Ok(out)
}

pub fn question_attempts(c: &Connection, question_id: &str) -> AppResult<Vec<GradedAttempt>> {
    load_graded(c, "a.question_id = ?1", question_id)
}

/// Attempts on any question linked to the topic (question_topic or rubric mapping).
pub fn topic_attempts(c: &Connection, topic_id: &str) -> AppResult<Vec<GradedAttempt>> {
    load_graded(
        c,
        "a.question_id IN (SELECT question_id FROM question_topic WHERE topic_id = ?1
                           UNION SELECT question_id FROM rubric_item WHERE topic_id = ?1)",
        topic_id,
    )
}

fn question_topics(c: &Connection, question_id: &str) -> AppResult<Vec<String>> {
    let mut st = c.prepare("SELECT topic_id FROM question_topic WHERE question_id = ?1 ORDER BY topic_id")?;
    let v = st.query_map([question_id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
    Ok(v)
}

/// Evidence for a question: whole-question ratio of each graded attempt.
pub fn question_evidence(c: &Connection, tz: Tz, question_id: &str) -> AppResult<Vec<EvidencePoint>> {
    Ok(question_attempts(c, question_id)?
        .into_iter()
        .map(|a| EvidencePoint {
            ratio: if a.max_points > 0.0 { (a.effective_score / a.max_points).clamp(0.0, 1.0) } else { 0.0 },
            attempt_id: a.attempt_id,
            question_id: a.question_id,
            independent: a.independent,
            at_ms: a.submitted_at,
            local_day: local_date(a.submitted_at, tz),
        })
        .collect())
}

/// Evidence for a topic plus whether some attempts were ambiguous for it.
pub fn topic_evidence(c: &Connection, tz: Tz, topic_id: &str) -> AppResult<(Vec<EvidencePoint>, bool)> {
    let mut points = Vec::new();
    let mut ambiguous_seen = false;
    let mut topic_cache: HashMap<String, Vec<String>> = HashMap::new();
    for a in topic_attempts(c, topic_id)? {
        if !topic_cache.contains_key(&a.question_id) {
            topic_cache.insert(a.question_id.clone(), question_topics(c, &a.question_id)?);
        }
        let qt = &topic_cache[&a.question_id];
        let items: Vec<RubricOutcome> = a.items.iter().map(|(_, t, p, aw)| RubricOutcome { topic_id: t.clone(), points: *p, awarded: *aw }).collect();
        let (ratios, ambiguous) = mastery::topic_ratios(qt, &items);
        if let Some((_, r)) = ratios.iter().find(|(t, _)| t == topic_id) {
            points.push(EvidencePoint {
                attempt_id: a.attempt_id,
                question_id: a.question_id,
                ratio: *r,
                independent: a.independent,
                at_ms: a.submitted_at,
                local_day: local_date(a.submitted_at, tz),
            });
        } else if ambiguous.iter().any(|t| t == topic_id) {
            ambiguous_seen = true;
        }
    }
    Ok((points, ambiguous_seen))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub subject_kind: &'static str,
    pub subject_id: String,
    pub from: Status,
    pub to: Status,
    pub outcome: Outcome,
}

fn upsert(
    c: &Connection,
    clock: &dyn Clock,
    kind: &'static str,
    subject_id: &str,
    course_id: &str,
    outcome: Outcome,
    ambiguous: bool,
    attempt_id: Option<&str>,
) -> AppResult<Change> {
    let prev: Option<(String, i64, i64)> = c
        .query_row(
            "SELECT status, manual_override, updated_at FROM mastery_record WHERE subject_kind = ?1 AND subject_id = ?2",
            params![kind, subject_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let from = prev.as_ref().map(|p| Status::parse(&p.0)).unwrap_or(Status::NotTested);
    // A manual override stands until newer independent evidence exists.
    if let Some((_, 1, overridden_at)) = prev {
        if outcome.latest_independent_at.map(|t| t <= overridden_at).unwrap_or(true) {
            return Ok(Change { subject_kind: kind, subject_id: subject_id.into(), from, to: from, outcome });
        }
    }
    let now = clock.now_ms();
    c.execute(
        "INSERT INTO mastery_record(subject_kind, subject_id, course_id, status, ambiguous, evidence_attempt_ids_json,
                                    first_independent_ratio, latest_independent_ratio, latest_independent_at, manual_override, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10)
         ON CONFLICT(subject_kind, subject_id) DO UPDATE SET status = excluded.status, ambiguous = excluded.ambiguous,
            evidence_attempt_ids_json = excluded.evidence_attempt_ids_json, first_independent_ratio = excluded.first_independent_ratio,
            latest_independent_ratio = excluded.latest_independent_ratio, latest_independent_at = excluded.latest_independent_at,
            manual_override = 0, updated_at = excluded.updated_at",
        params![
            kind,
            subject_id,
            course_id,
            outcome.status.as_str(),
            ambiguous as i64,
            serde_json::to_string(&outcome.evidence_attempt_ids)?,
            outcome.first_independent_ratio,
            outcome.latest_independent_ratio,
            outcome.latest_independent_at,
            now
        ],
    )?;
    if from != outcome.status || prev.is_none() {
        c.execute(
            "INSERT INTO mastery_history(id, subject_kind, subject_id, course_id, from_status, to_status, reason, attempt_id, manual, changed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9)",
            params![new_id(), kind, subject_id, course_id, prev.as_ref().map(|_| from.as_str()), outcome.status.as_str(), outcome.reason, attempt_id, now],
        )?;
    }
    Ok(Change { subject_kind: kind, subject_id: subject_id.into(), from, to: outcome.status, outcome })
}

pub fn recompute_question(c: &Connection, clock: &dyn Clock, course_id: &str, question_id: &str, attempt_id: Option<&str>) -> AppResult<Change> {
    let tz = timezone(c);
    let t = thresholds(c);
    let ev = question_evidence(c, tz, question_id)?;
    let outcome = mastery::evaluate(&ev, &t);
    upsert(c, clock, "question", question_id, course_id, outcome, false, attempt_id)
}

pub fn recompute_topic(c: &Connection, clock: &dyn Clock, course_id: &str, topic_id: &str, attempt_id: Option<&str>) -> AppResult<Change> {
    let tz = timezone(c);
    let t = thresholds(c);
    let (ev, ambiguous) = topic_evidence(c, tz, topic_id)?;
    let outcome = mastery::evaluate(&ev, &t);
    let amb = ambiguous && outcome.latest_independent_at.is_none();
    upsert(c, clock, "topic", topic_id, course_id, outcome, amb, attempt_id)
}

/// Topics an attempt on this question can affect.
pub fn affected_topics(c: &Connection, question_id: &str) -> AppResult<Vec<String>> {
    let mut st = c.prepare(
        "SELECT topic_id FROM question_topic WHERE question_id = ?1
         UNION SELECT topic_id FROM rubric_item WHERE question_id = ?1 AND topic_id IS NOT NULL ORDER BY 1",
    )?;
    let v = st.query_map([question_id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
    Ok(v)
}

/// Manual override (spec §8): sets a status with a reason; history records it as manual.
pub fn set_manual(c: &Connection, clock: &dyn Clock, kind: &str, subject_id: &str, status: &str, reason: &str) -> AppResult<()> {
    if !matches!(kind, "topic" | "question") {
        return Err(AppError::invalid("Unknown subject."));
    }
    if !matches!(status, "not_tested" | "relearn" | "redo" | "mastered_revisit" | "mastered") {
        return Err(AppError::invalid("Unknown mastery status."));
    }
    if reason.trim().is_empty() {
        return Err(AppError::invalid("Give a reason for the manual change."));
    }
    let course_id: String = if kind == "topic" {
        c.query_row("SELECT course_id FROM topic WHERE id = ?1", [subject_id], |r| r.get(0)).optional()?
    } else {
        c.query_row("SELECT course_id FROM question WHERE id = ?1", [subject_id], |r| r.get(0)).optional()?
    }
    .ok_or_else(|| AppError::not_found(if kind == "topic" { "Topic" } else { "Question" }))?;
    let from: Option<String> =
        c.query_row("SELECT status FROM mastery_record WHERE subject_kind = ?1 AND subject_id = ?2", params![kind, subject_id], |r| r.get(0)).optional()?;
    let now = clock.now_ms();
    c.execute(
        "INSERT INTO mastery_record(subject_kind, subject_id, course_id, status, manual_override, updated_at) VALUES (?1, ?2, ?3, ?4, 1, ?5)
         ON CONFLICT(subject_kind, subject_id) DO UPDATE SET status = excluded.status, manual_override = 1, updated_at = excluded.updated_at",
        params![kind, subject_id, course_id, status, now],
    )?;
    c.execute(
        "INSERT INTO mastery_history(id, subject_kind, subject_id, course_id, from_status, to_status, reason, manual, changed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
        params![new_id(), kind, subject_id, course_id, from, status, reason.trim(), now],
    )?;
    crate::services::planning_revision::bump(c, "mastery changed")?;
    Ok(())
}
