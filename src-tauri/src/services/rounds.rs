//! Study rounds (spec §7.1). The six-round sequence is a configurable default —
//! rounds are editable and nothing forces the full sequence. Review rounds
//! re-present flagged/weak questions; mixed rounds target weak topics.

use crate::domain::clock::{new_id, Clock};
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use crate::services::courses::{ensure_chapter_in_course, ensure_course_exists};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const ROUND_TYPES: [&str; 9] = ["definitions", "comparisons", "lists", "cases", "application", "mock", "review", "mixed_weak", "custom"];

/// (round type, default title, focus instruction for the examiner, default question types)
pub const DEFAULT_SEQUENCE: [(&str, &str, &str, &[&str]); 6] = [
    ("definitions", "Definitions & concepts", "definitions and core concepts: precise meaning, key terms, components", &["written"]),
    ("comparisons", "Comparisons", "comparisons: similarities and differences between related concepts", &["written"]),
    ("lists", "Lists, rules & procedures", "multi-part lists, rules, frameworks and step-by-step procedures, including exceptions", &["written"]),
    ("cases", "Cases & examples", "cases and examples from the material: what happened, why it matters, which concept applies", &["case", "written"]),
    ("application", "Application scenarios", "applying concepts to new scenarios and calculations similar to the material", &["case", "calculation", "written"]),
    ("mock", "Cumulative mock", "a cumulative mock examination across the confirmed topics, mixing question types like the real exam", &["written", "mcq", "case"]),
];

pub fn focus_for(round_type: &str) -> &'static str {
    match round_type {
        "review" => "review of previously missed or flagged material, reworded so the same concept is tested independently",
        "mixed_weak" => "a mixed retest of weak topics, reworded so the same concepts are tested independently",
        "custom" => "the selected topics",
        t => DEFAULT_SEQUENCE.iter().find(|(k, ..)| *k == t).map(|(_, _, f, _)| *f).unwrap_or("the selected topics"),
    }
}

