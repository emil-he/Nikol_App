//! Cheat sheets (spec §9): course/chapter sheets, entries with provenance,
//! idempotent saves (T10), duplicate detection with explicit merge/keep-both,
//! placeholder entries that never contain an answer before submission,
//! non-destructive derived views, AI suggestions (preview-first) and Markdown export.

use crate::domain::ai_contracts::{validate_cheat_entry, SourceRef};
use crate::domain::clock::{new_id, Clock};
use crate::domain::rich_text::{markdown_to_html, normalize_key, sanitize_html, text_to_html, to_markdown, to_plain_text};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::providers::ai::{CheatRequest, Provider};
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use crate::services::ai_context::{self, ContextRequest, Purpose};
use crate::services::courses::{ensure_chapter_in_course, ensure_course_exists, ensure_topic_in_course};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

pub const CATEGORIES: [&str; 9] = ["definition", "comparison", "list", "procedure", "formula", "case", "explanation", "mnemonic", "custom"];
const ORIGINS: [&str; 6] = ["user", "ai_feedback", "chat", "question", "question_placeholder", "correct_answer"];

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheatSheet {
    pub id: String,
    pub course_id: String,
    pub course_code: String,
    pub course_color: String,
    pub chapter_id: Option<String>,
    pub chapter_name: Option<String>,
    pub title: String,
    pub is_course_sheet: bool,
    pub entry_count: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceDisplay {
    pub document_version_id: String,
    pub chunk_id: String,
    pub page_index: i64,
    pub document_name: Option<String>,
    pub page_label: Option<String>,
    /// False when the document or version was permanently removed.
    pub available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheatEntry {
    pub id: String,
    pub sheet_id: String,
    pub course_id: String,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub topic_title: Option<String>,
    pub topic_mastery: Option<String>,
    pub category: String,
    pub title: String,
    pub body_html: String,
    pub body_text: String,
    pub pinned: bool,
    pub sort_order: i64,
    pub sources: Vec<SourceDisplay>,
    pub origin: String,
    pub origin_question_id: Option<String>,
    pub origin_attempt_id: Option<String>,
    pub origin_message_id: Option<String>,
    pub is_demo: bool,
    pub edited: bool,
    pub edit_version: i64,
    pub is_placeholder: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Unsaved entry content shown in the preview/editor before saving.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CheatDraft {
    pub course_id: String,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    pub category: String,
    pub title: String,
    pub body_html: String,
    pub sources: Vec<SourceRef>,
    pub origin: String,
    pub origin_question_id: Option<String>,
    pub origin_attempt_id: Option<String>,
    pub origin_message_id: Option<String>,
    pub is_demo: bool,
    /// AI-generated text must be previewed (and may be edited) before saving.
    pub requires_preview: bool,
    pub provider: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum DraftSource {
    /// `mode`: "placeholder" (never contains the answer) or "with_answer".
    Question { course_id: String, question_id: String, attempt_id: Option<String>, mode: String },
    Feedback { course_id: String, attempt_id: String },
    Chat { course_id: String, message_id: String, text: String },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInput {
    pub request_id: String,
    pub sheet_id: Option<String>,
    pub draft: CheatDraft,
    /// None = detect duplicates; "keep_both" = save even if a duplicate exists.
    pub duplicate_policy: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOutcome {
    /// "created" | "duplicate"
    pub status: String,
    pub entry: Option<CheatEntry>,
    pub existing: Option<CheatEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryUpdate {
    pub title: String,
    pub body_html: String,
    pub category: String,
    pub topic_id: Option<String>,
    pub chapter_id: Option<String>,
    pub sheet_id: Option<String>,
    /// Optimistic concurrency: the edit_version the editor started from.
    pub expected_version: i64,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EntryQuery {
    pub course_id: String,
    pub sheet_id: Option<String>,
    /// "all" | "chapters" | "weak" | "formulas" | "definitions" | "condensed"
    pub view: Option<String>,
    #[serde(default)]
    pub chapter_ids: Vec<String>,
    pub search: Option<String>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn clean_title(t: &str) -> AppResult<String> {
    let t = t.trim();
    if t.is_empty() {
        return Err(AppError::invalid("An entry needs a title."));
    }
    if t.chars().count() > 300 {
        return Err(AppError::invalid("Titles must be at most 300 characters."));
    }
    Ok(t.to_string())
}

/// Collapse whitespace, drop a trailing colon, and shorten at a word boundary with "…".
pub fn truncate_words(s: &str, max: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.trim_end_matches([':', ' ']).to_string();
    if s.chars().count() <= max {
        return s;
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    let at = cut.rfind(' ').filter(|&i| i > max / 2).unwrap_or(cut.len());
    format!("{}…", cut[..at].trim_end_matches([',', ';', ':', ' ', '-', '—']))
}

const QUESTION_TITLE_MAX: usize = 120;
const SHORT_TITLE_MAX: usize = 60;

/// The question is shown in the body only when the title couldn't hold all of it.
fn question_block_if_truncated(question: &str) -> String {
    let full = question.split_whitespace().collect::<Vec<_>>().join(" ");
    if truncate_words(&full, QUESTION_TITLE_MAX) == full.trim_end_matches([':', ' ']) {
        String::new()
    } else {
        question_block(question)
    }
}

fn validate_category(c: &str) -> AppResult<()> {
    if CATEGORIES.contains(&c) {
        Ok(())
    } else {
        Err(AppError::invalid("Unknown cheat-sheet category."))
    }
}

/// Map a topic concept type to the closest cheat-sheet category.
fn category_for_concept(concept: Option<&str>) -> String {
    match concept.unwrap_or("") {
        "definition" => "definition",
        "comparison" => "comparison",
        "list" | "framework" => "list",
        "procedure" => "procedure",
        "formula" | "graph" => "formula",
        "case" | "application" => "case",
        _ => "explanation",
    }
    .into()
}

fn owner_course(c: &Connection, table: &str, id: &str) -> AppResult<Option<String>> {
    let sql = format!("SELECT course_id FROM {table} WHERE id = ?1");
    Ok(c.query_row(&sql, [id], |r| r.get(0)).optional()?)
}

fn ensure_owned(c: &Connection, table: &str, id: &str, course_id: &str, what: &str) -> AppResult<()> {
    match owner_course(c, table, id)? {
        Some(o) if o == course_id => Ok(()),
        Some(_) => Err(AppError::invalid(format!("That {what} belongs to a different course."))),
        None => Err(AppError::not_found(what)),
    }
}

/// Validate that every cited chunk exists in this course and matches its version.
fn validate_sources(c: &Connection, course_id: &str, sources: &[SourceRef]) -> AppResult<()> {
    for s in sources {
        let row: Option<(String, String, i64)> = c
            .query_row("SELECT course_id, version_id, page_index FROM document_chunk WHERE id = ?1", [&s.chunk_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        match row {
            Some((cid, vid, _)) if cid == course_id && vid == s.document_version_id => {}
            Some((cid, _, _)) if cid != course_id => return Err(AppError::invalid("A cited source belongs to a different course.")),
            _ => return Err(AppError::invalid("A cited source could not be found in this course.")),
        }
    }
    Ok(())
}

fn source_display(c: &Connection, refs: &[SourceRef]) -> AppResult<Vec<SourceDisplay>> {
    let mut out = Vec::new();
    for s in refs {
        let meta: Option<(String, String)> = c
            .query_row(
                "SELECT d.display_name, ch.display_label FROM document_chunk ch
                 JOIN document_version v ON v.id = ch.version_id JOIN document d ON d.id = v.document_id
                 WHERE ch.id = ?1 AND d.deleted_at IS NULL AND v.purged_at IS NULL",
                [&s.chunk_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        out.push(SourceDisplay {
            document_version_id: s.document_version_id.clone(),
            chunk_id: s.chunk_id.clone(),
            page_index: s.page_index,
            available: meta.is_some(),
            document_name: meta.as_ref().map(|m| m.0.clone()),
            page_label: meta.map(|m| m.1),
        });
    }
    Ok(out)
}

const ENTRY_COLS: &str = "e.id, e.sheet_id, e.course_id, e.chapter_id, e.topic_id, t.title, m.status, e.category, e.title, e.body_html, e.body_text,
     e.pinned, e.sort_order, e.source_refs_json, e.origin, e.origin_question_id, e.origin_attempt_id, e.origin_message_id, e.is_demo,
     e.edited, e.edit_version, e.created_at, e.updated_at";
const ENTRY_FROM: &str = "cheat_entry e LEFT JOIN topic t ON t.id = e.topic_id
     LEFT JOIN mastery_record m ON m.subject_kind = 'topic' AND m.subject_id = e.topic_id";

fn entry_from_row(r: &Row) -> rusqlite::Result<(CheatEntry, String)> {
    let origin: String = r.get(14)?;
    Ok((
        CheatEntry {
            id: r.get(0)?,
            sheet_id: r.get(1)?,
            course_id: r.get(2)?,
            chapter_id: r.get(3)?,
            topic_id: r.get(4)?,
            topic_title: r.get(5)?,
            topic_mastery: r.get(6)?,
            category: r.get(7)?,
            title: r.get(8)?,
            body_html: r.get(9)?,
            body_text: r.get(10)?,
            pinned: r.get::<_, i64>(11)? != 0,
            sort_order: r.get(12)?,
            sources: vec![],
            is_placeholder: origin == "question_placeholder",
            origin,
            origin_question_id: r.get(15)?,
            origin_attempt_id: r.get(16)?,
            origin_message_id: r.get(17)?,
            is_demo: r.get::<_, i64>(18)? != 0,
            edited: r.get::<_, i64>(19)? != 0,
            edit_version: r.get(20)?,
            created_at: r.get(21)?,
            updated_at: r.get(22)?,
        },
        r.get::<_, String>(13)?,
    ))
}

fn hydrate(c: &Connection, rows: Vec<(CheatEntry, String)>) -> AppResult<Vec<CheatEntry>> {
    let mut out = Vec::with_capacity(rows.len());
    for (mut e, json) in rows {
        let refs: Vec<SourceRef> = serde_json::from_str(&json).unwrap_or_default();
        e.sources = source_display(c, &refs)?;
        out.push(e);
    }
    Ok(out)
}

fn get_entry(c: &Connection, id: &str) -> AppResult<CheatEntry> {
    let row = c
        .query_row(&format!("SELECT {ENTRY_COLS} FROM {ENTRY_FROM} WHERE e.id = ?1"), [id], entry_from_row)
        .optional()?
        .ok_or_else(|| AppError::not_found("Cheat-sheet entry"))?;
    Ok(hydrate(c, vec![row])?.remove(0))
}

pub fn entry_get(db: &Db, id: &str) -> AppResult<CheatEntry> {
    db.with(|c| get_entry(c, id))
}

// ---------------------------------------------------------------------------
// Sheets
// ---------------------------------------------------------------------------

/// Make sure the course has its default (course-wide) sheet; returns its id.
pub fn ensure_course_sheet(c: &Connection, clock: &dyn Clock, course_id: &str) -> AppResult<String> {
    if let Some(id) = c
        .query_row(
            "SELECT id FROM cheat_sheet WHERE course_id = ?1 AND chapter_id IS NULL AND archived_at IS NULL ORDER BY created_at LIMIT 1",
            [course_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    ensure_course_exists(c, course_id)?;
    let id = new_id();
    let now = clock.now_ms();
    c.execute(
        "INSERT INTO cheat_sheet(id, course_id, title, created_at, updated_at) VALUES (?1, ?2, 'Course cheat sheet', ?3, ?3)",
        params![id, course_id, now],
    )?;
    Ok(id)
}

pub fn sheet_list(db: &Db, clock: &dyn Clock, course_id: Option<&str>) -> AppResult<Vec<CheatSheet>> {
    db.tx(|tx| {
        // Older/partial data: every active course gets its course sheet.
        let courses: Vec<String> = {
            let mut st = tx.prepare("SELECT id FROM course WHERE archived_at IS NULL AND (?1 IS NULL OR id = ?1)")?;
            let rows = st.query_map([course_id], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        for cid in &courses {
            ensure_course_sheet(tx, clock, cid)?;
        }
        let mut st = tx.prepare(
            "SELECT s.id, s.course_id, co.code, co.color, s.chapter_id, ch.name, s.title,
                    (SELECT count(*) FROM cheat_entry e WHERE e.sheet_id = s.id AND e.archived_at IS NULL)
             FROM cheat_sheet s JOIN course co ON co.id = s.course_id LEFT JOIN chapter ch ON ch.id = s.chapter_id
             WHERE s.archived_at IS NULL AND (?1 IS NULL OR s.course_id = ?1) AND (co.archived_at IS NULL OR ?1 IS NOT NULL)
             ORDER BY co.code COLLATE NOCASE, s.chapter_id IS NOT NULL, ch.sort_order, s.sort_order, s.created_at",
        )?;
        let rows = st.query_map([course_id], |r| {
            Ok(CheatSheet {
                id: r.get(0)?,
                course_id: r.get(1)?,
                course_code: r.get(2)?,
                course_color: r.get(3)?,
                chapter_id: r.get(4)?,
                chapter_name: r.get(5)?,
                is_course_sheet: r.get::<_, Option<String>>(4)?.is_none(),
                title: r.get(6)?,
                entry_count: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

pub fn sheet_create(db: &Db, clock: &dyn Clock, course_id: &str, chapter_id: Option<&str>, title: &str) -> AppResult<String> {
    let title = clean_title(title)?;
    let id = new_id();
    db.tx(|tx| {
        ensure_course_exists(tx, course_id)?;
        if let Some(ch) = chapter_id {
            ensure_chapter_in_course(tx, ch, course_id)?;
        }
        let next: i64 = tx.query_row("SELECT COALESCE(max(sort_order), -1) + 1 FROM cheat_sheet WHERE course_id = ?1", [course_id], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO cheat_sheet(id, course_id, chapter_id, title, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![id, course_id, chapter_id, title, next, clock.now_ms()],
        )?;
        Ok(())
    })?;
    Ok(id)
}

pub fn sheet_rename(db: &Db, clock: &dyn Clock, id: &str, title: &str) -> AppResult<()> {
    let title = clean_title(title)?;
    db.with(|c| {
        let n = c.execute("UPDATE cheat_sheet SET title = ?2, updated_at = ?3 WHERE id = ?1 AND archived_at IS NULL", params![id, title, clock.now_ms()])?;
        if n == 0 {
            return Err(AppError::not_found("Cheat sheet"));
        }
        Ok(())
    })
}

/// Only empty chapter sheets can be archived; the course sheet always remains.
pub fn sheet_archive(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.tx(|tx| {
        let (chapter, count): (Option<String>, i64) = tx
            .query_row(
                "SELECT chapter_id, (SELECT count(*) FROM cheat_entry e WHERE e.sheet_id = s.id AND e.archived_at IS NULL)
                 FROM cheat_sheet s WHERE id = ?1 AND archived_at IS NULL",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::not_found("Cheat sheet"))?;
        if chapter.is_none() {
            return Err(AppError::invalid("The course cheat sheet can't be removed."));
        }
        if count > 0 {
            return Err(AppError::conflict("Move or remove this sheet's entries first."));
        }
        tx.execute("UPDATE cheat_sheet SET archived_at = ?2 WHERE id = ?1", params![id, clock.now_ms()])?;
        Ok(())
    })
}

// ---------------------------------------------------------------------------
// Entries: queries and derived views
// ---------------------------------------------------------------------------

pub fn entry_list(db: &Db, q: &EntryQuery) -> AppResult<Vec<CheatEntry>> {
    let view = q.view.as_deref().unwrap_or("all");
    if !matches!(view, "all" | "chapters" | "weak" | "formulas" | "definitions" | "condensed") {
        return Err(AppError::invalid("Unknown cheat-sheet view."));
    }
    db.with(|c| {
        ensure_course_exists(c, &q.course_id)?;
        let mut sql = format!("SELECT {ENTRY_COLS} FROM {ENTRY_FROM} WHERE e.course_id = ?1 AND e.archived_at IS NULL");
        let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(q.course_id.clone())];
        if let Some(s) = &q.sheet_id {
            args.push(Box::new(s.clone()));
            sql.push_str(&format!(" AND e.sheet_id = ?{}", args.len()));
        }
        match view {
            "chapters" => {
                if q.chapter_ids.is_empty() {
                    return Ok(vec![]);
                }
                let mut ph = Vec::new();
                for ch in &q.chapter_ids {
                    args.push(Box::new(ch.clone()));
                    ph.push(format!("?{}", args.len()));
                }
                let set = ph.join(",");
                sql.push_str(&format!(
                    " AND (e.chapter_id IN ({set}) OR t.chapter_id IN ({set})
                         OR e.sheet_id IN (SELECT id FROM cheat_sheet WHERE chapter_id IN ({set})))"
                ));
            }
            "weak" => sql.push_str(
                " AND (m.status IN ('relearn','redo')
                     OR EXISTS (SELECT 1 FROM question_topic qt JOIN mastery_record mm ON mm.subject_kind = 'topic' AND mm.subject_id = qt.topic_id
                                WHERE qt.question_id = e.origin_question_id AND mm.status IN ('relearn','redo')))",
            ),
            "formulas" => sql.push_str(" AND (e.category = 'formula' OR e.body_html LIKE '%data-type=\"inline-math\"%' OR e.body_html LIKE '%data-type=\"block-math\"%')"),
            "definitions" => sql.push_str(" AND e.category = 'definition'"),
            "condensed" => sql.push_str(" AND (e.pinned = 1 OR e.category IN ('definition','formula'))"),
            _ => {}
        }
        if let Some(s) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            // LIKE with escaped wildcards; bound, never interpolated.
            let pat = format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
            args.push(Box::new(pat));
            let n = args.len();
            sql.push_str(&format!(" AND (e.title LIKE ?{n} ESCAPE '\\' OR e.body_text LIKE ?{n} ESCAPE '\\')"));
        }
        sql.push_str(" ORDER BY e.pinned DESC, e.sort_order, e.created_at");
        let mut st = c.prepare(&sql)?;
        let refs: Vec<&dyn rusqlite::ToSql> = args.iter().map(|b| b.as_ref()).collect();
        let rows = st.query_map(refs.as_slice(), entry_from_row)?.collect::<Result<Vec<_>, _>>()?;
        hydrate(c, rows)
    })
}

/// Existing (non-archived) entry created from this question / attempt / chat message.
pub fn entry_lookup(db: &Db, course_id: &str, question_id: Option<&str>, attempt_id: Option<&str>, message_id: Option<&str>) -> AppResult<Option<CheatEntry>> {
    db.with(|c| {
        let id: Option<String> = c
            .query_row(
                "SELECT id FROM cheat_entry WHERE course_id = ?1 AND archived_at IS NULL AND (
                    (?2 IS NOT NULL AND origin_question_id = ?2) OR (?3 IS NOT NULL AND origin_attempt_id = ?3) OR (?4 IS NOT NULL AND origin_message_id = ?4))
                 ORDER BY updated_at DESC LIMIT 1",
                params![course_id, question_id, attempt_id, message_id],
                |r| r.get(0),
            )
            .optional()?;
        id.map(|id| get_entry(c, &id)).transpose()
    })
}

// ---------------------------------------------------------------------------
// Drafts from practice / tutor sources
// ---------------------------------------------------------------------------

struct QuestionInfo {
    text: String,
    qtype: String,
    choices_json: Option<String>,
    correct_json: Option<String>,
    origin: String,
    sources: Vec<SourceRef>,
    topic_id: Option<String>,
    concept: Option<String>,
    chapter_id: Option<String>,
}

fn question_info(c: &Connection, course_id: &str, question_id: &str) -> AppResult<QuestionInfo> {
    ensure_owned(c, "question", question_id, course_id, "Question")?;
    let (text, qtype, choices_json, correct_json, origin): (String, String, Option<String>, Option<String>, String) = c.query_row(
        "SELECT text, qtype, choices_json, correct_choice_ids_json, origin FROM question WHERE id = ?1",
        [question_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let mut st = c.prepare("SELECT document_version_id, chunk_id, page_index FROM question_source WHERE question_id = ?1")?;
    let sources = st
        .query_map([question_id], |r| Ok(SourceRef { document_version_id: r.get(0)?, chunk_id: r.get(1)?, page_index: r.get(2)? }))?
        .collect::<Result<Vec<_>, _>>()?;
    let topic: Option<(String, String, Option<String>)> = c
        .query_row(
            "SELECT t.id, t.concept_type, t.chapter_id FROM question_topic qt JOIN topic t ON t.id = qt.topic_id WHERE qt.question_id = ?1 ORDER BY t.sort_order LIMIT 1",
            [question_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(QuestionInfo {
        text,
        qtype,
        choices_json,
        correct_json,
        origin,
        sources,
        topic_id: topic.as_ref().map(|t| t.0.clone()),
        concept: topic.as_ref().map(|t| t.1.clone()),
        chapter_id: topic.and_then(|t| t.2),
    })
}

/// True when showing this question's answer can no longer influence an
/// independent attempt (review M2/M3).
///
/// Source of truth: `round_item.answer_revealed` (written by `practice::reveal`;
/// the legacy `question_state` table is not used). Rules:
/// * If the question is waiting for an answer in any round (an open item that is
///   not yet submitted) the answer is allowed only when that item was explicitly
///   revealed, which also makes the coming attempt assisted.
/// * Otherwise it is allowed once the student has submitted an answer.
fn answer_allowed(c: &Connection, question_id: &str) -> AppResult<bool> {
    let (open, open_unrevealed): (i64, i64) = c.query_row(
        "SELECT count(*), COALESCE(sum(CASE WHEN answer_revealed = 0 THEN 1 ELSE 0 END), 0) FROM round_item
         WHERE question_id = ?1 AND state IN ('not_started','presenting','draft_answer','skipped')",
        [question_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if open > 0 {
        return Ok(open_unrevealed == 0);
    }
    let submitted: i64 = c.query_row(
        "SELECT count(*) FROM question_attempt WHERE question_id = ?1 AND status IN ('submitted','evaluating','evaluated')",
        [question_id],
        |r| r.get(0),
    )?;
    Ok(submitted > 0)
}

fn answer_hidden_error() -> AppError {
    AppError::new(
        ErrorCode::PermissionDenied,
        "The answer isn't available yet. Submit your answer first, or reveal it (the attempt will count as assisted).",
    )
    .retryable(false)
}

struct AnswerContent {
    html: String,
    is_demo: bool,
    from_ai: bool,
    attempt_id: Option<String>,
    sources: Vec<SourceRef>,
}

/// Correct answer for a question: the latest evaluation (preferring `attempt_id`),
/// otherwise the correct choices (MCQ) or the rubric's expected elements.
fn answer_content(c: &Connection, question_id: &str, attempt_id: Option<&str>, q: &QuestionInfo) -> AppResult<AnswerContent> {
    let eval: Option<(String, String, String, String, i64, String)> = c
        .query_row(
            "SELECT a.id, ev.correct_answer, ev.simple_explanation, ev.example, ev.is_demo, ev.sources_json
             FROM evaluation ev JOIN question_attempt a ON a.id = ev.attempt_id
             WHERE a.question_id = ?1 ORDER BY (a.id = ?2) DESC, ev.created_at DESC LIMIT 1",
            params![question_id, attempt_id.unwrap_or("")],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?;
    if let Some((aid, correct, simple, example, is_demo, sources_json)) = eval {
        if !correct.trim().is_empty() {
            let mut html = markdown_to_html(&correct);
            if !simple.trim().is_empty() {
                html.push_str(&format!("<h3>In simple terms</h3>{}", markdown_to_html(&simple)));
            }
            if !example.trim().is_empty() {
                html.push_str(&format!("<h3>Example</h3>{}", markdown_to_html(&example)));
            }
            let mut sources: Vec<SourceRef> = serde_json::from_str(&sources_json).unwrap_or_default();
            if sources.is_empty() {
                sources = q.sources.clone();
            }
            return Ok(AnswerContent { html, is_demo: is_demo != 0, from_ai: true, attempt_id: Some(aid), sources });
        }
    }
    if q.qtype == "mcq" {
        #[derive(Deserialize)]
        struct Choice {
            id: String,
            text: String,
        }
        let choices: Vec<Choice> = q.choices_json.as_deref().and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
        let correct: Vec<String> = q.correct_json.as_deref().and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
        let items: Vec<String> = choices.iter().filter(|ch| correct.contains(&ch.id)).map(|ch| format!("<li>{}</li>", text_to_html(&ch.text).trim_start_matches("<p>").trim_end_matches("</p>"))).collect();
        if !items.is_empty() {
            return Ok(AnswerContent { html: format!("<p>Correct answer:</p><ul>{}</ul>", items.join("")), is_demo: q.origin == "demo", from_ai: false, attempt_id: None, sources: q.sources.clone() });
        }
    }
    let mut st = c.prepare("SELECT expected FROM rubric_item WHERE question_id = ?1 ORDER BY ordinal")?;
    let items: Vec<String> = st.query_map([question_id], |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?;
    if items.is_empty() {
        return Err(AppError::new(ErrorCode::SourceInsufficient, "There is no model answer for this question yet.").retryable(false));
    }
    let lis: String = items.iter().map(|i| format!("<li>{}</li>", crate::domain::rich_text::sanitize_html(&i.replace('<', "&lt;")))).collect();
    Ok(AnswerContent { html: format!("<p>A complete answer covers:</p><ul>{lis}</ul>"), is_demo: q.origin == "demo", from_ai: false, attempt_id: None, sources: q.sources.clone() })
}

fn question_block(text: &str) -> String {
    format!("<blockquote>{}</blockquote>", text_to_html(text))
}

pub fn draft_from_source(db: &Db, src: &DraftSource) -> AppResult<CheatDraft> {
    db.with(|c| match src {
        DraftSource::Question { course_id, question_id, attempt_id, mode } => {
            let q = question_info(c, course_id, question_id)?;
            if let Some(a) = attempt_id {
                ensure_owned(c, "question_attempt", a, course_id, "Attempt")?;
            }
            let base = CheatDraft {
                course_id: course_id.clone(),
                chapter_id: q.chapter_id.clone(),
                topic_id: q.topic_id.clone(),
                category: category_for_concept(q.concept.as_deref()),
                title: truncate_words(&q.text, QUESTION_TITLE_MAX),
                body_html: String::new(),
                sources: q.sources.clone(),
                origin: String::new(),
                origin_question_id: Some(question_id.clone()),
                origin_attempt_id: attempt_id.clone(),
                origin_message_id: None,
                is_demo: q.origin == "demo",
                requires_preview: false,
                provider: None,
            };
            match mode.as_str() {
                "placeholder" => Ok(CheatDraft {
                    // Question only — by construction no answer, rubric or correct choice.
                    body_html: question_block_if_truncated(&q.text),
                    origin: "question_placeholder".into(),
                    ..base
                }),
                "with_answer" => {
                    if !answer_allowed(c, question_id)? {
                        return Err(answer_hidden_error());
                    }
                    let a = answer_content(c, question_id, attempt_id.as_deref(), &q)?;
                    Ok(CheatDraft {
                        body_html: format!("{}{}", question_block_if_truncated(&q.text), a.html),
                        origin: "correct_answer".into(),
                        is_demo: base.is_demo || a.is_demo,
                        requires_preview: a.from_ai,
                        sources: a.sources,
                        origin_attempt_id: attempt_id.clone().or(a.attempt_id),
                        ..base
                    })
                }
                _ => Err(AppError::invalid("Unknown draft mode.")),
            }
        }
        DraftSource::Feedback { course_id, attempt_id } => {
            ensure_owned(c, "question_attempt", attempt_id, course_id, "Attempt")?;
            let (question_id, status): (String, String) =
                c.query_row("SELECT question_id, status FROM question_attempt WHERE id = ?1", [attempt_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if status != "evaluated" {
                return Err(AppError::invalid("This attempt hasn't been graded yet."));
            }
            // An old attempt's feedback must not leak the answer into an open retest (M3).
            if !answer_allowed(c, &question_id)? {
                return Err(answer_hidden_error());
            }
            let q = question_info(c, course_id, &question_id)?;
            let a = answer_content(c, &question_id, Some(attempt_id), &q)?;
            Ok(CheatDraft {
                course_id: course_id.clone(),
                chapter_id: q.chapter_id.clone(),
                topic_id: q.topic_id.clone(),
                category: category_for_concept(q.concept.as_deref()),
                title: truncate_words(&q.text, QUESTION_TITLE_MAX),
                body_html: format!("{}{}", question_block_if_truncated(&q.text), a.html),
                sources: a.sources,
                origin: "ai_feedback".into(),
                origin_question_id: Some(question_id),
                origin_attempt_id: Some(attempt_id.clone()),
                origin_message_id: None,
                is_demo: q.origin == "demo" || a.is_demo,
                requires_preview: true,
                provider: None,
            })
        }
        DraftSource::Chat { course_id, message_id, text } => {
            ensure_owned(c, "message", message_id, course_id, "Message")?;
            let (role, is_demo, sources_json): (String, i64, String) =
                c.query_row("SELECT role, is_demo, sources_json FROM message WHERE id = ?1", [message_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            if role != "assistant" {
                return Err(AppError::invalid("Only tutor answers can be added from the chat."));
            }
            let text = text.trim();
            if text.is_empty() || text.chars().count() > 8000 {
                return Err(AppError::invalid("Select between 1 and 8000 characters to save."));
            }
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct MsgSource {
                document_version_id: String,
                chunk_id: String,
                page_index: i64,
            }
            let srcs: Vec<MsgSource> = serde_json::from_str(&sources_json).unwrap_or_default();
            let first_line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or(text);
            let first_sentence = first_line.split_inclusive(['.', '?', '!']).next().unwrap_or(first_line);
            Ok(CheatDraft {
                course_id: course_id.clone(),
                chapter_id: None,
                topic_id: None,
                category: "explanation".into(),
                // Strip Markdown markup (**, *, `, #, list markers) from the title via the safe converter.
                title: truncate_words(&to_plain_text(&markdown_to_html(first_sentence.trim_start_matches(['#', '-', '•', ' ']))), SHORT_TITLE_MAX),
                body_html: markdown_to_html(text),
                sources: srcs.into_iter().map(|s| SourceRef { document_version_id: s.document_version_id, chunk_id: s.chunk_id, page_index: s.page_index }).collect(),
                origin: "chat".into(),
                origin_question_id: None,
                origin_attempt_id: None,
                origin_message_id: Some(message_id.clone()),
                is_demo: is_demo != 0,
                requires_preview: true,
                provider: None,
            })
        }
    })
}

// ---------------------------------------------------------------------------
// Save / merge / update
// ---------------------------------------------------------------------------

fn validate_draft(c: &Connection, d: &CheatDraft) -> AppResult<()> {
    ensure_course_exists(c, &d.course_id)?;
    validate_category(&d.category)?;
    if !ORIGINS.contains(&d.origin.as_str()) {
        return Err(AppError::invalid("Unknown entry origin."));
    }
    if let Some(t) = &d.topic_id {
        ensure_topic_in_course(c, t, &d.course_id)?;
    }
    if let Some(ch) = &d.chapter_id {
        ensure_chapter_in_course(c, ch, &d.course_id)?;
    }
    if let Some(q) = &d.origin_question_id {
        ensure_owned(c, "question", q, &d.course_id, "Question")?;
        // Server-side guard: an answer-bearing entry for a question requires the answer to be available.
        if d.origin == "correct_answer" && !answer_allowed(c, q)? {
            return Err(AppError::new(ErrorCode::PermissionDenied, "The answer isn't available yet for this question.").retryable(false));
        }
    }
    if let Some(a) = &d.origin_attempt_id {
        ensure_owned(c, "question_attempt", a, &d.course_id, "Attempt")?;
    }
    if let Some(m) = &d.origin_message_id {
        ensure_owned(c, "message", m, &d.course_id, "Message")?;
    }
    validate_sources(c, &d.course_id, &d.sources)?;
    if d.body_html.len() > 200_000 {
        return Err(AppError::invalid("This entry is too long."));
    }
    Ok(())
}

fn resolve_sheet(c: &Connection, clock: &dyn Clock, course_id: &str, sheet_id: Option<&str>) -> AppResult<String> {
    match sheet_id {
        Some(s) => {
            let owner: Option<String> =
                c.query_row("SELECT course_id FROM cheat_sheet WHERE id = ?1 AND archived_at IS NULL", [s], |r| r.get(0)).optional()?;
            match owner {
                Some(o) if o == course_id => Ok(s.to_string()),
                Some(_) => Err(AppError::invalid("That cheat sheet belongs to a different course.")),
                None => Err(AppError::not_found("Cheat sheet")),
            }
        }
        None => ensure_course_sheet(c, clock, course_id),
    }
}

/// Save an entry. Idempotent by request id (a retried or double-clicked save
/// returns the same entry). Normalized duplicates are reported, not saved,
/// unless the caller chose "keep_both".
pub fn entry_save(db: &Db, clock: &dyn Clock, input: SaveInput) -> AppResult<SaveOutcome> {
    if input.request_id.trim().is_empty() || input.request_id.len() > 100 {
        return Err(AppError::invalid("A request id is required."));
    }
    let d = &input.draft;
    let title = clean_title(&d.title)?;
    let body_html = sanitize_html(&d.body_html);
    let body_text = to_plain_text(&body_html);
    let key = normalize_key(&title, &body_text);
    db.tx(|tx| {
        if let Some(id) = tx.query_row("SELECT id FROM cheat_entry WHERE request_id = ?1", [&input.request_id], |r| r.get::<_, String>(0)).optional()? {
            return Ok(SaveOutcome { status: "created".into(), entry: Some(get_entry(tx, &id)?), existing: None });
        }
        validate_draft(tx, d)?;
        let sheet = resolve_sheet(tx, clock, &d.course_id, input.sheet_id.as_deref())?;
        if input.duplicate_policy.as_deref() != Some("keep_both") {
            let dup: Option<String> = tx
                .query_row(
                    "SELECT id FROM cheat_entry WHERE course_id = ?1 AND archived_at IS NULL AND (normalized_key = ?2
                        OR (?3 IS NOT NULL AND origin_question_id = ?3 AND origin <> 'question_placeholder' AND ?4 <> 'question_placeholder')
                        OR (?3 IS NOT NULL AND origin_question_id = ?3 AND origin = 'question_placeholder' AND ?4 = 'question_placeholder')
                        OR (?5 IS NOT NULL AND origin_message_id = ?5 AND normalized_key = ?2))
                     ORDER BY updated_at DESC LIMIT 1",
                    params![d.course_id, key, d.origin_question_id, d.origin, d.origin_message_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(existing) = dup {
                return Ok(SaveOutcome { status: "duplicate".into(), entry: None, existing: Some(get_entry(tx, &existing)?) });
            }
        } else if input.duplicate_policy.as_deref().map(|p| p != "keep_both").unwrap_or(false) {
            return Err(AppError::invalid("Unknown duplicate policy."));
        }
        let id = new_id();
        let now = clock.now_ms();
        let next: i64 = tx.query_row("SELECT COALESCE(max(sort_order), -1) + 1 FROM cheat_entry WHERE sheet_id = ?1", [&sheet], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO cheat_entry(id, sheet_id, course_id, chapter_id, topic_id, category, title, body_html, body_text, normalized_key,
                                     sort_order, source_refs_json, origin, origin_question_id, origin_attempt_id, origin_message_id,
                                     is_demo, request_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?19)",
            params![
                id,
                sheet,
                d.course_id,
                d.chapter_id,
                d.topic_id,
                d.category,
                title,
                body_html,
                body_text,
                key,
                next,
                serde_json::to_string(&d.sources)?,
                d.origin,
                d.origin_question_id,
                d.origin_attempt_id,
                d.origin_message_id,
                d.is_demo as i64,
                input.request_id,
                now
            ],
        )?;
        Ok(SaveOutcome { status: "created".into(), entry: Some(get_entry(tx, &id)?), existing: None })
    })
}

/// Merge a draft into an existing entry: the body is appended (never replaces
/// edited text) and sources are unioned. Idempotent via the request journal.
pub fn entry_merge(db: &Db, clock: &dyn Clock, existing_id: &str, request_id: &str, draft: &CheatDraft) -> AppResult<CheatEntry> {
    db.tx(|tx| {
        let done: Option<String> = tx
            .query_row("SELECT result_ref FROM request_journal WHERE request_id = ?1 AND operation = 'cheat_merge'", [request_id], |r| r.get(0))
            .optional()?;
        if let Some(id) = done {
            return get_entry(tx, &id);
        }
        validate_draft(tx, draft)?;
        let existing = get_entry(tx, existing_id)?;
        if existing.course_id != draft.course_id {
            return Err(AppError::invalid("Entries from different courses can't be merged."));
        }
        let incoming = sanitize_html(&draft.body_html);
        let body = if to_plain_text(&incoming).is_empty() || existing.body_text.contains(&to_plain_text(&incoming)) {
            existing.body_html.clone()
        } else {
            format!("{}<hr>{}", existing.body_html, incoming)
        };
        let mut refs: Vec<SourceRef> = existing.sources.iter().map(|s| SourceRef { document_version_id: s.document_version_id.clone(), chunk_id: s.chunk_id.clone(), page_index: s.page_index }).collect();
        for s in &draft.sources {
            if !refs.iter().any(|r| r.chunk_id == s.chunk_id) {
                refs.push(s.clone());
            }
        }
        let text = to_plain_text(&body);
        let now = clock.now_ms();
        tx.execute(
            "UPDATE cheat_entry SET body_html = ?2, body_text = ?3, normalized_key = ?4, source_refs_json = ?5, edit_version = edit_version + 1,
                    is_demo = MAX(is_demo, ?6), updated_at = ?7 WHERE id = ?1",
            params![existing_id, body, text, normalize_key(&existing.title, &text), serde_json::to_string(&refs)?, draft.is_demo as i64, now],
        )?;
        tx.execute(
            "INSERT INTO request_journal(request_id, operation, state, result_ref, created_at, completed_at) VALUES (?1, 'cheat_merge', 'completed', ?2, ?3, ?3)",
            params![request_id, existing_id, now],
        )?;
        get_entry(tx, existing_id)
    })
}

/// User edit. Marks the entry `edited` (regeneration can never overwrite it silently).
pub fn entry_update(db: &Db, clock: &dyn Clock, id: &str, u: EntryUpdate) -> AppResult<CheatEntry> {
    let title = clean_title(&u.title)?;
    validate_category(&u.category)?;
    let body_html = sanitize_html(&u.body_html);
    let body_text = to_plain_text(&body_html);
    db.tx(|tx| {
        let current = get_entry(tx, id)?;
        if current.edit_version != u.expected_version {
            return Err(AppError::new(ErrorCode::StaleRevision, "This entry changed since you started editing. Reload it and try again.").retryable(false));
        }
        if let Some(t) = &u.topic_id {
            ensure_topic_in_course(tx, t, &current.course_id)?;
        }
        if let Some(ch) = &u.chapter_id {
            ensure_chapter_in_course(tx, ch, &current.course_id)?;
        }
        let sheet = resolve_sheet(tx, clock, &current.course_id, u.sheet_id.as_deref().or(Some(&current.sheet_id)))?;
        tx.execute(
            "UPDATE cheat_entry SET title = ?2, body_html = ?3, body_text = ?4, normalized_key = ?5, category = ?6, topic_id = ?7, chapter_id = ?8,
                    sheet_id = ?9, edited = 1, edit_version = edit_version + 1, updated_at = ?10 WHERE id = ?1",
            params![id, title, body_html, body_text, normalize_key(&title, &body_text), u.category, u.topic_id, u.chapter_id, sheet, clock.now_ms()],
        )?;
        get_entry(tx, id)
    })
}

/// Complete a question placeholder with the answer, only on explicit request
/// and only once the answer is available. Edited text is kept; the answer is appended.
pub fn entry_add_answer(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<CheatEntry> {
    db.tx(|tx| {
        let e = get_entry(tx, id)?;
        if e.origin != "question_placeholder" {
            return Err(AppError::invalid("This entry already has its answer."));
        }
        let qid = e.origin_question_id.clone().ok_or_else(|| AppError::invalid("This entry isn't linked to a question."))?;
        if !answer_allowed(tx, &qid)? {
            return Err(AppError::new(ErrorCode::PermissionDenied, "Submit your answer first — then the model answer can be added.").retryable(false));
        }
        let q = question_info(tx, &e.course_id, &qid)?;
        let a = answer_content(tx, &qid, e.origin_attempt_id.as_deref(), &q)?;
        let body = if e.edited {
            format!("{}<hr><h3>Answer</h3>{}", e.body_html, a.html)
        } else {
            format!("{}{}", question_block_if_truncated(&q.text), a.html)
        };
        let body = sanitize_html(&body);
        let text = to_plain_text(&body);
        let mut refs: Vec<SourceRef> = e.sources.iter().map(|s| SourceRef { document_version_id: s.document_version_id.clone(), chunk_id: s.chunk_id.clone(), page_index: s.page_index }).collect();
        for s in a.sources {
            if !refs.iter().any(|r| r.chunk_id == s.chunk_id) {
                refs.push(s);
            }
        }
        tx.execute(
            "UPDATE cheat_entry SET body_html = ?2, body_text = ?3, normalized_key = ?4, origin = 'correct_answer', origin_attempt_id = COALESCE(origin_attempt_id, ?5),
                    source_refs_json = ?6, is_demo = MAX(is_demo, ?7), edit_version = edit_version + 1, updated_at = ?8 WHERE id = ?1",
            params![id, body, text, normalize_key(&e.title, &text), a.attempt_id, serde_json::to_string(&refs)?, a.is_demo as i64, clock.now_ms()],
        )?;
        get_entry(tx, id)
    })
}

pub fn entry_set_pinned(db: &Db, clock: &dyn Clock, id: &str, pinned: bool) -> AppResult<()> {
    db.with(|c| {
        let n = c.execute("UPDATE cheat_entry SET pinned = ?2, updated_at = ?3 WHERE id = ?1 AND archived_at IS NULL", params![id, pinned as i64, clock.now_ms()])?;
        if n == 0 {
            return Err(AppError::not_found("Cheat-sheet entry"));
        }
        Ok(())
    })
}

pub fn entry_reorder(db: &Db, clock: &dyn Clock, sheet_id: &str, ordered_ids: &[String]) -> AppResult<()> {
    db.tx(|tx| {
        for (i, id) in ordered_ids.iter().enumerate() {
            let n = tx.execute(
                "UPDATE cheat_entry SET sort_order = ?3, updated_at = ?4 WHERE id = ?1 AND sheet_id = ?2",
                params![id, sheet_id, i as i64, clock.now_ms()],
            )?;
            if n == 0 {
                return Err(AppError::invalid("An entry doesn't belong to this sheet."));
            }
        }
        Ok(())
    })
}

/// Soft delete (restorable with `entry_restore`).
pub fn entry_archive(db: &Db, clock: &dyn Clock, id: &str, archived: bool) -> AppResult<()> {
    db.with(|c| {
        let n = c.execute(
            "UPDATE cheat_entry SET archived_at = CASE WHEN ?2 THEN ?3 ELSE NULL END, updated_at = ?3 WHERE id = ?1",
            params![id, archived, clock.now_ms()],
        )?;
        if n == 0 {
            return Err(AppError::not_found("Cheat-sheet entry"));
        }
        Ok(())
    })
}

// ---------------------------------------------------------------------------
// AI suggestions (preview-first; never written without the user's approval)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestInput {
    pub course_id: String,
    pub chapter_id: Option<String>,
    pub topic_id: Option<String>,
    /// Optional material to condense; otherwise the topic/chapter evidence is used.
    pub material: Option<String>,
    /// When regenerating an existing entry, its id (the result is only a proposal).
    pub entry_id: Option<String>,
}

pub async fn suggest(db: &Db, provider: Provider, input: &SuggestInput, request_id: &str, cancel: &CancelFlag) -> AppResult<CheatDraft> {
    let (topic_title, topic_chapter, concept, regenerate): (Option<String>, Option<String>, Option<String>, Option<CheatEntry>) = db.with(|c| {
        ensure_course_exists(c, &input.course_id)?;
        if let Some(ch) = &input.chapter_id {
            ensure_chapter_in_course(c, ch, &input.course_id)?;
        }
        let t = match &input.topic_id {
            Some(t) => {
                ensure_topic_in_course(c, t, &input.course_id)?;
                c.query_row("SELECT title, chapter_id, concept_type FROM topic WHERE id = ?1", [t], |r| Ok((Some(r.get(0)?), r.get(1)?, Some(r.get(2)?))))?
            }
            None => (None, None, None),
        };
        let regen = match &input.entry_id {
            Some(id) => {
                let e = get_entry(c, id)?;
                if e.course_id != input.course_id {
                    return Err(AppError::invalid("That entry belongs to a different course."));
                }
                Some(e)
            }
            None => None,
        };
        Ok((t.0, t.1, t.2, regen))
    })?;
    let chapter_id = input.chapter_id.clone().or(topic_chapter);
    let query = topic_title.clone().or_else(|| regenerate.as_ref().map(|e| e.title.clone())).or_else(|| input.material.as_ref().map(|m| m.chars().take(200).collect()));
    let mut req = ContextRequest::new(&input.course_id, Purpose::CheatSheet);
    req.chapter_id = chapter_id.as_deref();
    req.query = query.as_deref();
    req.max_evidence = 6;
    req.char_budget = 12_000;
    let (ctx, _) = ai_context::build(db, &req)?;
    let material = input
        .material
        .clone()
        .or_else(|| regenerate.as_ref().map(|e| format!("{}\n\n{}", e.title, e.body_text)))
        .unwrap_or_else(|| topic_title.clone().unwrap_or_else(|| "Summarize the key examinable points.".into()));
    if ctx.evidence.is_empty() && input.material.is_none() {
        return Err(AppError::new(ErrorCode::SourceInsufficient, "There is no processed material for this topic yet. Import and process course documents first.").retryable(false));
    }
    let out = provider
        .propose_cheat_entry(&CheatRequest { request_id: request_id.into(), context: ctx.clone(), material, hint_title: topic_title.clone() }, cancel)
        .await?;
    if let Err(issues) = validate_cheat_entry(&out.value, &ctx.evidence) {
        let details: Vec<String> = issues.iter().map(|i| format!("{}: {}", i.field, i.problem)).collect();
        return Err(AppError::new(ErrorCode::ProviderError, "The suggestion didn't pass validation. Try again.").with_details(serde_json::json!({ "issues": details })));
    }
    let category = if CATEGORIES.contains(&out.value.category.as_str()) { out.value.category.clone() } else { category_for_concept(concept.as_deref()) };
    Ok(CheatDraft {
        course_id: input.course_id.clone(),
        chapter_id,
        topic_id: input.topic_id.clone(),
        category,
        title: truncate_words(&out.value.title, SHORT_TITLE_MAX),
        body_html: markdown_to_html(&out.value.body),
        sources: out.value.sources.clone(),
        origin: "ai_feedback".into(),
        origin_question_id: None,
        origin_attempt_id: None,
        origin_message_id: None,
        is_demo: out.meta.is_demo,
        requires_preview: true,
        provider: Some(out.meta.provider.clone()),
    })
}

// ---------------------------------------------------------------------------
// Markdown export
// ---------------------------------------------------------------------------

const CATEGORY_LABELS: [(&str, &str); 9] = [
    ("definition", "Definition"),
    ("comparison", "Comparison"),
    ("list", "List"),
    ("procedure", "Procedure"),
    ("formula", "Formula"),
    ("case", "Case"),
    ("explanation", "Explanation"),
    ("mnemonic", "Mnemonic"),
    ("custom", "Note"),
];

pub fn render_markdown(db: &Db, q: &EntryQuery, heading: &str, exported_on: &str) -> AppResult<(String, usize)> {
    let entries = entry_list(db, q)?;
    let mut md = format!("# {}\n\n*Exported from StudySpace on {}*\n\n", crate::domain::rich_text::escape_line_start(&crate::domain::rich_text::escape_markdown(heading)), exported_on);
    for e in &entries {
        md.push_str(&format!("## {}\n\n", crate::domain::rich_text::escape_line_start(&crate::domain::rich_text::escape_markdown(&e.title))));
        let label = CATEGORY_LABELS.iter().find(|(k, _)| *k == e.category).map(|(_, v)| *v).unwrap_or("Note");
        let mut meta = vec![label.to_string()];
        if e.is_demo {
            meta.push("Demo content".into());
        }
        if e.is_placeholder {
            meta.push("Answer not added yet".into());
        }
        md.push_str(&format!("*{}*\n\n", meta.join(" · ")));
        let body = to_markdown(&e.body_html);
        if !body.is_empty() {
            md.push_str(&body);
            md.push_str("\n\n");
        }
        if !e.sources.is_empty() {
            let refs: Vec<String> = e
                .sources
                .iter()
                .map(|s| match (&s.document_name, &s.page_label) {
                    (Some(d), Some(p)) => format!("{}, p. {}", crate::domain::rich_text::escape_markdown(d), crate::domain::rich_text::escape_markdown(p)),
                    _ => "source unavailable".into(),
                })
                .collect();
            md.push_str(&format!("Sources: {}\n\n", refs.join("; ")));
        }
    }
    Ok((md.trim_end().to_string() + "\n", entries.len()))
}

/// Write the export to a user-chosen path (atomic: temp file + rename).
pub fn export_markdown(db: &Db, q: &EntryQuery, heading: &str, exported_on: &str, path: &std::path::Path) -> AppResult<usize> {
    if path.extension().and_then(|e| e.to_str()).map(|e| !e.eq_ignore_ascii_case("md")).unwrap_or(true) {
        return Err(AppError::invalid("Choose a file name ending in .md."));
    }
    let (md, n) = render_markdown(db, q, heading, exported_on)?;
    let tmp = path.with_extension("md.partial");
    std::fs::write(&tmp, md.as_bytes())?;
    std::fs::rename(&tmp, path)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::services::courses::{course_create, topic_create, CourseInput, TopicInput};

    fn setup() -> (Db, FixedClock, String) {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(1_000);
        let c = course_create(
            &db,
            &clock,
            CourseInput {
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
        (db, clock, c.id)
    }

    fn manual(course: &str, title: &str, body: &str, category: &str) -> CheatDraft {
        CheatDraft {
            course_id: course.into(),
            chapter_id: None,
            topic_id: None,
            category: category.into(),
            title: title.into(),
            body_html: body.into(),
            sources: vec![],
            origin: "user".into(),
            origin_question_id: None,
            origin_attempt_id: None,
            origin_message_id: None,
            is_demo: false,
            requires_preview: false,
            provider: None,
        }
    }

    fn save(db: &Db, clock: &FixedClock, rid: &str, d: CheatDraft, policy: Option<&str>) -> SaveOutcome {
        entry_save(db, clock, SaveInput { request_id: rid.into(), sheet_id: None, draft: d, duplicate_policy: policy.map(String::from) }).unwrap()
    }

    fn insert_question(db: &Db, course: &str, id: &str) {
        db.with(|c| {
            c.execute(
                "INSERT INTO question(id, course_id, text, normalized_text, qtype, max_points, origin, created_at)
                 VALUES (?1, ?2, 'What is WACC?', ?1, 'written', 4, 'demo', 0)",
                params![id, course],
            )?;
            c.execute("INSERT INTO rubric_item(id, question_id, ordinal, expected, points) VALUES (?1 || '-r1', ?1, 0, 'SECRET_RUBRIC weighted cost', 4)", [id])?;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn double_click_save_is_idempotent_and_duplicates_are_reported() {
        let (db, clock, course) = setup();
        let a = save(&db, &clock, "req-1", manual(&course, "WACC", "<p>Weighted average cost of capital</p>", "definition"), None);
        let b = save(&db, &clock, "req-1", manual(&course, "WACC", "<p>Weighted average cost of capital</p>", "definition"), None);
        assert_eq!(a.status, "created");
        assert_eq!(b.status, "created");
        assert_eq!(a.entry.as_ref().unwrap().id, b.entry.as_ref().unwrap().id);
        let n: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM cheat_entry", [], |r| r.get(0))?)).unwrap();
        assert_eq!(n, 1);
        // A different request with normalized-equal content is a duplicate (no insert).
        let dup = save(&db, &clock, "req-2", manual(&course, "wacc:", "<p>weighted   average cost of capital!</p>", "definition"), None);
        assert_eq!(dup.status, "duplicate");
        assert!(dup.entry.is_none());
        assert_eq!(dup.existing.unwrap().id, a.entry.unwrap().id);
        // Explicit keep-both inserts a second record.
        let both = save(&db, &clock, "req-3", manual(&course, "wacc:", "<p>weighted   average cost of capital!</p>", "definition"), Some("keep_both"));
        assert_eq!(both.status, "created");
        let n: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM cheat_entry", [], |r| r.get(0))?)).unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn merge_appends_and_is_idempotent() {
        let (db, clock, course) = setup();
        let a = save(&db, &clock, "r1", manual(&course, "NPV", "<p>Discount cash flows.</p>", "definition"), None).entry.unwrap();
        let incoming = manual(&course, "NPV", "<p>Accept if positive.</p>", "definition");
        let m1 = entry_merge(&db, &clock, &a.id, "m1", &incoming).unwrap();
        let m2 = entry_merge(&db, &clock, &a.id, "m1", &incoming).unwrap();
        assert!(m1.body_text.contains("Discount cash flows.") && m1.body_text.contains("Accept if positive."));
        assert_eq!(m1.edit_version, m2.edit_version);
        assert_eq!(m2.body_text.matches("Accept if positive.").count(), 1);
    }

    #[test]
    fn stored_html_is_sanitized() {
        let (db, clock, course) = setup();
        let e = save(&db, &clock, "r", manual(&course, "X", r#"<p onclick="x()">ok<script>bad()</script><a href="javascript:alert(1)">l</a></p>"#, "custom"), None).entry.unwrap();
        assert!(!e.body_html.contains("script") && !e.body_html.contains("onclick") && !e.body_html.contains("javascript"));
        assert_eq!(e.body_text, "okl");
    }

    #[test]
    fn placeholder_never_contains_the_answer_and_answer_requires_submission() {
        let (db, clock, course) = setup();
        insert_question(&db, &course, "q1");
        let src = DraftSource::Question { course_id: course.clone(), question_id: "q1".into(), attempt_id: None, mode: "placeholder".into() };
        let d = draft_from_source(&db, &src).unwrap();
        assert_eq!(d.origin, "question_placeholder");
        assert!(!d.body_html.contains("SECRET_RUBRIC"));
        assert_eq!(d.title, "What is WACC?");
        assert!(d.body_html.is_empty(), "short questions are not repeated in the body");
        // The answer is refused before submission/reveal, both as a draft and on save.
        let with = DraftSource::Question { course_id: course.clone(), question_id: "q1".into(), attempt_id: None, mode: "with_answer".into() };
        assert_eq!(draft_from_source(&db, &with).unwrap_err().code, ErrorCode::PermissionDenied);
        let mut forged = d.clone();
        forged.origin = "correct_answer".into();
        let err = entry_save(&db, &clock, SaveInput { request_id: "x".into(), sheet_id: None, draft: forged, duplicate_policy: None }).unwrap_err();
        assert_eq!(err.code, ErrorCode::PermissionDenied);
        let saved = save(&db, &clock, "p1", d, None).entry.unwrap();
        assert!(saved.is_placeholder);
        assert!(entry_add_answer(&db, &clock, &saved.id).is_err());
        // After a submitted attempt the answer can be added on request.
        db.with(|c| {
            c.execute(
                "INSERT INTO question_attempt(id, question_id, course_id, attempt_type, independent, submitted_at, status, max_points, request_id)
                 VALUES ('a1', 'q1', ?1, 'first_independent', 1, 5, 'submitted', 4, 'ra1')",
                [&course],
            )?;
            Ok(())
        })
        .unwrap();
        let done = entry_add_answer(&db, &clock, &saved.id).unwrap();
        assert_eq!(done.origin, "correct_answer");
        assert!(done.body_text.contains("SECRET_RUBRIC"));
    }

    #[test]
    fn revealing_allows_the_answer_and_edited_placeholders_keep_text() {
        let (db, clock, course) = setup();
        insert_question(&db, &course, "q2");
        db.with(|c| {
            // Reveal through the round item, the single source of truth (review M2).
            c.execute(
                "INSERT INTO study_round(id, course_id, round_type, title, created_at, updated_at) VALUES ('r2', ?1, 'definitions', 'R', 0, 0)",
                [&course],
            )?;
            c.execute("INSERT INTO round_item(round_id, question_id, ordinal, state, answer_revealed, updated_at) VALUES ('r2', 'q2', 1, 'presenting', 1, 0)", [])?;
            Ok(())
        })
        .unwrap();
        let src = DraftSource::Question { course_id: course.clone(), question_id: "q2".into(), attempt_id: None, mode: "placeholder".into() };
        let saved = save(&db, &clock, "p", draft_from_source(&db, &src).unwrap(), None).entry.unwrap();
        let edited = entry_update(
            &db,
            &clock,
            &saved.id,
            EntryUpdate { title: saved.title.clone(), body_html: "<p>My own note</p>".into(), category: "custom".into(), topic_id: None, chapter_id: None, sheet_id: None, expected_version: 1 },
        )
        .unwrap();
        assert!(edited.edited);
        // Stale editor version is rejected.
        let stale = entry_update(
            &db,
            &clock,
            &saved.id,
            EntryUpdate { title: "t".into(), body_html: "".into(), category: "custom".into(), topic_id: None, chapter_id: None, sheet_id: None, expected_version: 1 },
        );
        assert_eq!(stale.unwrap_err().code, ErrorCode::StaleRevision);
        let done = entry_add_answer(&db, &clock, &saved.id).unwrap();
        assert!(done.body_text.contains("My own note"), "edited text kept");
        assert!(done.body_text.contains("SECRET_RUBRIC"));
    }

    #[test]
    fn derived_views_filter_without_changing_entries() {
        let (db, clock, course) = setup();
        let t = topic_create(&db, &clock, &course, TopicInput { chapter_id: None, title: "Beta".into(), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: None }, "manual").unwrap();
        db.with(|c| {
            c.execute("INSERT INTO mastery_record(subject_kind, subject_id, course_id, status, updated_at) VALUES ('topic', ?1, ?2, 'relearn', 0)", params![t, course])?;
            Ok(())
        })
        .unwrap();
        save(&db, &clock, "1", manual(&course, "Def A", "<p>a</p>", "definition"), None);
        let mut weak = manual(&course, "Beta risk", "<p>b</p>", "explanation");
        weak.topic_id = Some(t);
        save(&db, &clock, "2", weak, None);
        save(&db, &clock, "3", manual(&course, "Area", r#"<p><span data-type="inline-math" data-latex="\pi r^2">x</span></p>"#, "custom"), None);
        let pinned = save(&db, &clock, "4", manual(&course, "Pinned note", "<p>p</p>", "mnemonic"), None).entry.unwrap();
        entry_set_pinned(&db, &clock, &pinned.id, true).unwrap();
        let view = |v: &str| entry_list(&db, &EntryQuery { course_id: course.clone(), view: Some(v.into()), ..Default::default() }).unwrap().into_iter().map(|e| e.title).collect::<Vec<_>>();
        assert_eq!(view("all").len(), 4);
        assert_eq!(view("all")[0], "Pinned note", "pinned first");
        assert_eq!(view("definitions"), vec!["Def A"]);
        assert_eq!(view("weak"), vec!["Beta risk"]);
        assert_eq!(view("formulas"), vec!["Area"]);
        let condensed = view("condensed");
        assert!(condensed.contains(&"Pinned note".to_string()) && condensed.contains(&"Def A".to_string()) && !condensed.contains(&"Beta risk".to_string()));
        let found = entry_list(&db, &EntryQuery { course_id: course.clone(), search: Some("100%_".into()), ..Default::default() }).unwrap();
        assert!(found.is_empty(), "wildcards are escaped");
        assert_eq!(view("all").len(), 4, "views are non-destructive");
    }

    #[test]
    fn draft_source_deserializes_from_camel_case_ipc() {
        let s: DraftSource = serde_json::from_str(r#"{"kind":"question","courseId":"c","questionId":"q","attemptId":null,"mode":"placeholder"}"#).unwrap();
        assert!(matches!(s, DraftSource::Question { ref question_id, .. } if question_id == "q"));
        let c: DraftSource = serde_json::from_str(r#"{"kind":"chat","courseId":"c","messageId":"m","text":"t"}"#).unwrap();
        assert!(matches!(c, DraftSource::Chat { .. }));
    }

    #[test]
    fn chat_draft_title_has_no_markdown() {
        let (db, _clock, course) = setup();
        db.with(|c| {
            c.execute("INSERT INTO conversation(id, course_id, title, created_at, updated_at) VALUES ('cv', ?1, 't', 0, 0)", [&course])?;
            c.execute(
                "INSERT INTO message(id, conversation_id, course_id, role, content, created_at) VALUES ('m1', 'cv', ?1, 'assistant', 'x', 0)",
                [&course],
            )?;
            Ok(())
        })
        .unwrap();
        let d = draft_from_source(&db, &DraftSource::Chat { course_id: course, message_id: "m1".into(), text: "**Debt is cheaper** for `two` reasons:

- one".into() }).unwrap();
        assert_eq!(d.title, "Debt is cheaper for two reasons");
        assert!(d.body_html.contains("<strong>Debt is cheaper</strong>"));
    }

    #[test]
    fn titles_cut_at_word_boundaries() {
        assert_eq!(
            truncate_words("The payback period is the time until cumulative cash flows recover the initial investment.", 60),
            "The payback period is the time until cumulative cash flows…"
        );
        assert_eq!(truncate_words("Short title:", 60), "Short title");
        assert!(truncate_words(&"word ".repeat(40), 60).chars().count() <= 60);
    }

    #[test]
    fn cross_course_sources_and_sheets_rejected() {
        let (db, clock, course) = setup();
        let mut d = manual(&course, "X", "<p>x</p>", "custom");
        d.sources = vec![SourceRef { document_version_id: "v".into(), chunk_id: "nope".into(), page_index: 0 }];
        assert!(entry_save(&db, &clock, SaveInput { request_id: "a".into(), sheet_id: None, draft: d, duplicate_policy: None }).is_err());
        let other = course_create(
            &db,
            &clock,
            CourseInput { semester_id: None, code: "LAW".into(), title: "Law".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap();
        let other_sheet = sheet_list(&db, &clock, Some(&other.id)).unwrap()[0].id.clone();
        let err = entry_save(&db, &clock, SaveInput { request_id: "b".into(), sheet_id: Some(other_sheet), draft: manual(&course, "Y", "<p>y</p>", "custom"), duplicate_policy: None });
        assert!(err.is_err());
    }

    #[test]
    fn markdown_export_escapes_and_lists_sources() {
        let (db, clock, course) = setup();
        save(&db, &clock, "1", manual(&course, "# Not *a* heading", "<p>Use <strong>care</strong> with *stars*</p>", "definition"), None);
        let (md, n) = render_markdown(&db, &EntryQuery { course_id: course, ..Default::default() }, "FIN301 Course cheat sheet", "2026-12-02").unwrap();
        assert_eq!(n, 1);
        assert!(md.contains("## \\# Not \\*a\\* heading"), "{md}");
        assert!(md.contains("Use **care** with \\*stars\\*"), "{md}");
        assert!(md.contains("*Definition*"));
    }

    #[test]
    fn only_empty_chapter_sheets_can_be_archived() {
        let (db, clock, course) = setup();
        let course_sheet = sheet_list(&db, &clock, Some(&course)).unwrap()[0].id.clone();
        assert!(sheet_archive(&db, &clock, &course_sheet).is_err());
        let ch = crate::services::courses::chapter_create(&db, &clock, &course, "Ch 1").unwrap();
        let s = sheet_create(&db, &clock, &course, Some(&ch), "Ch 1 sheet").unwrap();
        save_into(&db, &clock, &s, &course);
        assert_eq!(sheet_archive(&db, &clock, &s).unwrap_err().code, ErrorCode::Conflict);
    }

    fn save_into(db: &Db, clock: &FixedClock, sheet: &str, course: &str) {
        entry_save(db, clock, SaveInput { request_id: "s".into(), sheet_id: Some(sheet.into()), draft: manual(course, "In sheet", "<p>z</p>", "custom"), duplicate_policy: None }).unwrap();
    }
}
