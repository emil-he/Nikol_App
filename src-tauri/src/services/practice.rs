//! Practice: one question at a time (spec §7.2).
//!
//! State per round item: not_started → presenting → draft_answer → submitted →
//! evaluating → evaluated → complete (or skipped). Everything is persisted so a
//! round resumes at the exact question with its draft (T11).
//!
//! Answer secrecy: before submission (or an explicit reveal) the renderer only
//! receives [`PresentedQuestion`] without rubric text, correct choices or
//! rationale — the fields are absent from the DTO, not merely hidden.
//!
//! Grading: multiple choice and "I don't know" are graded locally and
//! deterministically. Written answers go to the provider; the result is
//! validated against the stored rubric and the supplied evidence before
//! anything is written. Errors never become zero grades (T05).

use crate::domain::ai_contracts::{validate_evaluation, ChoiceDraft, EvaluationDraft, Evidence, RubricItemDraft, RubricResult, RubricSpec, SourceRef, SCHEMA_VERSION};
use crate::domain::clock::{new_id, Clock};
use crate::domain::mastery::{classify, AttemptContext};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::providers::ai::{with_retries, EvaluationRequest, Provider};
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use crate::services::ai_context::{self, ContextRequest, Purpose};
use crate::services::mastery as mastery_svc;
use crate::services::revision;
use crate::services::rounds::{self, RoundSummary};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const LOCAL_PROVIDER: &str = "local";
const LOCAL_PROMPT: &str = "local-grader.v1";

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceView {
    pub id: String,
    /// Display key after shuffling: "A".."F".
    pub key: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceLabel {
    pub chunk_id: String,
    pub document_version_id: String,
    pub document_id: Option<String>,
    pub document_name: String,
    pub page_index: i64,
    pub page_label: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicRef {
    pub id: String,
    pub title: String,
    pub status: String,
    pub ambiguous: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RubricView {
    pub id: String,
    pub expected: String,
    pub points: f64,
}

/// Only sent after the student explicitly reveals the answer (assisted).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevealedAnswer {
    pub rubric: Vec<RubricView>,
    pub correct_choice_ids: Vec<String>,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptView {
    pub id: String,
    pub attempt_type: String,
    pub independent: bool,
    pub answer_text: String,
    pub choice_ids: Vec<String>,
    pub submitted_at: i64,
    pub status: String,
    pub score: Option<f64>,
    pub max_points: f64,
    /// Score after the student's latest correction (dispute), if any.
    pub corrected_score: Option<f64>,
    pub correction_reason: Option<String>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RubricResultView {
    pub rubric_item_id: String,
    pub expected: String,
    pub points: f64,
    pub awarded_points: f64,
    /// Awarded after the student's correction, if one exists.
    pub corrected_points: Option<f64>,
    /// "awarded" | "partial" | "missing"
    pub verdict: String,
    pub evidence_from_answer: String,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationView {
    pub rubric_results: Vec<RubricResultView>,
    pub missing_elements: Vec<String>,
    pub feedback: String,
    pub correct_answer: String,
    pub simple_explanation: String,
    pub example: String,
    pub correct_choice_ids: Vec<String>,
    pub rationale: String,
    pub sources: Vec<SourceLabel>,
    pub suggested_follow_up: Option<String>,
    pub confidence: Option<String>,
    pub provider: String,
    pub model: Option<String>,
    pub is_demo: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptResult {
    pub attempt: AttemptView,
    pub evaluation: EvaluationView,
    /// Question-level mastery after this attempt.
    pub question_status: String,
}

/// What the renderer may see of a question in the current round.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresentedQuestion {
    pub round_id: String,
    pub question_id: String,
    /// 1-based position among primary questions (follow-ups share their parent's).
    pub position: i64,
    pub follow_up_of: Option<String>,
    pub text: String,
    pub qtype: String,
    pub max_points: f64,
    pub difficulty: Option<i64>,
    pub choices: Vec<ChoiceView>,
    pub sources: Vec<SourceLabel>,
    pub topics: Vec<TopicRef>,
    pub origin: String,
    pub is_demo: bool,
    pub state: String,
    pub draft_answer: String,
    pub draft_choice_ids: Vec<String>,
    pub draft_saved_at: Option<i64>,
    pub hint_used: bool,
    pub hint_text: Option<String>,
    pub answer_revealed: bool,
    pub correction: bool,
    pub flagged: bool,
    /// Present only after an explicit reveal.
    pub revealed: Option<RevealedAnswer>,
    /// Present only once evaluated.
    pub result: Option<AttemptResult>,
    /// The attempt being graded or whose grading failed (for Retry/Cancel).
    pub pending_attempt: Option<AttemptView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemBrief {
    pub question_id: String,
    pub position: i64,
    pub follow_up_of: Option<String>,
    pub state: String,
    pub independent: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CourseBrief {
    pub id: String,
    pub code: String,
    pub title: String,
    pub color: String,
    pub source_policy: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeSession {
    pub round: RoundSummary,
    pub course: CourseBrief,
    pub policy: String,
    pub items: Vec<ItemBrief>,
    pub current: Option<PresentedQuestion>,
    /// True when the session continued a round that was already under way.
    pub resumed: bool,
}

// ---------------------------------------------------------------------------
// Loading helpers
// ---------------------------------------------------------------------------

struct QuestionRow {
    id: String,
    course_id: String,
    text: String,
    qtype: String,
    difficulty: Option<i64>,
    max_points: f64,
    choices: Vec<ChoiceDraft>,
    correct: Vec<String>,
    rationale: String,
    origin: String,
}

fn load_question(c: &Connection, id: &str) -> AppResult<QuestionRow> {
    c.query_row(
        "SELECT id, course_id, text, qtype, difficulty, max_points, choices_json, correct_choice_ids_json, rationale, origin FROM question WHERE id = ?1",
        [id],
        |r| {
            let ch: Option<String> = r.get(6)?;
            let co: Option<String> = r.get(7)?;
            Ok(QuestionRow {
                id: r.get(0)?,
                course_id: r.get(1)?,
                text: r.get(2)?,
                qtype: r.get(3)?,
                difficulty: r.get(4)?,
                max_points: r.get(5)?,
                choices: ch.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
                correct: co.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
                rationale: r.get(8)?,
                origin: r.get(9)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("Question"))
}

fn rubric(c: &Connection, question_id: &str) -> AppResult<Vec<(String, String, f64, Option<String>)>> {
    let mut st = c.prepare("SELECT id, expected, points, topic_id FROM rubric_item WHERE question_id = ?1 ORDER BY ordinal")?;
    let v = st.query_map([question_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

fn sources(c: &Connection, question_id: &str) -> AppResult<Vec<SourceLabel>> {
    let mut st = c.prepare(
        "SELECT qs.chunk_id, qs.document_version_id, qs.page_index, dv.document_id, d.display_name, ch.display_label,
                (d.deleted_at IS NULL AND dv.purged_at IS NULL)
         FROM question_source qs
         LEFT JOIN document_version dv ON dv.id = qs.document_version_id
         LEFT JOIN document d ON d.id = dv.document_id
         LEFT JOIN document_chunk ch ON ch.id = qs.chunk_id
         WHERE qs.question_id = ?1 ORDER BY qs.page_index",
    )?;
    let v = st
        .query_map([question_id], |r| {
            Ok(SourceLabel {
                chunk_id: r.get(0)?,
                document_version_id: r.get(1)?,
                page_index: r.get(2)?,
                document_id: r.get(3)?,
                document_name: r.get::<_, Option<String>>(4)?.unwrap_or_else(|| "Unavailable document".into()),
                page_label: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                available: r.get::<_, Option<i64>>(6)?.unwrap_or(0) != 0,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

fn source_labels_for(c: &Connection, refs: &[SourceRef]) -> AppResult<Vec<SourceLabel>> {
    let mut out = Vec::new();
    for s in refs {
        let row: Option<(Option<String>, Option<String>, Option<String>, Option<i64>)> = c
            .query_row(
                "SELECT dv.document_id, d.display_name, ch.display_label, (d.deleted_at IS NULL AND dv.purged_at IS NULL)
                 FROM document_chunk ch JOIN document_version dv ON dv.id = ch.version_id JOIN document d ON d.id = dv.document_id WHERE ch.id = ?1",
                [&s.chunk_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let (doc_id, name, label, ok) = row.unwrap_or((None, None, None, Some(0)));
        out.push(SourceLabel {
            chunk_id: s.chunk_id.clone(),
            document_version_id: s.document_version_id.clone(),
            document_id: doc_id,
            document_name: name.unwrap_or_else(|| "Unavailable document".into()),
            page_index: s.page_index,
            page_label: label.unwrap_or_default(),
            available: ok.unwrap_or(0) != 0,
        });
    }
    Ok(out)
}

fn topics(c: &Connection, question_id: &str) -> AppResult<Vec<TopicRef>> {
    let mut st = c.prepare(
        "SELECT t.id, t.title, COALESCE(m.status, 'not_tested'), COALESCE(m.ambiguous, 0) FROM topic t
         LEFT JOIN mastery_record m ON m.subject_kind = 'topic' AND m.subject_id = t.id
         WHERE t.id IN (SELECT topic_id FROM question_topic WHERE question_id = ?1
                        UNION SELECT topic_id FROM rubric_item WHERE question_id = ?1 AND topic_id IS NOT NULL)
         ORDER BY t.title",
    )?;
    let v = st
        .query_map([question_id], |r| Ok(TopicRef { id: r.get(0)?, title: r.get(1)?, status: r.get(2)?, ambiguous: r.get::<_, i64>(3)? != 0 }))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

/// Deterministic per-attempt shuffle (seeded by a stable string), recorded on the item.
pub fn shuffled_order(ids: &[String], seed: &str) -> Vec<String> {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut v = ids.to_vec();
    for i in (1..v.len()).rev() {
        h ^= h << 13;
        h ^= h >> 7;
        h ^= h << 17;
        let j = (h % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
    v
}

struct ItemRow {
    ordinal: i64,
    follow_up_of: Option<String>,
    state: String,
    draft_answer: String,
    draft_choice_ids: Vec<String>,
    choice_order: Option<Vec<String>>,
    hint_used: bool,
    hint_text: Option<String>,
    answer_revealed: bool,
    correction: bool,
    current_attempt_id: Option<String>,
    draft_saved_at: Option<i64>,
}

fn load_item(c: &Connection, round_id: &str, question_id: &str) -> AppResult<ItemRow> {
    c.query_row(
        "SELECT ordinal, follow_up_of, state, draft_answer, draft_choice_ids_json, choice_order_json, hint_used, hint_text,
                answer_revealed, correction, current_attempt_id, draft_saved_at
         FROM round_item WHERE round_id = ?1 AND question_id = ?2",
        params![round_id, question_id],
        |r| {
            let dc: Option<String> = r.get(4)?;
            let co: Option<String> = r.get(5)?;
            Ok(ItemRow {
                ordinal: r.get(0)?,
                follow_up_of: r.get(1)?,
                state: r.get(2)?,
                draft_answer: r.get(3)?,
                draft_choice_ids: dc.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
                choice_order: co.and_then(|j| serde_json::from_str(&j).ok()),
                hint_used: r.get::<_, i64>(6)? != 0,
                hint_text: r.get(7)?,
                answer_revealed: r.get::<_, i64>(8)? != 0,
                correction: r.get::<_, i64>(9)? != 0,
                current_attempt_id: r.get(10)?,
                draft_saved_at: r.get(11)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("Question in this round"))
}

fn attempt_view(c: &Connection, attempt_id: &str) -> AppResult<AttemptView> {
    c.query_row(
        "SELECT a.id, a.attempt_type, a.independent, a.answer_text, a.choice_ids_json, a.submitted_at, a.status, a.score, a.max_points,
                a.error_code, a.error_message,
                (SELECT o.new_score FROM grade_override o WHERE o.attempt_id = a.id ORDER BY o.created_at DESC, o.id DESC LIMIT 1),
                (SELECT o.reason FROM grade_override o WHERE o.attempt_id = a.id ORDER BY o.created_at DESC, o.id DESC LIMIT 1)
         FROM question_attempt a WHERE a.id = ?1",
        [attempt_id],
        |r| {
            let ch: Option<String> = r.get(4)?;
            Ok(AttemptView {
                id: r.get(0)?,
                attempt_type: r.get(1)?,
                independent: r.get::<_, i64>(2)? != 0,
                answer_text: r.get(3)?,
                choice_ids: ch.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
                submitted_at: r.get(5)?,
                status: r.get(6)?,
                score: r.get(7)?,
                max_points: r.get(8)?,
                error_code: r.get(9)?,
                error_message: r.get(10)?,
                corrected_score: r.get(11)?,
                correction_reason: r.get(12)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("Attempt"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredResult {
    rubric_item_id: String,
    awarded_points: f64,
    #[serde(default)]
    evidence_from_answer: String,
    #[serde(default)]
    explanation: String,
}

fn result_for(c: &Connection, q: &QuestionRow, attempt_id: &str) -> AppResult<Option<AttemptResult>> {
    let attempt = attempt_view(c, attempt_id)?;
    if attempt.status != "evaluated" {
        return Ok(None);
    }
    let row: Option<(String, String, String, String, String, String, String, Option<String>, Option<String>, String, Option<String>, i64)> = c
        .query_row(
            "SELECT rubric_results_json, missing_elements_json, feedback, correct_answer, simple_explanation, example, sources_json,
                    suggested_follow_up, confidence, provider, model, is_demo FROM evaluation WHERE attempt_id = ?1",
            [attempt_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?)),
        )
        .optional()?;
    let Some((results_json, missing_json, feedback, correct_answer, simple, example, sources_json, follow, confidence, provider, model, is_demo)) = row else {
        return Ok(None);
    };
    let stored: Vec<StoredResult> = serde_json::from_str(&results_json).unwrap_or_default();
    let overrides: Vec<mastery_svc::RubricOverride> = c
        .query_row(
            "SELECT rubric_overrides_json FROM grade_override WHERE attempt_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 1",
            [attempt_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default();
    let rubric_rows = rubric(c, &q.id)?;
    let rubric_results = rubric_rows
        .iter()
        .map(|(id, expected, points, _)| {
            let s = stored.iter().find(|s| &s.rubric_item_id == id);
            let awarded = s.map(|s| s.awarded_points).unwrap_or(0.0).clamp(0.0, *points);
            let corrected = overrides.iter().find(|o| &o.rubric_item_id == id).map(|o| o.points);
            let eff = corrected.unwrap_or(awarded);
            RubricResultView {
                rubric_item_id: id.clone(),
                expected: expected.clone(),
                points: *points,
                awarded_points: awarded,
                corrected_points: corrected,
                verdict: if eff + 1e-9 >= *points { "awarded" } else if eff > 1e-9 { "partial" } else { "missing" }.into(),
                evidence_from_answer: s.map(|s| s.evidence_from_answer.clone()).unwrap_or_default(),
                explanation: s.map(|s| s.explanation.clone()).unwrap_or_default(),
            }
        })
        .collect();
    let refs: Vec<SourceRef> = serde_json::from_str(&sources_json).unwrap_or_default();
    let question_status: String = c
        .query_row("SELECT status FROM mastery_record WHERE subject_kind = 'question' AND subject_id = ?1", [&q.id], |r| r.get(0))
        .optional()?
        .unwrap_or_else(|| "not_tested".into());
    Ok(Some(AttemptResult {
        evaluation: EvaluationView {
            rubric_results,
            missing_elements: serde_json::from_str(&missing_json).unwrap_or_default(),
            feedback,
            correct_answer,
            simple_explanation: simple,
            example,
            correct_choice_ids: q.correct.clone(),
            rationale: q.rationale.clone(),
            sources: source_labels_for(c, &refs)?,
            suggested_follow_up: follow,
            confidence,
            provider,
            model,
            is_demo: is_demo != 0,
        },
        attempt,
        question_status,
    }))
}

fn present(c: &Connection, round_id: &str, question_id: &str) -> AppResult<PresentedQuestion> {
    let q = load_question(c, question_id)?;
    let item = load_item(c, round_id, question_id)?;
    let position: i64 = match &item.follow_up_of {
        Some(parent) => c.query_row(
            "SELECT count(*) FROM round_item WHERE round_id = ?1 AND follow_up_of IS NULL AND ordinal <= (SELECT ordinal FROM round_item WHERE round_id = ?1 AND question_id = ?2)",
            params![round_id, parent],
            |r| r.get(0),
        )?,
        None => c.query_row(
            "SELECT count(*) FROM round_item WHERE round_id = ?1 AND follow_up_of IS NULL AND ordinal <= ?2",
            params![round_id, item.ordinal],
            |r| r.get(0),
        )?,
    };
    let order = item.choice_order.clone().unwrap_or_else(|| q.choices.iter().map(|c| c.id.clone()).collect());
    let keys = ["A", "B", "C", "D", "E", "F"];
    let choices = order
        .iter()
        .enumerate()
        .filter_map(|(i, id)| q.choices.iter().find(|c| &c.id == id).map(|c| ChoiceView { id: c.id.clone(), key: keys.get(i).unwrap_or(&"?").to_string(), text: c.text.clone() }))
        .collect();
    let (result, pending) = match &item.current_attempt_id {
        Some(a) => {
            let r = result_for(c, &q, a)?;
            let pending = if r.is_none() { Some(attempt_view(c, a)?) } else { None };
            (r, pending)
        }
        None => (None, None),
    };
    let revealed = if item.answer_revealed && result.is_none() {
        Some(RevealedAnswer {
            rubric: rubric(c, &q.id)?.into_iter().map(|(id, expected, points, _)| RubricView { id, expected, points }).collect(),
            correct_choice_ids: q.correct.clone(),
            rationale: q.rationale.clone(),
        })
    } else {
        None
    };
    Ok(PresentedQuestion {
        round_id: round_id.into(),
        question_id: q.id.clone(),
        position,
        follow_up_of: item.follow_up_of,
        text: q.text,
        qtype: q.qtype,
        max_points: q.max_points,
        difficulty: q.difficulty,
        choices,
        sources: sources(c, question_id)?,
        topics: topics(c, question_id)?,
        is_demo: q.origin == "demo",
        origin: q.origin,
        state: item.state,
        draft_answer: item.draft_answer,
        draft_choice_ids: item.draft_choice_ids,
        draft_saved_at: item.draft_saved_at,
        hint_used: item.hint_used,
        hint_text: item.hint_text,
        answer_revealed: item.answer_revealed,
        correction: item.correction,
        flagged: revision::is_flagged(c, question_id)?,
        revealed,
        result,
        pending_attempt: pending,
    })
}

fn items(c: &Connection, round_id: &str) -> AppResult<Vec<ItemBrief>> {
    let mut st = c.prepare(
        "SELECT ri.question_id, ri.follow_up_of, ri.state, ri.ordinal,
                (SELECT a.independent FROM question_attempt a WHERE a.round_id = ri.round_id AND a.question_id = ri.question_id
                   AND a.status = 'evaluated' ORDER BY a.submitted_at DESC, a.id DESC LIMIT 1)
         FROM round_item ri WHERE ri.round_id = ?1 ORDER BY ri.ordinal",
    )?;
    let rows: Vec<(String, Option<String>, String, i64, Option<i64>)> =
        st.query_map([round_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_, _>>()?;
    let mut pos = 0;
    let mut out = Vec::new();
    for (qid, fu, state, _, ind) in rows {
        if fu.is_none() {
            pos += 1;
        }
        out.push(ItemBrief { question_id: qid, position: pos, follow_up_of: fu, state, independent: ind.map(|v| v != 0) });
    }
    Ok(out)
}

/// The item to show: the cursor if still open, else the next unfinished item
/// (pending follow-ups before later questions).
fn next_open(c: &Connection, round_id: &str) -> AppResult<Option<String>> {
    Ok(c
        .query_row(
            "SELECT question_id FROM round_item WHERE round_id = ?1 AND state NOT IN ('complete','skipped')
             ORDER BY (follow_up_of IS NULL), ordinal LIMIT 1",
            [round_id],
            |r| r.get(0),
        )
        .optional()?)
}

fn course_brief(c: &Connection, course_id: &str) -> AppResult<CourseBrief> {
    Ok(c.query_row("SELECT id, code, title, color, source_policy FROM course WHERE id = ?1", [course_id], |r| {
        Ok(CourseBrief { id: r.get(0)?, code: r.get(1)?, title: r.get(2)?, color: r.get(3)?, source_policy: r.get(4)? })
    })?)
}

fn session(c: &Connection, round_id: &str, current: Option<String>, resumed: bool) -> AppResult<PracticeSession> {
    let round = rounds::get_conn(c, round_id)?;
    let course = course_brief(c, &round.course_id)?;
    let policy = round.config.source_policy.clone().unwrap_or_else(|| course.source_policy.clone());
    let current = match current {
        Some(q) => Some(present(c, round_id, &q)?),
        None => None,
    };
    Ok(PracticeSession { items: items(c, round_id)?, round, course, policy, current, resumed })
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Open (or resume) a round at its exact cursor.
pub fn open(db: &Db, clock: &dyn Clock, round_id: &str) -> AppResult<PracticeSession> {
    db.tx(|tx| {
        let round = rounds::get_conn(tx, round_id)?;
        let cursor_open = match &round.cursor_question_id {
            Some(q) => tx
                .query_row("SELECT state FROM round_item WHERE round_id = ?1 AND question_id = ?2", params![round_id, q], |r| r.get::<_, String>(0))
                .optional()?
                .map(|s| s != "complete" && s != "skipped")
                .unwrap_or(false),
            None => false,
        };
        let resumed = round.cursor_question_id.is_some() && round.status != "not_started";
        let current = if cursor_open { round.cursor_question_id.clone() } else { next_open(tx, round_id)? };
        let now = clock.now_ms();
        if let Some(q) = &current {
            present_item(tx, clock, round_id, q)?;
            tx.execute(
                "UPDATE study_round SET cursor_question_id = ?2, status = CASE WHEN status IN ('not_started','paused') THEN 'in_progress' ELSE status END,
                        updated_at = ?3 WHERE id = ?1",
                params![round_id, q, now],
            )?;
        } else if round.total > 0 && round.status != "complete" {
            tx.execute("UPDATE study_round SET status = 'complete', completed_at = ?2, updated_at = ?2 WHERE id = ?1", params![round_id, now])?;
        }
        session(tx, round_id, current, resumed)
    })
}

/// Move a not-started item into `presenting` (records the MCQ order once).
fn present_item(c: &Connection, clock: &dyn Clock, round_id: &str, question_id: &str) -> AppResult<()> {
    let item = load_item(c, round_id, question_id)?;
    if item.state != "not_started" {
        return Ok(());
    }
    let q = load_question(c, question_id)?;
    let order = if q.choices.is_empty() {
        None
    } else {
        let ids: Vec<String> = q.choices.iter().map(|c| c.id.clone()).collect();
        Some(serde_json::to_string(&shuffled_order(&ids, &format!("{round_id}:{question_id}")))?)
    };
    let now = clock.now_ms();
    c.execute(
        "UPDATE round_item SET state = 'presenting', presented_at = ?3, choice_order_json = COALESCE(choice_order_json, ?4), updated_at = ?3
         WHERE round_id = ?1 AND question_id = ?2",
        params![round_id, question_id, now, order],
    )?;
    Ok(())
}

pub fn goto(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str) -> AppResult<PracticeSession> {
    db.tx(|tx| {
        load_item(tx, round_id, question_id)?;
        present_item(tx, clock, round_id, question_id)?;
        tx.execute("UPDATE study_round SET cursor_question_id = ?2, updated_at = ?3 WHERE id = ?1", params![round_id, question_id, clock.now_ms()])?;
        session(tx, round_id, Some(question_id.into()), false)
    })
}

fn ensure_answerable(item: &ItemRow) -> AppResult<()> {
    if !matches!(item.state.as_str(), "not_started" | "presenting" | "draft_answer" | "submitted") {
        return Err(AppError::conflict("This question has already been answered. Use Next question, or Try again for a correction attempt."));
    }
    Ok(())
}

/// Persist the draft (autosave). Returns the commit timestamp shown as "Draft saved".
pub fn save_draft(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str, answer: &str, choice_ids: &[String]) -> AppResult<i64> {
    if answer.chars().count() > 20_000 {
        return Err(AppError::invalid("Answers are limited to 20,000 characters."));
    }
    db.tx(|tx| {
        let item = load_item(tx, round_id, question_id)?;
        if !matches!(item.state.as_str(), "not_started" | "presenting" | "draft_answer") {
            return Ok(item.draft_saved_at.unwrap_or(0));
        }
        let now = clock.now_ms();
        tx.execute(
            "UPDATE round_item SET draft_answer = ?3, draft_choice_ids_json = ?4, state = 'draft_answer', draft_saved_at = ?5, updated_at = ?5
             WHERE round_id = ?1 AND question_id = ?2",
            params![round_id, question_id, answer, serde_json::to_string(choice_ids)?, now],
        )?;
        Ok(now)
    })
}

/// A hint makes this attempt assisted. The hint points at the source and topic,
/// never at the answer itself.
pub fn hint(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str) -> AppResult<PresentedQuestion> {
    db.tx(|tx| {
        let item = load_item(tx, round_id, question_id)?;
        ensure_answerable(&item)?;
        let srcs = sources(tx, question_id)?;
        let tps = topics(tx, question_id)?;
        let rub = rubric(tx, question_id)?;
        let mut parts = Vec::new();
        if let Some(t) = tps.first() {
            parts.push(format!("This is about “{}”.", t.title));
        }
        if let Some(s) = srcs.iter().find(|s| s.available) {
            parts.push(format!("Look again at {}{}.", s.document_name, if s.page_label.is_empty() { String::new() } else { format!(", p. {}", s.page_label) }));
        }
        parts.push(format!("A full answer covers {} point{}.", rub.len(), if rub.len() == 1 { "" } else { "s" }));
        let text = parts.join(" ");
        tx.execute(
            "UPDATE round_item SET hint_used = 1, hint_text = ?3, updated_at = ?4 WHERE round_id = ?1 AND question_id = ?2",
            params![round_id, question_id, text, clock.now_ms()],
        )?;
        present(tx, round_id, question_id)
    })
}

/// Reveal the expected answer before submitting (e.g. to save it to a cheat
/// sheet). The attempt then counts as assisted.
pub fn reveal(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str) -> AppResult<PresentedQuestion> {
    db.tx(|tx| {
        load_item(tx, round_id, question_id)?;
        tx.execute(
            "UPDATE round_item SET answer_revealed = 1, updated_at = ?3 WHERE round_id = ?1 AND question_id = ?2",
            params![round_id, question_id, clock.now_ms()],
        )?;
        present(tx, round_id, question_id)
    })
}

pub fn skip(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str) -> AppResult<PracticeSession> {
    db.tx(|tx| {
        let item = load_item(tx, round_id, question_id)?;
        if matches!(item.state.as_str(), "evaluating") {
            return Err(AppError::conflict("This answer is being graded."));
        }
        if item.state != "evaluated" && item.state != "complete" {
            tx.execute("UPDATE round_item SET state = 'skipped', updated_at = ?3 WHERE round_id = ?1 AND question_id = ?2", params![round_id, question_id, clock.now_ms()])?;
        }
        advance(tx, clock, round_id)
    })
}

/// Mark the current evaluated item complete and move to the next open one.
pub fn next(db: &Db, clock: &dyn Clock, round_id: &str) -> AppResult<PracticeSession> {
    db.tx(|tx| {
        let cursor: Option<String> = tx.query_row("SELECT cursor_question_id FROM study_round WHERE id = ?1", [round_id], |r| r.get(0)).optional()?.flatten();
        if let Some(q) = cursor {
            tx.execute(
                "UPDATE round_item SET state = 'complete', updated_at = ?3 WHERE round_id = ?1 AND question_id = ?2 AND state = 'evaluated'",
                params![round_id, q, clock.now_ms()],
            )?;
        }
        advance(tx, clock, round_id)
    })
}

fn advance(c: &Connection, clock: &dyn Clock, round_id: &str) -> AppResult<PracticeSession> {
    let now = clock.now_ms();
    let next = next_open(c, round_id)?;
    match &next {
        Some(q) => {
            present_item(c, clock, round_id, q)?;
            c.execute("UPDATE study_round SET cursor_question_id = ?2, updated_at = ?3 WHERE id = ?1", params![round_id, q, now])?;
        }
        None => {
            c.execute(
                "UPDATE study_round SET status = 'complete', completed_at = COALESCE(completed_at, ?2), cursor_question_id = NULL, updated_at = ?2 WHERE id = ?1",
                params![round_id, now],
            )?;
        }
    }
    session(c, round_id, next, false)
}

/// Re-answer right after feedback (counts as an immediate correction, not independent).
pub fn try_again(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str) -> AppResult<PresentedQuestion> {
    db.tx(|tx| {
        let item = load_item(tx, round_id, question_id)?;
        if item.state != "evaluated" && item.state != "complete" {
            return Err(AppError::conflict("You can try again after the answer has been graded."));
        }
        tx.execute(
            "UPDATE round_item SET state = 'presenting', correction = 1, draft_answer = '', draft_choice_ids_json = NULL, current_attempt_id = NULL,
                    draft_saved_at = NULL, updated_at = ?3 WHERE round_id = ?1 AND question_id = ?2",
            params![round_id, question_id, clock.now_ms()],
        )?;
        tx.execute("UPDATE study_round SET cursor_question_id = ?2 WHERE id = ?1", params![round_id, question_id])?;
        present(tx, round_id, question_id)
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitInput {
    pub answer: String,
    #[serde(default)]
    pub choice_ids: Vec<String>,
    #[serde(default)]
    pub i_dont_know: bool,
    pub request_id: String,
}

/// Record the attempt (idempotent per request id) and mark it evaluating.
/// Returns the attempt id; grading happens in [`evaluate`].
pub fn begin_submit(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str, input: &SubmitInput) -> AppResult<String> {
    db.tx(|tx| {
        if let Some(existing) = tx.query_row("SELECT id FROM question_attempt WHERE request_id = ?1", [&input.request_id], |r| r.get::<_, String>(0)).optional()? {
            return Ok(existing);
        }
        let item = load_item(tx, round_id, question_id)?;
        ensure_answerable(&item)?;
        let q = load_question(tx, question_id)?;
        let round = rounds::get_conn(tx, round_id)?;
        if !input.i_dont_know {
            if q.qtype == "mcq" {
                if input.choice_ids.is_empty() {
                    return Err(AppError::invalid("Choose an option before submitting."));
                }
                if input.choice_ids.iter().any(|c| !q.choices.iter().any(|x| &x.id == c)) {
                    return Err(AppError::invalid("Unknown option."));
                }
            } else if input.answer.trim().is_empty() {
                return Err(AppError::invalid("Write an answer before submitting, or choose “I don't know”."));
            }
        }
        if input.answer.chars().count() > 20_000 {
            return Err(AppError::invalid("Answers are limited to 20,000 characters."));
        }
        let now = clock.now_ms();
        let last_q: Option<i64> = tx.query_row(
            "SELECT max(submitted_at) FROM question_attempt WHERE question_id = ?1 AND status = 'evaluated'",
            [question_id],
            |r| r.get(0),
        )?;
        let last_topics: Option<i64> = tx.query_row(
            "SELECT max(a.submitted_at) FROM question_attempt a WHERE a.status = 'evaluated' AND a.question_id IN (
                SELECT question_id FROM question_topic WHERE topic_id IN (SELECT topic_id FROM question_topic WHERE question_id = ?1))",
            [question_id],
            |r| r.get(0),
        )?;
        let ctx = AttemptContext {
            i_dont_know: input.i_dont_know,
            hint_used: item.hint_used,
            answer_revealed: item.answer_revealed,
            correction: item.correction,
            follow_up: item.follow_up_of.is_some(),
            last_on_question_ms: last_q,
            last_on_topics_ms: last_topics,
            round_type: round.round_type.clone(),
            now_ms: now,
        };
        let (attempt_type, independent) = classify(&ctx);
        let mut assistance = Vec::new();
        if item.hint_used {
            assistance.push(serde_json::json!({ "kind": "hint", "text": item.hint_text }));
        }
        if item.answer_revealed {
            assistance.push(serde_json::json!({ "kind": "answer_revealed" }));
        }
        if item.correction {
            assistance.push(serde_json::json!({ "kind": "after_feedback" }));
        }
        if item.follow_up_of.is_some() {
            assistance.push(serde_json::json!({ "kind": "follow_up" }));
        }
        let id = new_id();
        tx.execute(
            "INSERT INTO question_attempt(id, question_id, course_id, round_id, attempt_type, independent, answer_text, choice_ids_json,
                                          choice_order_json, assistance_json, started_at, submitted_at, status, max_points, request_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'evaluating', ?13, ?14)",
            params![
                id,
                question_id,
                q.course_id,
                round_id,
                attempt_type,
                independent as i64,
                if input.i_dont_know { "" } else { input.answer.as_str() },
                serde_json::to_string(&input.choice_ids)?,
                item.choice_order.as_ref().map(serde_json::to_string).transpose()?,
                serde_json::to_string(&assistance)?,
                tx.query_row("SELECT presented_at FROM round_item WHERE round_id = ?1 AND question_id = ?2", params![round_id, question_id], |r| r.get::<_, Option<i64>>(0))?,
                now,
                q.max_points,
                input.request_id
            ],
        )?;
        tx.execute(
            "UPDATE round_item SET state = 'evaluating', current_attempt_id = ?3, draft_answer = ?4, draft_choice_ids_json = ?5, updated_at = ?6
             WHERE round_id = ?1 AND question_id = ?2",
            params![round_id, question_id, id, input.answer, serde_json::to_string(&input.choice_ids)?, now],
        )?;
        tx.execute("UPDATE study_round SET cursor_question_id = ?2, updated_at = ?3 WHERE id = ?1", params![round_id, question_id, now])?;
        Ok(id)
    })
}

struct AttemptCtx {
    question: QuestionRow,
    round_id: Option<String>,
    attempt_type: String,
    answer: String,
    choice_ids: Vec<String>,
    status: String,
}

fn attempt_ctx(c: &Connection, attempt_id: &str) -> AppResult<AttemptCtx> {
    let (qid, round_id, attempt_type, answer, choices, status): (String, Option<String>, String, String, Option<String>, String) = c
        .query_row(
            "SELECT question_id, round_id, attempt_type, answer_text, choice_ids_json, status FROM question_attempt WHERE id = ?1",
            [attempt_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::not_found("Attempt"))?;
    Ok(AttemptCtx {
        question: load_question(c, &qid)?,
        round_id,
        attempt_type,
        answer,
        choice_ids: choices.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
        status,
    })
}

struct Graded {
    draft: EvaluationDraft,
    provider: String,
    model: Option<String>,
    prompt_version: String,
    is_demo: bool,
}

fn local_grade(c: &Connection, a: &AttemptCtx) -> AppResult<Graded> {
    let rub = rubric(c, &a.question.id)?;
    let q = &a.question;
    let srcs: Vec<SourceRef> = sources(c, &q.id)?.into_iter().map(|s| SourceRef { document_version_id: s.document_version_id, chunk_id: s.chunk_id, page_index: s.page_index }).collect();
    let (results, feedback, correct_answer) = if a.attempt_type == "i_dont_know" {
        (
            rub.iter().map(|(id, ..)| RubricResult { rubric_item_id: id.clone(), awarded_points: 0.0, evidence_from_answer: String::new(), explanation: "Marked as “I don't know”.".into() }).collect::<Vec<_>>(),
            "Recorded as “I don't know” — that's useful information. This topic goes into your revision queue.".to_string(),
            if q.qtype == "mcq" { correct_choice_text(q) } else { rub.iter().map(|(_, e, ..)| e.clone()).collect::<Vec<_>>().join("\n") },
        )
    } else {
        let mut sel = a.choice_ids.clone();
        let mut cor = q.correct.clone();
        sel.sort();
        cor.sort();
        let right = !sel.is_empty() && sel == cor;
        (
            rub.iter()
                .map(|(id, _, pts, _)| RubricResult {
                    rubric_item_id: id.clone(),
                    awarded_points: if right { *pts } else { 0.0 },
                    evidence_from_answer: String::new(),
                    explanation: if right { "Correct option selected.".into() } else { "A different option was selected.".into() },
                })
                .collect(),
            if right { "Correct.".to_string() } else { "Not quite — compare your choice with the correct option below.".to_string() },
            correct_choice_text(q),
        )
    };
    Ok(Graded {
        draft: EvaluationDraft {
            schema_version: SCHEMA_VERSION,
            rubric_results: results,
            missing_elements: vec![],
            feedback,
            correct_answer,
            // Demo rationales are provenance text, not explanations.
            simple_explanation: if q.origin == "demo" { String::new() } else { q.rationale.clone() },
            example: String::new(),
            sources: srcs,
            suggested_follow_up: None,
            confidence: "high".into(),
        },
        provider: LOCAL_PROVIDER.into(),
        model: None,
        prompt_version: LOCAL_PROMPT.into(),
        is_demo: false,
    })
}

fn correct_choice_text(q: &QuestionRow) -> String {
    q.choices.iter().filter(|c| q.correct.contains(&c.id)).map(|c| c.text.clone()).collect::<Vec<_>>().join("\n")
}

/// Grade an attempt. Idempotent: an already-evaluated attempt is returned as is;
/// a failed or interrupted one is graded again. Validation failures and provider
/// errors leave no grade behind (T05).
pub async fn evaluate(db: &Db, clock: &dyn Clock, provider: Provider, attempt_id: &str, cancel: &CancelFlag) -> AppResult<()> {
    let a = db.with(|c| attempt_ctx(c, attempt_id))?;
    if a.status == "evaluated" {
        return Ok(());
    }
    // Only a submitted answer that is still awaiting a grade may be graded (review M1):
    // a cancelled attempt was withdrawn by the user and must never become evidence.
    ensure_gradable(&a.status)?;
    let graded = if a.attempt_type == "i_dont_know" || a.question.qtype == "mcq" {
        db.with(|c| local_grade(c, &a))
    } else {
        grade_with_provider(db, provider, attempt_id, &a, cancel).await
    };
    match graded {
        Ok(g) => db.tx(|tx| finish(tx, clock, attempt_id, &a, g)),
        Err(e) => {
            let code = serde_json::to_value(e.code).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_else(|| "provider_error".into());
            let msg = e.message.clone();
            db.with(|c| {
                let now = clock.now_ms();
                let status = if e.code == ErrorCode::Cancelled { "cancelled" } else { "failed" };
                c.execute(
                    "UPDATE question_attempt SET status = ?2, error_code = ?3, error_message = ?4
                     WHERE id = ?1 AND status IN ('submitted','evaluating','failed')",
                    params![attempt_id, status, code, msg],
                )?;
                if let Some(r) = &a.round_id {
                    let state = if e.code == ErrorCode::Cancelled { "draft_answer" } else { "submitted" };
                    c.execute(
                        "UPDATE round_item SET state = ?3, current_attempt_id = CASE WHEN ?3 = 'draft_answer' THEN NULL ELSE current_attempt_id END, updated_at = ?4
                         WHERE round_id = ?1 AND question_id = ?2 AND current_attempt_id = ?5",
                        params![r, a.question.id, state, now, attempt_id],
                    )?;
                }
                Ok(())
            })?;
            Err(e)
        }
    }
}

async fn grade_with_provider(db: &Db, provider: Provider, attempt_id: &str, a: &AttemptCtx, cancel: &CancelFlag) -> AppResult<Graded> {
    let (rub, pinned) = db.with(|c| {
        let rub = rubric(c, &a.question.id)?;
        let pinned: Vec<String> = sources(c, &a.question.id)?.into_iter().map(|s| s.chunk_id).collect();
        Ok((rub, pinned))
    })?;
    let mut req = ContextRequest::new(&a.question.course_id, Purpose::Grading);
    req.query = Some(&a.question.text);
    req.pinned_chunk_ids = pinned.clone();
    req.max_evidence = pinned.len().max(4);
    req.char_budget = 16_000;
    let (ctx, _) = ai_context::build(db, &req)?;
    let evidence: Vec<Evidence> = ctx.evidence.clone();
    let ereq = EvaluationRequest {
        request_id: format!("grade-{attempt_id}"),
        context: ctx,
        question_text: a.question.text.clone(),
        question_type: a.question.qtype.clone(),
        rubric: rub.iter().map(|(id, e, p, t)| RubricItemDraft { id: id.clone(), expected: e.clone(), points: *p, topic_id: t.clone() }).collect(),
        choices: a.question.choices.clone(),
        correct_choice_ids: a.question.correct.clone(),
        answer_text: a.answer.clone(),
        selected_choice_ids: a.choice_ids.clone(),
        max_points: a.question.max_points,
    };
    let out = with_retries(2, cancel, |_| provider.evaluate_answer(&ereq, cancel)).await?;
    let specs: Vec<RubricSpec> = rub.iter().map(|(id, _, p, _)| RubricSpec { id: id.clone(), points: *p }).collect();
    if let Err(issues) = validate_evaluation(&out.value, &specs, &evidence) {
        let first = issues.first().map(|i| format!("{}: {}", i.field, i.problem)).unwrap_or_default();
        tracing::warn!(attempt = attempt_id, "rejected evaluation: {first}");
        return Err(AppError::new(ErrorCode::ProviderError, format!("The grader's answer didn't pass validation, so no grade was recorded ({first}). Try again.")).retryable(true));
    }
    Ok(Graded { draft: out.value, provider: out.meta.provider, model: out.meta.model, prompt_version: out.meta.prompt_version, is_demo: out.meta.is_demo })
}

/// Attempt statuses from which a grade may be recorded.
fn ensure_gradable(status: &str) -> AppResult<()> {
    if matches!(status, "submitted" | "evaluating" | "failed") {
        Ok(())
    } else {
        Err(AppError::conflict("This answer was withdrawn before it was graded, so no grade was recorded."))
    }
}

fn finish(c: &Connection, clock: &dyn Clock, attempt_id: &str, a: &AttemptCtx, g: Graded) -> AppResult<()> {
    // Re-read inside the transaction: the user may have cancelled while the grader ran.
    let status: String = c.query_row("SELECT status FROM question_attempt WHERE id = ?1", [attempt_id], |r| r.get(0))?;
    if status == "evaluated" {
        return Ok(());
    }
    ensure_gradable(&status)?;
    // Backend-computed score from bounded awards (never the model's total).
    let rub = rubric(c, &a.question.id)?;
    let mut total = 0.0;
    for (id, _, pts, _) in &rub {
        let aw = g.draft.rubric_results.iter().find(|r| &r.rubric_item_id == id).map(|r| r.awarded_points).unwrap_or(0.0);
        total += aw.clamp(0.0, *pts);
    }
    let score = ((total.min(a.question.max_points)) * 1000.0).round() / 1000.0;
    let now = clock.now_ms();
    c.execute(
        "INSERT INTO evaluation(id, attempt_id, rubric_results_json, missing_elements_json, feedback, correct_answer, simple_explanation, example,
                                sources_json, suggested_follow_up, confidence, provider, model, prompt_version, is_demo, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            new_id(),
            attempt_id,
            serde_json::to_string(&g.draft.rubric_results)?,
            serde_json::to_string(&g.draft.missing_elements)?,
            g.draft.feedback,
            g.draft.correct_answer,
            g.draft.simple_explanation,
            g.draft.example,
            serde_json::to_string(&g.draft.sources)?,
            g.draft.suggested_follow_up,
            g.draft.confidence,
            g.provider,
            g.model,
            g.prompt_version,
            g.is_demo as i64,
            now
        ],
    )?;
    c.execute(
        "UPDATE question_attempt SET status = 'evaluated', score = ?2, error_code = NULL, error_message = NULL WHERE id = ?1",
        params![attempt_id, score],
    )?;
    if let Some(r) = &a.round_id {
        c.execute(
            "UPDATE round_item SET state = 'evaluated', correction = 0, updated_at = ?3
             WHERE round_id = ?1 AND question_id = ?2 AND current_attempt_id = ?4",
            params![r, a.question.id, now, attempt_id],
        )?;
    }
    apply_learning(c, clock, &a.question.course_id, &a.question.id, attempt_id)?;
    Ok(())
}

/// Update question + topic mastery and the automatic revision queue after a
/// graded (or corrected) attempt.
fn apply_learning(c: &Connection, clock: &dyn Clock, course_id: &str, question_id: &str, attempt_id: &str) -> AppResult<()> {
    let independent: bool = c.query_row("SELECT independent FROM question_attempt WHERE id = ?1", [attempt_id], |r| r.get::<_, i64>(0))? != 0;
    let qc = mastery_svc::recompute_question(c, clock, course_id, question_id, Some(attempt_id))?;
    let mut changed = qc.from != qc.to;
    let topics = mastery_svc::affected_topics(c, question_id)?;
    if topics.is_empty() {
        changed |= revision::apply_auto(c, clock, course_id, None, Some(question_id), qc.to, !independent)?;
    }
    for t in topics {
        let ch = mastery_svc::recompute_topic(c, clock, course_id, &t, Some(attempt_id))?;
        changed |= ch.from != ch.to;
        changed |= revision::apply_auto(c, clock, course_id, Some(&t), None, ch.to, !independent)?;
    }
    if changed {
        crate::services::planning_revision::bump(c, "practice results changed revision workload")?;
    }
    Ok(())
}

/// Cancel a grading in progress: the answer goes back to an editable draft.
pub fn cancel_pending(db: &Db, clock: &dyn Clock, attempt_id: &str) -> AppResult<()> {
    db.with(|c| {
        let a = attempt_ctx(c, attempt_id)?;
        if a.status == "evaluated" {
            return Err(AppError::conflict("This answer has already been graded."));
        }
        c.execute("UPDATE question_attempt SET status = 'cancelled' WHERE id = ?1", [attempt_id])?;
        if let Some(r) = &a.round_id {
            c.execute(
                "UPDATE round_item SET state = 'draft_answer', current_attempt_id = NULL, updated_at = ?3 WHERE round_id = ?1 AND question_id = ?2 AND current_attempt_id = ?4",
                params![r, a.question.id, clock.now_ms(), attempt_id],
            )?;
        }
        Ok(())
    })
}

pub fn presented(db: &Db, round_id: &str, question_id: &str) -> AppResult<PresentedQuestion> {
    db.with(|c| present(c, round_id, question_id))
}

/// Create a follow-up from the feedback: targets the rubric elements that were
/// not fully awarded, cites the same sources, and is answered right after
/// feedback (immediate correction — never independent evidence).
pub fn follow_up(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str) -> AppResult<PracticeSession> {
    db.tx(|tx| {
        let item = load_item(tx, round_id, question_id)?;
        let attempt = item.current_attempt_id.clone().ok_or_else(|| AppError::conflict("Answer the question first."))?;
        let q = load_question(tx, question_id)?;
        let res = result_for(tx, &q, &attempt)?.ok_or_else(|| AppError::conflict("Wait for the grade first."))?;
        let existing: Option<String> = tx.query_row("SELECT question_id FROM round_item WHERE round_id = ?1 AND follow_up_of = ?2", params![round_id, question_id], |r| r.get(0)).optional()?;
        if let Some(f) = existing {
            tx.execute("UPDATE study_round SET cursor_question_id = ?2 WHERE id = ?1", params![round_id, f])?;
            present_item(tx, clock, round_id, &f)?;
            return session(tx, round_id, Some(f), false);
        }
        let missing: Vec<&RubricResultView> = res.evaluation.rubric_results.iter().filter(|r| r.verdict != "awarded").collect();
        if missing.is_empty() {
            return Err(AppError::conflict("Every rubric point was awarded — there's nothing to follow up."));
        }
        let rub = rubric(tx, question_id)?;
        let prompt = res
            .evaluation
            .suggested_follow_up
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Follow-up: {}", missing.iter().map(|m| m.expected.clone()).collect::<Vec<_>>().join("; ")));
        let srcs: Vec<SourceRef> = sources(tx, question_id)?.into_iter().map(|s| SourceRef { document_version_id: s.document_version_id, chunk_id: s.chunk_id, page_index: s.page_index }).collect();
        let topic_ids: Vec<String> = topics(tx, question_id)?.into_iter().map(|t| t.id).collect();
        let fq = crate::domain::ai_contracts::GeneratedQuestion {
            schema_version: SCHEMA_VERSION,
            question_text: prompt.clone(),
            qtype: "written".into(),
            topic_ids,
            difficulty: q.difficulty.unwrap_or(2).clamp(1, 5),
            max_points: missing.iter().map(|m| m.points).sum(),
            rubric_items: missing
                .iter()
                .enumerate()
                .map(|(i, m)| RubricItemDraft {
                    id: format!("r{}", i + 1),
                    expected: m.expected.clone(),
                    points: m.points,
                    topic_id: rub.iter().find(|r| r.0 == m.rubric_item_id).and_then(|r| r.3.clone()),
                })
                .collect(),
            choices: None,
            correct_choice_ids: None,
            sources: srcs,
            rationale: format!("Follow-up to: {}", q.text.chars().take(200).collect::<String>()),
        };
        let round = rounds::get_conn(tx, round_id)?;
        // Follow-up wording may repeat across rounds; make the stored key unique per parent.
        let normalized = format!("{} followup {}", crate::domain::ai_contracts::normalize_text(&prompt), question_id);
        let evidence: Vec<Evidence> = fq
            .sources
            .iter()
            .map(|s| Evidence { label: String::new(), chunk_id: s.chunk_id.clone(), document_version_id: s.document_version_id.clone(), document_id: String::new(), document_name: String::new(), page_index: s.page_index, page_label: String::new(), examinable: true, text: String::new() })
            .collect();
        let origin = if q.origin == "demo" { "demo" } else if q.origin == "manual" { "manual" } else { "ai" };
        let fid = crate::services::questions::insert_question(tx, clock, &round, &fq, &normalized, &evidence, origin, None, None, Some(question_id))?;
        tx.execute("UPDATE question SET round_id = ?2 WHERE id = ?1", params![fid, round_id])?;
        tx.execute(
            "UPDATE round_item SET ordinal = (SELECT ordinal FROM round_item WHERE round_id = ?1 AND question_id = ?2) WHERE round_id = ?1 AND question_id = ?3",
            params![round_id, question_id, fid],
        )?;
        tx.execute(
            "UPDATE round_item SET state = 'complete', updated_at = ?3 WHERE round_id = ?1 AND question_id = ?2 AND state = 'evaluated'",
            params![round_id, question_id, clock.now_ms()],
        )?;
        present_item(tx, clock, round_id, &fid)?;
        tx.execute("UPDATE study_round SET cursor_question_id = ?2 WHERE id = ?1", params![round_id, fid])?;
        session(tx, round_id, Some(fid), false)
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisputeInput {
    pub reason: String,
    pub rubric_overrides: Vec<mastery_svc::RubricOverride>,
}

/// Student correction of a grade: appends an override (the original stays
/// visible) and recomputes mastery/revision from the corrected score.
pub fn dispute(db: &Db, clock: &dyn Clock, attempt_id: &str, input: DisputeInput) -> AppResult<()> {
    if input.reason.trim().is_empty() {
        return Err(AppError::invalid("Say why the grade should change."));
    }
    db.tx(|tx| {
        let a = attempt_ctx(tx, attempt_id)?;
        if a.status != "evaluated" {
            return Err(AppError::conflict("Only graded answers can be corrected."));
        }
        let rub = rubric(tx, &a.question.id)?;
        // Previous effective award per item: the grader's award, overlaid by every earlier
        // correction in order (review L1: an item omitted now keeps its earlier correction).
        let res: String = tx.query_row("SELECT rubric_results_json FROM evaluation WHERE attempt_id = ?1", [attempt_id], |r| r.get(0))?;
        let stored: Vec<StoredResult> = serde_json::from_str(&res).unwrap_or_default();
        let mut effective: std::collections::HashMap<String, f64> =
            rub.iter().map(|(id, _, pts, _)| (id.clone(), stored.iter().find(|s| &s.rubric_item_id == id).map(|s| s.awarded_points).unwrap_or(0.0).clamp(0.0, *pts))).collect();
        {
            let mut st = tx.prepare("SELECT rubric_overrides_json FROM grade_override WHERE attempt_id = ?1 ORDER BY created_at, id")?;
            let earlier: Vec<String> = st.query_map([attempt_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            for j in earlier {
                for o in serde_json::from_str::<Vec<mastery_svc::RubricOverride>>(&j).unwrap_or_default() {
                    if let Some(v) = effective.get_mut(&o.rubric_item_id) {
                        *v = o.points;
                    }
                }
            }
        }
        let mut total = 0.0;
        let mut full: Vec<serde_json::Value> = Vec::new();
        for (id, _, pts, _) in &rub {
            let v = match input.rubric_overrides.iter().find(|o| &o.rubric_item_id == id) {
                Some(o) => {
                    if !(o.points.is_finite() && o.points >= 0.0 && o.points <= pts + 1e-9) {
                        return Err(AppError::invalid(format!("Points for a rubric item must be between 0 and {pts}.")));
                    }
                    o.points
                }
                None => effective.get(id).copied().unwrap_or(0.0),
            };
            total += v;
            full.push(serde_json::json!({ "rubricItemId": id, "points": v }));
        }
        for o in &input.rubric_overrides {
            if !rub.iter().any(|r| r.0 == o.rubric_item_id) {
                return Err(AppError::invalid("Unknown rubric item."));
            }
        }
        let previous: Option<f64> = tx.query_row(
            "SELECT COALESCE((SELECT new_score FROM grade_override WHERE attempt_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 1), score) FROM question_attempt WHERE id = ?1",
            [attempt_id],
            |r| r.get(0),
        )?;
        // Store the full effective map so readers that take only the latest override
        // (mastery) see every item's current value.
        let overrides_json = serde_json::to_string(&full)?;
        tx.execute(
            "INSERT INTO grade_override(id, attempt_id, previous_score, new_score, rubric_overrides_json, reason, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![new_id(), attempt_id, previous, (total * 1000.0).round() / 1000.0, overrides_json, input.reason.trim(), clock.now_ms()],
        )?;
        apply_learning(tx, clock, &a.question.course_id, &a.question.id, attempt_id)
    })
}

/// Attempt history for a question (all rounds), newest first.
pub fn history(db: &Db, question_id: &str) -> AppResult<Vec<AttemptView>> {
    db.with(|c| {
        let mut st = c.prepare("SELECT id FROM question_attempt WHERE question_id = ?1 ORDER BY submitted_at DESC, id DESC")?;
        let ids: Vec<String> = st.query_map([question_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        ids.iter().map(|id| attempt_view(c, id)).collect()
    })
}

/// Resume target for the course overview: most recently active unfinished round.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeTarget {
    pub round: RoundSummary,
    pub position: i64,
    pub has_draft: bool,
}

pub fn resume_target(db: &Db, course_id: &str) -> AppResult<Option<ResumeTarget>> {
    db.with(|c| {
        let id: Option<String> = c
            .query_row(
                "SELECT id FROM study_round WHERE course_id = ?1 AND archived_at IS NULL AND status IN ('in_progress','paused') ORDER BY updated_at DESC LIMIT 1",
                [course_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(id) = id else { return Ok(None) };
        let round = rounds::get_conn(c, &id)?;
        let (position, has_draft) = match &round.cursor_question_id {
            Some(q) => {
                let p = present(c, &id, q)?;
                (p.position, !p.draft_answer.trim().is_empty() || !p.draft_choice_ids.is_empty())
            }
            None => (round.attempted + 1, false),
        };
        Ok(Some(ResumeTarget { round, position, has_draft }))
    })
}

/// Test seam for review M1: capture a grade before the user cancels, commit it after,
/// reproducing a provider response that lands late.
#[cfg(test)]
pub(crate) struct LateGrade(AttemptCtx, Graded);

#[cfg(test)]
pub(crate) fn prepare_late_grade_for_test(db: &Db, attempt_id: &str) -> AppResult<LateGrade> {
    let a = db.with(|c| attempt_ctx(c, attempt_id))?;
    let rub = db.with(|c| rubric(c, &a.question.id))?;
    let draft = EvaluationDraft {
        schema_version: 1,
        rubric_results: rub
            .iter()
            .map(|(id, _, p, _)| crate::domain::ai_contracts::RubricResult { rubric_item_id: id.clone(), awarded_points: *p, evidence_from_answer: String::new(), explanation: String::new() })
            .collect(),
        missing_elements: vec![],
        feedback: String::new(),
        correct_answer: String::new(),
        simple_explanation: String::new(),
        example: String::new(),
        sources: vec![],
        suggested_follow_up: None,
        confidence: "high".into(),
    };
    Ok(LateGrade(a, Graded { draft, provider: "mock".into(), model: None, prompt_version: "test".into(), is_demo: true }))
}

#[cfg(test)]
pub(crate) fn commit_late_grade_for_test(db: &Db, clock: &dyn Clock, attempt_id: &str, g: LateGrade) -> AppResult<()> {
    db.tx(|tx| finish(tx, clock, attempt_id, &g.0, g.1))
}
