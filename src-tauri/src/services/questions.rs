//! Question generation and authoring (spec §6.3, §7.1).
//!
//! The provider only proposes questions. The backend scopes evidence to this
//! course and source policy, validates every question (`ai_contracts`), drops
//! exact duplicates, flags near-duplicates, issues its own ids and writes
//! everything in one transaction. A retried request never creates duplicates.

use crate::domain::ai_contracts::{
    normalize_text, screen_questions, validate_question, ChoiceDraft, Evidence, GeneratedQuestion, QuestionRules, RubricItemDraft, SourceRef, SCHEMA_VERSION,
};
use crate::domain::clock::{new_id, Clock};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::providers::ai::{with_retries, GenMeta, Provider, QuestionRequest};
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use crate::services::ai_context::{self, ContextRequest, Purpose};
use crate::services::rounds::{self, RoundSummary};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const MAX_POINTS_LIMIT: f64 = 20.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenerationOutcome {
    pub created: usize,
    pub rejected: usize,
    /// Plain-language reasons for rejected questions (first few).
    pub rejected_reasons: Vec<String>,
    pub near_duplicates: usize,
    pub is_demo: bool,
    pub provider: String,
    pub question_ids: Vec<String>,
}

fn existing_questions(c: &Connection, course_id: &str) -> AppResult<Vec<(String, String)>> {
    let mut st = c.prepare("SELECT id, text FROM question WHERE course_id = ?1 AND archived_at IS NULL")?;
    let v = st.query_map([course_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

fn round_policy(c: &Connection, r: &RoundSummary) -> AppResult<String> {
    if let Some(p) = &r.config.source_policy {
        return Ok(p.clone());
    }
    Ok(c.query_row("SELECT source_policy FROM course WHERE id = ?1", [&r.course_id], |x| x.get(0))?)
}

/// Insert a validated question into the round (next ordinal). Returns the new id.
#[allow(clippy::too_many_arguments)]
pub fn insert_question(
    c: &Connection,
    clock: &dyn Clock,
    round: &RoundSummary,
    q: &GeneratedQuestion,
    normalized: &str,
    evidence: &[Evidence],
    origin: &str,
    meta: Option<&GenMeta>,
    request_id: Option<&str>,
    follow_up_of: Option<&str>,
) -> AppResult<String> {
    let id = new_id();
    let now = clock.now_ms();
    let next_ordinal: i64 = c.query_row("SELECT COALESCE(max(ordinal), 0) + 1 FROM round_item WHERE round_id = ?1", [&round.id], |r| r.get(0))?;
    c.execute(
        "INSERT INTO question(id, course_id, round_id, ordinal, text, normalized_text, qtype, difficulty, max_points, choices_json,
                              correct_choice_ids_json, rationale, origin, provider, model, prompt_version, generation_request_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        params![
            id,
            round.course_id,
            round.id,
            next_ordinal,
            q.question_text.trim(),
            normalized,
            q.qtype,
            q.difficulty,
            q.max_points,
            q.choices.as_ref().map(serde_json::to_string).transpose()?,
            q.correct_choice_ids.as_ref().map(serde_json::to_string).transpose()?,
            q.rationale.trim(),
            origin,
            meta.map(|m| m.provider.clone()),
            meta.and_then(|m| m.model.clone()),
            meta.map(|m| m.prompt_version.clone()),
            request_id,
            now
        ],
    )?;
    for (i, r) in q.rubric_items.iter().enumerate() {
        c.execute(
            "INSERT INTO rubric_item(id, question_id, ordinal, expected, points, topic_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![new_id(), id, i as i64 + 1, r.expected.trim(), r.points, r.topic_id],
        )?;
    }
    for t in &q.topic_ids {
        c.execute("INSERT OR IGNORE INTO question_topic(question_id, topic_id) VALUES (?1, ?2)", params![id, t])?;
    }
    for s in &q.sources {
        if evidence.iter().any(|e| e.chunk_id == s.chunk_id) {
            c.execute(
                "INSERT OR IGNORE INTO question_source(question_id, chunk_id, document_version_id, page_index) VALUES (?1, ?2, ?3, ?4)",
                params![id, s.chunk_id, s.document_version_id, s.page_index],
            )?;
        }
    }
    c.execute(
        "INSERT INTO round_item(round_id, question_id, ordinal, follow_up_of, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![round.id, id, next_ordinal, follow_up_of, now],
    )?;
    c.execute("UPDATE study_round SET updated_at = ?2, status = CASE WHEN status = 'complete' THEN 'in_progress' ELSE status END, completed_at = NULL WHERE id = ?1", params![round.id, now])?;
    Ok(id)
}

/// Generate a batch of questions for a round through the active provider.
pub async fn generate_for_round(
    db: &Db,
    clock: &dyn Clock,
    provider: Provider,
    round_id: &str,
    count: Option<i64>,
    request_id: &str,
    cancel: &CancelFlag,
) -> AppResult<GenerationOutcome> {
    // Idempotency: a completed request returns its stored outcome.
    let journal: Option<(String, Option<String>)> =
        db.with(|c| Ok(c.query_row("SELECT state, result_ref FROM request_journal WHERE request_id = ?1", [request_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?))?;
    if let Some((state, result)) = &journal {
        if state == "completed" {
            if let Some(r) = result.as_deref().and_then(|j| serde_json::from_str::<GenerationOutcome>(j).ok()) {
                return Ok(r);
            }
        }
        // A crashed earlier run may have written questions before journaling completion.
        let ids: Vec<String> = db.with(|c| {
            let mut st = c.prepare("SELECT id FROM question WHERE generation_request_id = ?1")?;
            let v = st.query_map([request_id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
            Ok(v)
        })?;
        if !ids.is_empty() {
            let out = GenerationOutcome { created: ids.len(), rejected: 0, rejected_reasons: vec![], near_duplicates: 0, is_demo: provider.is_demo(), provider: if provider.is_demo() { "mock".into() } else { "chatgpt_plan".into() }, question_ids: ids };
            complete_journal(db, clock, request_id, &out)?;
            return Ok(out);
        }
    } else {
        db.with(|c| {
            c.execute(
                "INSERT INTO request_journal(request_id, operation, state, created_at) VALUES (?1, 'question_generate', 'pending', ?2)",
                params![request_id, clock.now_ms()],
            )?;
            Ok(())
        })?;
    }

    let round = rounds::get(db, round_id)?;
    let (topics, policy, existing) = db.with(|c| Ok((rounds::round_topics(c, &round)?, round_policy(c, &round)?, existing_questions(c, &round.course_id)?)))?;
    if topics.is_empty() {
        return Err(AppError::invalid("This round has no confirmed topics. Confirm topics in Chapters & Materials, or choose topics in the round settings."));
    }
    let chapter = if round.round_type == "mock" || round.round_type == "mixed_weak" || round.round_type == "review" { None } else { round.chapter_id.as_deref() };
    let query = topics.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" ");
    let mut req = ContextRequest::new(&round.course_id, Purpose::Questions);
    req.chapter_id = chapter;
    req.query = Some(&query);
    req.max_evidence = 10;
    req.char_budget = 24_000;
    // Retrieval fallback: chapter + topic query → course + topic query → representative
    // material (chapter, then course). Topic titles are often abbreviations the
    // material spells out, and documents are not always linked to a chapter.
    let (mut ctx, _) = ai_context::build(db, &req)?;
    for (ch, q) in [(None, Some(query.as_str())), (chapter, None), (None, None)] {
        if !ctx.evidence.is_empty() {
            break;
        }
        req.chapter_id = ch;
        req.query = q;
        ctx = ai_context::build(db, &req)?.0;
    }
    if round.config.source_policy.is_some() && round.config.source_policy.as_deref() != Some(ctx.policy.as_str()) {
        // Round-level override of the policy rules shown to the model.
        ctx.instructions.push_str(&format!("\nRound policy override: {}\n", ai_context::policy_rules(&policy)));
        ctx.policy = policy.clone();
    }
    if ctx.evidence.is_empty() {
        return Err(AppError::new(
            ErrorCode::SourceInsufficient,
            "There isn't enough processed material for these topics. Import the relevant slides or readings (and wait until they show Ready), then try again.",
        )
        .retryable(false));
    }
    let count = count.unwrap_or(round.config.question_count).clamp(1, 20) as usize;
    let types = if round.config.question_types.is_empty() { rounds::default_types(&round.round_type) } else { round.config.question_types.clone() };
    let qreq = QuestionRequest {
        request_id: request_id.to_string(),
        context: ctx.clone(),
        count,
        question_types: types,
        topics: topics.clone(),
        focus: rounds::focus_for(&round.round_type).to_string(),
        max_points: round.config.max_points,
        difficulty: round.config.difficulty,
        avoid: existing.iter().map(|(_, t)| t.clone()).rev().take(40).collect(),
    };
    let generated = with_retries(2, cancel, |_| provider.generate_questions(&qreq, cancel)).await?;

    let topic_ids: Vec<String> = db.with(|c| {
        let mut st = c.prepare("SELECT id FROM topic WHERE course_id = ?1 AND archived_at IS NULL")?;
        let v = st.query_map([&round.course_id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(v)
    })?;
    let rules = QuestionRules {
        evidence: &ctx.evidence,
        allowed_topic_ids: &topic_ids,
        require_examinable_source: policy != "general" && ctx.evidence.iter().any(|e| e.examinable),
        max_points_limit: MAX_POINTS_LIMIT,
    };
    // A question generated for a single-topic round targets that topic.
    let mut batch = generated.value.questions.clone();
    if topics.len() == 1 {
        for q in batch.iter_mut().filter(|q| q.topic_ids.is_empty()) {
            q.topic_ids = vec![topics[0].0.clone()];
        }
    }
    let (accepted, rejected) = screen_questions(&batch, &rules, &existing);
    let origin = if generated.meta.is_demo { "demo" } else { "ai" };
    let ids = db.tx(|tx| {
        let mut ids = Vec::new();
        for s in &accepted {
            ids.push(insert_question(tx, clock, &round, &s.question, &s.normalized_text, &ctx.evidence, origin, Some(&generated.meta), Some(request_id), None)?);
        }
        Ok(ids)
    })?;
    if ids.is_empty() && !rejected.is_empty() {
        let first = rejected[0].issues.first().map(|i| format!("{}: {}", i.field, i.problem)).unwrap_or_default();
        db.with(|c| {
            c.execute("UPDATE request_journal SET state = 'failed', completed_at = ?2 WHERE request_id = ?1", params![request_id, clock.now_ms()])?;
            Ok(())
        })?;
        return Err(AppError::new(ErrorCode::ProviderError, format!("None of the generated questions passed validation, so nothing was saved ({first}). Try again.")).retryable(true));
    }
    let out = GenerationOutcome {
        created: ids.len(),
        rejected: rejected.len(),
        rejected_reasons: rejected.iter().take(3).filter_map(|r| r.issues.first().map(|i| format!("{}: {}", i.field, i.problem))).collect(),
        near_duplicates: accepted.iter().filter(|a| a.near_duplicate_of.is_some()).count(),
        is_demo: generated.meta.is_demo,
        provider: generated.meta.provider.clone(),
        question_ids: ids,
    };
    complete_journal(db, clock, request_id, &out)?;
    Ok(out)
}

fn complete_journal(db: &Db, clock: &dyn Clock, request_id: &str, out: &GenerationOutcome) -> AppResult<()> {
    db.with(|c| {
        c.execute(
            "INSERT INTO request_journal(request_id, operation, state, result_ref, created_at, completed_at) VALUES (?1, 'question_generate', 'completed', ?2, ?3, ?3)
             ON CONFLICT(request_id) DO UPDATE SET state = 'completed', result_ref = excluded.result_ref, completed_at = excluded.completed_at",
            params![request_id, serde_json::to_string(out)?, clock.now_ms()],
        )?;
        Ok(())
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualRubricItem {
    pub expected: String,
    pub points: f64,
    pub topic_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualQuestionInput {
    pub text: String,
    pub qtype: String,
    pub rubric: Vec<ManualRubricItem>,
    #[serde(default)]
    pub choices: Vec<String>,
    /// Indexes into `choices` that are correct (mcq only).
    #[serde(default)]
    pub correct_choices: Vec<usize>,
    #[serde(default)]
    pub topic_ids: Vec<String>,
    #[serde(default)]
    pub rationale: String,
}

/// Author a question by hand (validated with the same contract; sources optional).
pub fn create_manual(db: &Db, clock: &dyn Clock, round_id: &str, input: ManualQuestionInput) -> AppResult<String> {
    let round = rounds::get(db, round_id)?;
    let max_points: f64 = input.rubric.iter().map(|r| r.points).sum();
    let ids = ["a", "b", "c", "d", "e", "f"];
    let choices: Vec<ChoiceDraft> = input.choices.iter().enumerate().take(6).map(|(i, t)| ChoiceDraft { id: ids[i].into(), text: t.clone() }).collect();
    let q = GeneratedQuestion {
        schema_version: SCHEMA_VERSION,
        question_text: input.text.clone(),
        qtype: input.qtype.clone(),
        topic_ids: input.topic_ids.clone(),
        difficulty: 3,
        max_points,
        rubric_items: input.rubric.iter().enumerate().map(|(i, r)| RubricItemDraft { id: format!("r{}", i + 1), expected: r.expected.clone(), points: r.points, topic_id: r.topic_id.clone() }).collect(),
        choices: if input.qtype == "mcq" { Some(choices.clone()) } else { None },
        correct_choice_ids: if input.qtype == "mcq" { Some(input.correct_choices.iter().filter_map(|i| choices.get(*i).map(|c| c.id.clone())).collect()) } else { None },
        sources: Vec::<SourceRef>::new(),
        rationale: input.rationale.clone(),
    };
    db.tx(|tx| {
        let topic_ids: Vec<String> = {
            let mut st = tx.prepare("SELECT id FROM topic WHERE course_id = ?1 AND archived_at IS NULL")?;
            let v = st.query_map([&round.course_id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
            v
        };
        let rules = QuestionRules { evidence: &[], allowed_topic_ids: &topic_ids, require_examinable_source: false, max_points_limit: MAX_POINTS_LIMIT };
        if let Err(issues) = validate_question(&q, &rules) {
            // Authored questions may be unsourced; everything else must hold.
            let blocking: Vec<_> = issues.into_iter().filter(|i| i.field != "sources").collect();
            if let Some(i) = blocking.first() {
                return Err(AppError::invalid(format!("{}: {}", i.field, i.problem)));
            }
        }
        let normalized = normalize_text(&q.question_text);
        let dup: Option<String> = tx
            .query_row("SELECT id FROM question WHERE course_id = ?1 AND normalized_text = ?2 AND archived_at IS NULL", params![round.course_id, normalized], |r| r.get(0))
            .optional()?;
        if dup.is_some() {
            return Err(AppError::conflict("This course already has a question with the same wording."));
        }
        insert_question(tx, clock, &round, &q, &normalized, &[], "manual", None, None, None)
    })
}

/// Add an existing question of the same course to a round (review rounds).
pub fn add_existing(db: &Db, clock: &dyn Clock, round_id: &str, question_id: &str) -> AppResult<()> {
    db.tx(|tx| {
        let round = rounds::get_conn(tx, round_id)?;
        let owner: Option<String> = tx.query_row("SELECT course_id FROM question WHERE id = ?1", [question_id], |r| r.get(0)).optional()?;
        match owner {
            Some(o) if o == round.course_id => {}
            Some(_) => return Err(AppError::invalid("That question belongs to another course.")),
            None => return Err(AppError::not_found("Question")),
        }
        let next: i64 = tx.query_row("SELECT COALESCE(max(ordinal), 0) + 1 FROM round_item WHERE round_id = ?1", [round_id], |r| r.get(0))?;
        tx.execute(
            "INSERT OR IGNORE INTO round_item(round_id, question_id, ordinal, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![round_id, question_id, next, clock.now_ms()],
        )?;
        Ok(())
    })
}