pub fn default_types(round_type: &str) -> Vec<String> {
    DEFAULT_SEQUENCE
        .iter()
        .find(|(k, ..)| *k == round_type)
        .map(|(_, _, _, t)| t.iter().map(|s| s.to_string()).collect())
        .unwrap_or_else(|| vec!["written".into()])
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RoundConfig {
    /// Questions to generate per batch.
    pub question_count: i64,
    /// Explicit topic selection; empty = all confirmed in-scope topics of the chapter (or course for mocks).
    pub topic_ids: Vec<String>,
    pub question_types: Vec<String>,
    /// Override of the course source policy for this round ("strict" | "exam_only" | "general").
    pub source_policy: Option<String>,
    pub difficulty: Option<i64>,
    pub max_points: f64,
}

impl Default for RoundConfig {
    fn default() -> Self {
        Self { question_count: 6, topic_ids: vec![], question_types: vec![], source_policy: None, difficulty: None, max_points: 4.0 }
    }
}

impl RoundConfig {
    pub fn validate(&self) -> AppResult<()> {
        if !(1..=20).contains(&self.question_count) {
            return Err(AppError::invalid("Choose between 1 and 20 questions per batch."));
        }
        if let Some(d) = self.difficulty {
            if !(1..=5).contains(&d) {
                return Err(AppError::invalid("Difficulty must be 1–5."));
            }
        }
        if let Some(p) = &self.source_policy {
            if !matches!(p.as_str(), "strict" | "exam_only" | "general") {
                return Err(AppError::invalid("Unknown source policy."));
            }
        }
        for t in &self.question_types {
            if !crate::domain::ai_contracts::QUESTION_TYPES.contains(&t.as_str()) {
                return Err(AppError::invalid("Unknown question type."));
            }
        }
        if !(self.max_points >= 1.0 && self.max_points <= 20.0) {
            return Err(AppError::invalid("Points per question must be 1–20."));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundSummary {
    pub id: String,
    pub course_id: String,
    pub chapter_id: Option<String>,
    pub chapter_name: Option<String>,
    pub round_type: String,
    pub title: String,
    pub sequence_no: i64,
    pub status: String,
    pub config: RoundConfig,
    /// Primary questions (follow-ups excluded).
    pub total: i64,
    /// Primary questions with a graded attempt in this round.
    pub attempted: i64,
    /// Of those, answered independently (latest attempt in this round).
    pub independent: i64,
    pub skipped: i64,
    pub cursor_question_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub completed_at: Option<i64>,
}

fn summary_row(c: &Connection, id: &str) -> AppResult<RoundSummary> {
    let mut s = c
        .query_row(
            "SELECT r.id, r.course_id, r.chapter_id, ch.name, r.round_type, r.title, r.sequence_no, r.status, r.config_json,
                    r.cursor_question_id, r.created_at, r.updated_at, r.completed_at
             FROM study_round r LEFT JOIN chapter ch ON ch.id = r.chapter_id WHERE r.id = ?1 AND r.archived_at IS NULL",
            [id],
            |r| {
                let cfg: String = r.get(8)?;
                Ok(RoundSummary {
                    id: r.get(0)?,
                    course_id: r.get(1)?,
                    chapter_id: r.get(2)?,
                    chapter_name: r.get(3)?,
                    round_type: r.get(4)?,
                    title: r.get(5)?,
                    sequence_no: r.get(6)?,
                    status: r.get(7)?,
                    config: serde_json::from_str(&cfg).unwrap_or_default(),
                    cursor_question_id: r.get(9)?,
                    created_at: r.get(10)?,
                    updated_at: r.get(11)?,
                    completed_at: r.get(12)?,
                    total: 0,
                    attempted: 0,
                    independent: 0,
                    skipped: 0,
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::not_found("Round"))?;
    let (total, skipped): (i64, i64) = c.query_row(
        "SELECT count(*), coalesce(sum(state = 'skipped'), 0) FROM round_item WHERE round_id = ?1 AND follow_up_of IS NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (attempted, independent): (i64, i64) = c.query_row(
        "SELECT count(*), coalesce(sum(latest.independent), 0) FROM (
            SELECT ri.question_id,
                   (SELECT a.independent FROM question_attempt a WHERE a.round_id = ri.round_id AND a.question_id = ri.question_id
                      AND a.status = 'evaluated' ORDER BY a.submitted_at DESC, a.id DESC LIMIT 1) AS independent
            FROM round_item ri WHERE ri.round_id = ?1 AND ri.follow_up_of IS NULL) latest
         WHERE latest.independent IS NOT NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    s.total = total;
    s.skipped = skipped;
    s.attempted = attempted;
    s.independent = independent;
    Ok(s)
}

pub fn get(db: &Db, id: &str) -> AppResult<RoundSummary> {
    db.with(|c| summary_row(c, id))
}

pub fn get_conn(c: &Connection, id: &str) -> AppResult<RoundSummary> {
    summary_row(c, id)
}

pub fn list(db: &Db, course_id: &str, chapter_id: Option<&str>) -> AppResult<Vec<RoundSummary>> {
    db.with(|c| {
        ensure_course_exists(c, course_id)?;
        let mut st = c.prepare(
            "SELECT id FROM study_round WHERE course_id = ?1 AND archived_at IS NULL AND (?2 IS NULL OR chapter_id = ?2)
             ORDER BY chapter_id IS NULL, (SELECT sort_order FROM chapter WHERE id = study_round.chapter_id), sequence_no, created_at",
        )?;
        let ids: Vec<String> = st.query_map(params![course_id, chapter_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        ids.iter().map(|id| summary_row(c, id)).collect()
    })
}

/// Confirmed in-scope topics a round draws from.
pub fn round_topics(c: &Connection, round: &RoundSummary) -> AppResult<Vec<(String, String)>> {
    let all: Vec<(String, String, Option<String>)> = {
        let mut st = c.prepare(
            "SELECT id, title, chapter_id FROM topic WHERE course_id = ?1 AND archived_at IS NULL
               AND inventory_status = 'confirmed' AND scope = 'in_scope' ORDER BY sort_order, created_at",
        )?;
        let v = st.query_map([&round.course_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<Vec<_>, _>>()?;
        v
    };
    if !round.config.topic_ids.is_empty() {
        return Ok(all.into_iter().filter(|(id, ..)| round.config.topic_ids.contains(id)).map(|(i, t, _)| (i, t)).collect());
    }
    let whole_course = round.chapter_id.is_none() || round.round_type == "mock";
    Ok(all
        .into_iter()
        .filter(|(_, _, ch)| whole_course || ch.as_deref() == round.chapter_id.as_deref())
        .map(|(i, t, _)| (i, t))
        .collect())
}

fn require_inventory(c: &Connection, course_id: &str, chapter_id: Option<&str>) -> AppResult<()> {
    let n: i64 = c.query_row(
        "SELECT count(*) FROM topic WHERE course_id = ?1 AND archived_at IS NULL AND inventory_status = 'confirmed' AND scope = 'in_scope'
           AND (?2 IS NULL OR chapter_id = ?2)",
        params![course_id, chapter_id],
        |r| r.get(0),
    )?;
    if n == 0 {
        return Err(AppError::invalid(
            "Practice needs a confirmed topic list. Add or confirm topics in Chapters & Materials first, so coverage can be measured honestly.",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundInput {
    pub chapter_id: Option<String>,
    pub round_type: String,
    pub title: Option<String>,
    pub config: Option<RoundConfig>,
}

pub fn create(db: &Db, clock: &dyn Clock, course_id: &str, input: RoundInput) -> AppResult<String> {
    if !ROUND_TYPES.contains(&input.round_type.as_str()) {
        return Err(AppError::invalid("Unknown round type."));
    }
    let mut cfg = input.config.unwrap_or_default();
    if cfg.question_types.is_empty() {
        cfg.question_types = default_types(&input.round_type);
    }
    cfg.validate()?;
    let id = new_id();
    db.tx(|tx| {
        ensure_course_exists(tx, course_id)?;
        if let Some(ch) = &input.chapter_id {
            ensure_chapter_in_course(tx, ch, course_id)?;
        }
        let scope_chapter = if input.round_type == "mock" { None } else { input.chapter_id.as_deref() };
        if !matches!(input.round_type.as_str(), "review") {
            require_inventory(tx, course_id, scope_chapter)?;
        }
        for t in &cfg.topic_ids {
            crate::services::courses::ensure_topic_in_course(tx, t, course_id)?;
        }
        let title = input
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_SEQUENCE.iter().find(|(k, ..)| *k == input.round_type).map(|(_, t, ..)| t.to_string()).unwrap_or_else(|| "Custom round".into()));
        let seq: i64 = tx.query_row(
            "SELECT COALESCE(max(sequence_no), 0) + 1 FROM study_round WHERE course_id = ?1 AND chapter_id IS ?2",
            params![course_id, input.chapter_id],
            |r| r.get(0),
        )?;
        let now = clock.now_ms();
        tx.execute(
            "INSERT INTO study_round(id, course_id, chapter_id, round_type, title, sequence_no, status, config_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'not_started', ?7, ?8, ?8)",
            params![id, course_id, input.chapter_id, input.round_type, title.trim(), seq, serde_json::to_string(&cfg)?, now],
        )?;
        Ok(())
    })?;
    Ok(id)
}

/// Create the default six-round sequence for a chapter (skips types that already exist).
pub fn create_default_plan(db: &Db, clock: &dyn Clock, course_id: &str, chapter_id: &str) -> AppResult<Vec<String>> {
    db.with(|c| {
        ensure_chapter_in_course(c, chapter_id, course_id)?;
        require_inventory(c, course_id, Some(chapter_id))
    })?;
    let existing: Vec<String> = db.with(|c| {
        let mut st = c.prepare("SELECT round_type FROM study_round WHERE course_id = ?1 AND chapter_id = ?2 AND archived_at IS NULL")?;
        let v = st.query_map(params![course_id, chapter_id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(v)
    })?;
    let mut ids = Vec::new();
    for (k, ..) in DEFAULT_SEQUENCE.iter() {
        if existing.iter().any(|e| e == k) {
            continue;
        }
        ids.push(create(db, clock, course_id, RoundInput { chapter_id: Some(chapter_id.into()), round_type: k.to_string(), title: None, config: None })?);
    }
    Ok(ids)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundPatch {
    pub title: Option<String>,
    pub config: Option<RoundConfig>,
}

pub fn update(db: &Db, clock: &dyn Clock, id: &str, patch: RoundPatch) -> AppResult<RoundSummary> {
    if let Some(c) = &patch.config {
        c.validate()?;
    }
    db.tx(|tx| {
        let r = summary_row(tx, id)?;
        if let Some(cfg) = &patch.config {
            for t in &cfg.topic_ids {
                crate::services::courses::ensure_topic_in_course(tx, t, &r.course_id)?;
            }
        }
        let title = patch.title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or(r.title);
        let cfg = patch.config.unwrap_or(r.config);
        tx.execute(
            "UPDATE study_round SET title = ?2, config_json = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, title, serde_json::to_string(&cfg)?, clock.now_ms()],
        )?;
        summary_row(tx, id)
    })
}

pub fn archive(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.with(|c| {
        let n = c.execute("UPDATE study_round SET archived_at = ?2, updated_at = ?2 WHERE id = ?1 AND archived_at IS NULL", params![id, clock.now_ms()])?;
        if n == 0 {
            return Err(AppError::not_found("Round"));
        }
        Ok(())
    })
}

pub fn pause(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.with(|c| {
        c.execute("UPDATE study_round SET status = 'paused', updated_at = ?2 WHERE id = ?1 AND status IN ('in_progress','not_started')", params![id, clock.now_ms()])?;
        Ok(())
    })
}

/// Review round from revision items: re-presents flagged/missed questions; items
/// that only name a topic become the round's topics for newly worded questions.
pub fn create_review(db: &Db, clock: &dyn Clock, course_id: &str, revision_item_ids: &[String]) -> AppResult<String> {
    if revision_item_ids.is_empty() {
        return Err(AppError::invalid("Choose at least one item to review."));
    }
    let (questions, topics) = db.with(|c| {
        let mut qs: Vec<String> = Vec::new();
        let mut ts: Vec<String> = Vec::new();
        for id in revision_item_ids {
            let (cid, q, t): (String, Option<String>, Option<String>) = c
                .query_row("SELECT course_id, question_id, topic_id FROM revision_item WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()?
                .ok_or_else(|| AppError::not_found("Revision item"))?;
            if cid != course_id {
                return Err(AppError::invalid("A selected item belongs to another course."));
            }
            match (q, t) {
                (Some(q), _) if !qs.contains(&q) => qs.push(q),
                (None, Some(t)) => {
                    // Prefer an existing question on the topic that was not asked most recently.
                    let existing: Option<String> = c
                        .query_row(
                            "SELECT q.id FROM question q JOIN question_topic qt ON qt.question_id = q.id
                             WHERE qt.topic_id = ?1 AND q.archived_at IS NULL AND q.course_id = ?2
                             ORDER BY (SELECT max(submitted_at) FROM question_attempt a WHERE a.question_id = q.id) ASC NULLS FIRST, q.created_at LIMIT 1",
                            params![t, course_id],
                            |r| r.get(0),
                        )
                        .optional()?;
                    match existing {
                        Some(q) if !qs.contains(&q) => qs.push(q),
                        _ => {
                            if !ts.contains(&t) {
                                ts.push(t)
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok((qs, ts))
    })?;
    let mut cfg = RoundConfig { topic_ids: topics, ..Default::default() };
    cfg.question_types = vec!["written".into()];
    let id = create(db, clock, course_id, RoundInput { chapter_id: None, round_type: "review".into(), title: Some("Review".into()), config: Some(cfg) })?;
    db.tx(|tx| {
        let now = clock.now_ms();
        for (i, q) in questions.iter().enumerate() {
            tx.execute(
                "INSERT OR IGNORE INTO round_item(round_id, question_id, ordinal, updated_at) VALUES (?1, ?2, ?3, ?4)",
                params![id, q, i as i64 + 1, now],
            )?;
        }
        Ok(())
    })?;
    Ok(id)
}

/// Mixed weak-topic round over topics currently at relearn / redo.
pub fn create_mixed_weak(db: &Db, clock: &dyn Clock, course_id: &str) -> AppResult<String> {
    let weak: Vec<String> = db.with(|c| {
        let mut st = c.prepare(
            "SELECT t.id FROM topic t JOIN mastery_record m ON m.subject_kind = 'topic' AND m.subject_id = t.id
             WHERE t.course_id = ?1 AND t.archived_at IS NULL AND t.inventory_status = 'confirmed' AND m.status IN ('relearn','redo')
             ORDER BY m.status = 'redo', m.updated_at",
        )?;
        let v = st.query_map([course_id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(v)
    })?;
    if weak.is_empty() {
        return Err(AppError::invalid("No weak topics right now — nothing is at Relearn or Redo."));
    }
    let cfg = RoundConfig { topic_ids: weak.into_iter().take(12).collect(), question_types: vec!["written".into()], ..Default::default() };
    create(db, clock, course_id, RoundInput { chapter_id: None, round_type: "mixed_weak".into(), title: Some("Mixed weak topics".into()), config: Some(cfg) })
}
