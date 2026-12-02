//! Course materials: import, managed storage, versions, extraction ingest,
//! chunking + FTS5 indexing, scoped search, and source resolution.
//!
//! PDF text is extracted in the renderer with PDF.js (ADR-0008) and handed to
//! [`ingest_pages`]; plain text / Markdown is extracted here. Imported files are
//! validated by signature and size, never executed, and copied into managed
//! storage under `files/<course_id>/<sha256>.<ext>`.

use crate::domain::ai_contracts::Evidence;
use crate::domain::chunking::{assess_quality, chunk_pages, summarize_quality, PageText, Quality};
use crate::domain::clock::{new_id, Clock};
use crate::domain::fts;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::platform::files::resolve_managed;
use crate::services::courses::{ensure_chapter_in_course, ensure_course_exists};
use crate::state::AppPaths;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;
pub const CATEGORIES: [&str; 7] = ["exam_slides", "lecture_slides", "textbook", "notes", "rubric", "past_exam", "other"];

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub id: String,
    pub document_id: String,
    pub version_no: i64,
    pub original_filename: String,
    pub media_type: String,
    pub size_bytes: i64,
    pub page_count: Option<i64>,
    pub extraction_status: String,
    pub extraction_error: Option<String>,
    pub scan_suspected: bool,
    pub low_text_pages: i64,
    pub garbled_pages: i64,
    pub manual_text: bool,
    pub chunk_count: i64,
    pub imported_at: i64,
    pub purged: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSummary {
    pub id: String,
    pub course_id: String,
    pub display_name: String,
    pub category: String,
    pub examinable: bool,
    pub retrieval_enabled: bool,
    pub chapter_ids: Vec<String>,
    pub active_version: Option<VersionInfo>,
    /// Newest version (may differ from the active one while it is still extracting or if it failed).
    pub latest_version: Option<VersionInfo>,
    pub version_count: i64,
    pub deleted: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOptions {
    pub category: Option<String>,
    pub examinable: Option<bool>,
    pub chapter_id: Option<String>,
    /// Import as a new version of this document instead of a new document.
    pub replaces_document_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    /// "imported" | "new_version" | "duplicate"
    pub outcome: String,
    pub document_id: String,
    pub version_id: String,
    pub display_name: String,
    /// The renderer must extract text (PDF).
    pub needs_renderer_extraction: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPatch {
    pub display_name: Option<String>,
    pub category: Option<String>,
    pub examinable: Option<bool>,
    pub retrieval_enabled: Option<bool>,
    pub chapter_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingExtraction {
    pub version_id: String,
    pub document_id: String,
    pub media_type: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResolution {
    pub chunk_id: String,
    pub document_id: Option<String>,
    pub document_version_id: Option<String>,
    pub document_name: Option<String>,
    pub page_index: Option<i64>,
    pub page_label: Option<String>,
    pub version_no: Option<i64>,
    /// False when the chunk, version file or document was permanently deleted.
    pub available: bool,
    /// The cited version is older than the document's active version.
    pub superseded: bool,
    /// The cited passage (chunk text, up to 1200 characters) so viewers can show what was cited.
    pub excerpt: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub evidence: Evidence,
    /// Lower is better (bm25 minus boosts).
    pub rank: f64,
}

#[derive(Debug, Clone, Default)]
pub struct SearchOptions {
    pub limit: usize,
    /// Restrict to documents marked examinable (exam-only scope).
    pub examinable_only: bool,
    /// Boost documents associated with this chapter.
    pub chapter_id: Option<String>,
}

// ---------------------------------------------------------------------------
// File validation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum FileKind {
    Pdf,
    Text,
    Markdown,
}

impl FileKind {
    pub fn media_type(&self) -> &'static str {
        match self {
            FileKind::Pdf => "application/pdf",
            FileKind::Text => "text/plain",
            FileKind::Markdown => "text/markdown",
        }
    }
    fn ext(&self) -> &'static str {
        match self {
            FileKind::Pdf => "pdf",
            FileKind::Text => "txt",
            FileKind::Markdown => "md",
        }
    }
}

/// Decide the file kind from extension + content signature. Rejects anything else.
pub fn classify(filename: &str, bytes: &[u8]) -> AppResult<FileKind> {
    let ext = Path::new(filename).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => {
            let head = &bytes[..bytes.len().min(1024)];
            if head.windows(5).any(|w| w == b"%PDF-") {
                Ok(FileKind::Pdf)
            } else {
                Err(AppError::invalid("This file is named .pdf but is not a PDF document."))
            }
        }
        "txt" | "md" | "markdown" => {
            let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            if body.contains(&0) || std::str::from_utf8(body).is_err() {
                return Err(AppError::invalid("This text file is not valid UTF-8 text."));
            }
            Ok(if ext == "txt" { FileKind::Text } else { FileKind::Markdown })
        }
        "pptx" | "docx" | "ppt" | "doc" | "key" | "pages" => Err(AppError::invalid(
            "PowerPoint and Word files aren't supported yet. Export to PDF (File › Save as PDF) and import that.",
        )),
        "png" | "jpg" | "jpeg" | "heic" | "tif" | "tiff" => Err(AppError::invalid(
            "Images need OCR, which isn't available yet. Convert to a searchable PDF or paste the text manually.",
        )),
        _ => Err(AppError::invalid("Only PDF, plain text (.txt) and Markdown (.md) files can be imported.")),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn text_pages(bytes: &[u8]) -> Vec<PageText> {
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = String::from_utf8_lossy(body).replace("\r\n", "\n");
    // Plain text has no pages: one page with an empty label (never an invented number).
    vec![PageText { page_index: 0, label: String::new(), text }]
}

// ---------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------

const VERSION_COLS: &str = "v.id, v.document_id, v.version_no, v.original_filename, v.media_type, v.size_bytes, v.page_count,
    v.extraction_status, v.extraction_error, v.scan_suspected, v.low_text_pages, v.garbled_pages, v.manual_text,
    (SELECT count(*) FROM document_chunk c WHERE c.version_id = v.id), v.imported_at, v.purged_at";

fn version_from_row(r: &rusqlite::Row) -> rusqlite::Result<VersionInfo> {
    Ok(VersionInfo {
        id: r.get(0)?,
        document_id: r.get(1)?,
        version_no: r.get(2)?,
        original_filename: r.get(3)?,
        media_type: r.get(4)?,
        size_bytes: r.get(5)?,
        page_count: r.get(6)?,
        extraction_status: r.get(7)?,
        extraction_error: r.get(8)?,
        scan_suspected: r.get::<_, i64>(9)? != 0,
        low_text_pages: r.get(10)?,
        garbled_pages: r.get(11)?,
        manual_text: r.get::<_, i64>(12)? != 0,
        chunk_count: r.get(13)?,
        imported_at: r.get(14)?,
        purged: r.get::<_, Option<i64>>(15)?.is_some(),
    })
}

pub fn version_get(c: &Connection, version_id: &str) -> AppResult<VersionInfo> {
    c.query_row(&format!("SELECT {VERSION_COLS} FROM document_version v WHERE v.id = ?1"), [version_id], version_from_row)
        .optional()?
        .ok_or_else(|| AppError::not_found("Document version"))
}

pub fn versions(db: &Db, document_id: &str) -> AppResult<Vec<VersionInfo>> {
    db.with(|c| {
        let mut st = c.prepare(&format!("SELECT {VERSION_COLS} FROM document_version v WHERE v.document_id = ?1 ORDER BY v.version_no DESC"))?;
        let rows = st.query_map([document_id], version_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

pub fn list(db: &Db, course_id: &str, chapter_id: Option<&str>, include_deleted: bool) -> AppResult<Vec<DocumentSummary>> {
    db.with(|c| {
        ensure_course_exists(c, course_id)?;
        let mut st = c.prepare(
            "SELECT d.id, d.course_id, d.display_name, d.category, d.examinable, d.retrieval_enabled, d.active_version_id,
                    d.deleted_at, d.created_at, d.updated_at,
                    (SELECT group_concat(chapter_id) FROM document_chapter dc WHERE dc.document_id = d.id),
                    (SELECT count(*) FROM document_version v WHERE v.document_id = d.id),
                    (SELECT id FROM document_version v WHERE v.document_id = d.id ORDER BY version_no DESC LIMIT 1)
             FROM document d
             WHERE d.course_id = ?1 AND (?2 OR d.deleted_at IS NULL)
               AND (?3 IS NULL OR EXISTS (SELECT 1 FROM document_chapter dc WHERE dc.document_id = d.id AND dc.chapter_id = ?3))
             ORDER BY d.created_at DESC",
        )?;
        type Row = (String, String, String, String, i64, i64, Option<String>, Option<i64>, i64, i64, Option<String>, i64, Option<String>);
        let rows: Vec<Row> = st
            .query_map(params![course_id, include_deleted, chapter_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut out = Vec::new();
        for r in rows {
            let active = r.6.as_deref().map(|v| version_get(c, v)).transpose()?;
            let latest = r.12.as_deref().map(|v| version_get(c, v)).transpose()?;
            out.push(DocumentSummary {
                id: r.0,
                course_id: r.1,
                display_name: r.2,
                category: r.3,
                examinable: r.4 != 0,
                retrieval_enabled: r.5 != 0,
                deleted: r.7.is_some(),
                created_at: r.8,
                updated_at: r.9,
                chapter_ids: r.10.map(|s| s.split(',').map(String::from).collect()).unwrap_or_default(),
                version_count: r.11,
                active_version: active,
                latest_version: latest,
            });
        }
        Ok(out)
    })
}

pub fn get(db: &Db, document_id: &str) -> AppResult<DocumentSummary> {
    let course_id: String = db.with(|c| {
        c.query_row("SELECT course_id FROM document WHERE id = ?1", [document_id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| AppError::not_found("Document"))
    })?;
    list(db, &course_id, None, true)?.into_iter().find(|d| d.id == document_id).ok_or_else(|| AppError::not_found("Document"))
}

// ---------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------

fn display_name_from(filename: &str) -> String {
    let stem = Path::new(filename).file_stem().and_then(|s| s.to_str()).unwrap_or(filename);
    let cleaned = stem.replace(['_', '-'], " ");
    let t = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        "Untitled document".into()
    } else {
        t.chars().take(200).collect()
    }
}

/// Import a file from disk. Reads, validates, deduplicates and copies the file;
/// text formats are extracted and indexed immediately, PDFs are queued for the
/// renderer-side extractor.
pub fn import_file(db: &Db, clock: &dyn Clock, paths: &AppPaths, course_id: &str, source: &Path, opts: ImportOptions) -> AppResult<ImportOutcome> {
    let filename = source.file_name().and_then(|f| f.to_str()).unwrap_or("document").to_string();
    let meta = std::fs::metadata(source).map_err(|_| AppError::invalid("That file can't be read. It may have been moved or deleted."))?;
    if !meta.is_file() {
        return Err(AppError::invalid("Only files can be imported, not folders."));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(AppError::invalid(format!("Files larger than {} MB can't be imported.", MAX_FILE_BYTES / 1024 / 1024)));
    }
    let bytes = std::fs::read(source).map_err(|_| AppError::invalid("That file can't be read."))?;
    import_bytes(db, clock, paths, course_id, &filename, &bytes, opts)
}

pub fn import_bytes(db: &Db, clock: &dyn Clock, paths: &AppPaths, course_id: &str, filename: &str, bytes: &[u8], opts: ImportOptions) -> AppResult<ImportOutcome> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(AppError::invalid("File is too large."));
    }
    if bytes.is_empty() {
        return Err(AppError::invalid("That file is empty."));
    }
    let kind = classify(filename, bytes)?;
    if let Some(c) = &opts.category {
        if !CATEGORIES.contains(&c.as_str()) {
            return Err(AppError::invalid("Unknown document category."));
        }
    }
    let hash = sha256_hex(bytes);

    // Deduplicate within the course (spec §5.1).
    let dup = db.with(|c| {
        ensure_course_exists(c, course_id)?;
        if let Some(ch) = &opts.chapter_id {
            ensure_chapter_in_course(c, ch, course_id)?;
        }
        Ok(c.query_row(
            "SELECT d.id, v.id, d.display_name FROM document_version v JOIN document d ON d.id = v.document_id
             WHERE v.course_id = ?1 AND v.content_hash = ?2 AND v.purged_at IS NULL AND d.deleted_at IS NULL
             ORDER BY v.version_no DESC LIMIT 1",
            params![course_id, hash],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
        )
        .optional()?)
    })?;
    if let Some((document_id, version_id, display_name)) = dup {
        return Ok(ImportOutcome { outcome: "duplicate".into(), document_id, version_id, display_name, needs_renderer_extraction: false });
    }

    // Copy into managed storage first (content-addressed, so a retry is harmless).
    let rel = format!("{course_id}/{hash}.{}", kind.ext());
    let target = resolve_managed(paths, &rel)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if !target.exists() {
        let tmp = target.with_extension("partial");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &target)?;
    }

    let now = clock.now_ms();
    let version_id = new_id();
    let needs_renderer = kind == FileKind::Pdf;
    let (document_id, display_name, outcome) = db.tx(|tx| {
        let (document_id, display_name, version_no, outcome) = match &opts.replaces_document_id {
            Some(doc) => {
                let (owner, name): (String, String) = tx
                    .query_row("SELECT course_id, display_name FROM document WHERE id = ?1 AND deleted_at IS NULL", [doc], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?
                    .ok_or_else(|| AppError::not_found("Document"))?;
                if owner != course_id {
                    return Err(AppError::invalid("That document belongs to a different course."));
                }
                let next: i64 = tx.query_row("SELECT COALESCE(max(version_no), 0) + 1 FROM document_version WHERE document_id = ?1", [doc], |r| r.get(0))?;
                tx.execute("UPDATE document SET updated_at = ?2 WHERE id = ?1", params![doc, now])?;
                (doc.clone(), name, next, "new_version")
            }
            None => {
                let id = new_id();
                let name = display_name_from(filename);
                tx.execute(
                    "INSERT INTO document(id, course_id, display_name, category, examinable, retrieval_enabled, active_version_id, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?7)",
                    params![
                        id,
                        course_id,
                        name,
                        opts.category.clone().unwrap_or_else(|| "other".into()),
                        // Supporting by default: only the user widens exam scope (design review #2, P2-3).
                        opts.examinable.unwrap_or(false),
                        version_id,
                        now
                    ],
                )?;
                if let Some(ch) = &opts.chapter_id {
                    tx.execute("INSERT OR IGNORE INTO document_chapter(document_id, chapter_id) VALUES (?1, ?2)", params![id, ch])?;
                }
                (id, name, 1, "imported")
            }
        };
        tx.execute(
            "INSERT INTO document_version(id, document_id, course_id, version_no, content_hash, original_filename, media_type,
                                          size_bytes, managed_path, extraction_status, imported_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                version_id,
                document_id,
                course_id,
                version_no,
                hash,
                filename,
                kind.media_type(),
                bytes.len() as i64,
                rel,
                if needs_renderer { "queued" } else { "extracting" },
                now
            ],
        )?;
        Ok((document_id, display_name, outcome.to_string()))
    })?;

    if !needs_renderer {
        ingest_pages(db, clock, &version_id, text_pages(bytes), Some(1))?;
    }
    Ok(ImportOutcome { outcome, document_id, version_id, display_name, needs_renderer_extraction: needs_renderer })
}

// ---------------------------------------------------------------------------
// Extraction state machine
// ---------------------------------------------------------------------------

pub fn pending_extractions(db: &Db) -> AppResult<Vec<PendingExtraction>> {
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT v.id, v.document_id, v.media_type, d.display_name FROM document_version v JOIN document d ON d.id = v.document_id
             WHERE v.extraction_status IN ('queued', 'extracting') AND v.media_type = 'application/pdf'
               AND v.purged_at IS NULL AND d.deleted_at IS NULL
             ORDER BY v.imported_at",
        )?;
        let rows = st.query_map([], |r| Ok(PendingExtraction { version_id: r.get(0)?, document_id: r.get(1)?, media_type: r.get(2)?, display_name: r.get(3)? }))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

/// Mark a version as being extracted. Returns false if it should not be processed
/// (cancelled, already finished, purged).
pub fn begin_extraction(db: &Db, version_id: &str) -> AppResult<bool> {
    db.with(|c| {
        let n = c.execute(
            "UPDATE document_version SET extraction_status = 'extracting', extraction_error = NULL
             WHERE id = ?1 AND extraction_status IN ('queued', 'extracting') AND purged_at IS NULL",
            [version_id],
        )?;
        Ok(n == 1)
    })
}

pub fn read_bytes(db: &Db, paths: &AppPaths, version_id: &str) -> AppResult<Vec<u8>> {
    let rel: Option<String> = db.with(|c| {
        Ok(c.query_row("SELECT managed_path FROM document_version WHERE id = ?1", [version_id], |r| r.get(0)).optional()?.flatten())
    })?;
    let rel = rel.ok_or_else(|| AppError::new(ErrorCode::NotFound, "The original file was permanently deleted."))?;
    let path = resolve_managed(paths, &rel)?;
    std::fs::read(path).map_err(|_| AppError::storage("The stored copy of this document could not be read.").retryable(false))
}

pub fn mark_failed(db: &Db, version_id: &str, message: &str) -> AppResult<()> {
    let msg: String = message.chars().take(500).collect();
    db.with(|c| {
        c.execute(
            "UPDATE document_version SET extraction_status = 'failed', extraction_error = ?2 WHERE id = ?1 AND extraction_status IN ('queued','extracting','indexing')",
            params![version_id, msg],
        )?;
        Ok(())
    })
}

pub fn cancel(db: &Db, version_id: &str) -> AppResult<()> {
    db.with(|c| {
        let n = c.execute(
            "UPDATE document_version SET extraction_status = 'cancelled' WHERE id = ?1 AND extraction_status IN ('queued','extracting')",
            [version_id],
        )?;
        if n == 0 {
            return Err(AppError::conflict("This document is no longer being processed."));
        }
        Ok(())
    })
}

pub fn retry(db: &Db, clock: &dyn Clock, paths: &AppPaths, version_id: &str) -> AppResult<()> {
    let v = db.with(|c| version_get(c, version_id))?;
    if !matches!(v.extraction_status.as_str(), "failed" | "cancelled") {
        return Err(AppError::conflict("Only failed or cancelled imports can be retried."));
    }
    if v.media_type == "application/pdf" {
        db.with(|c| {
            c.execute("UPDATE document_version SET extraction_status = 'queued', extraction_error = NULL WHERE id = ?1", [version_id])?;
            Ok(())
        })
    } else {
        let bytes = read_bytes(db, paths, version_id)?;
        db.with(|c| {
            c.execute("UPDATE document_version SET extraction_status = 'extracting', extraction_error = NULL WHERE id = ?1", [version_id])?;
            Ok(())
        })?;
        ingest_pages(db, clock, version_id, text_pages(&bytes), Some(1)).map(|_| ())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestResult {
    pub status: String,
    pub chunks: i64,
    pub pages: i64,
    pub low_text_pages: i64,
    pub garbled_pages: i64,
    pub scan_suspected: bool,
}

/// Remove chunks for a version (optionally one page) that are not cited anywhere,
/// and drop all of that scope's FTS rows. Cited chunks remain for history.
fn clear_chunks(c: &Connection, version_id: &str, page: Option<i64>) -> AppResult<()> {
    c.execute(
        "DELETE FROM chunk_fts WHERE chunk_id IN (SELECT id FROM document_chunk WHERE version_id = ?1 AND (?2 IS NULL OR page_index = ?2))",
        params![version_id, page],
    )?;
    c.execute(
        "DELETE FROM document_chunk WHERE version_id = ?1 AND (?2 IS NULL OR page_index = ?2)
           AND id NOT IN (SELECT chunk_id FROM question_source) AND id NOT IN (SELECT chunk_id FROM topic_source)",
        params![version_id, page],
    )?;
    Ok(())
}

fn insert_chunks(c: &Connection, version_id: &str, course_id: &str, pages: &[PageText], ordinal_base: i64) -> AppResult<i64> {
    let mut n = 0;
    for ch in chunk_pages(pages) {
        let id = new_id();
        c.execute(
            "INSERT INTO document_chunk(id, version_id, course_id, page_index, display_label, ordinal, text, char_start, char_end, token_estimate, quality)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![id, version_id, course_id, ch.page_index, ch.label, ordinal_base + ch.ordinal, ch.text, ch.char_start, ch.char_end, ch.token_estimate, ch.quality.as_str()],
        )?;
        // Garbled text is stored for transparency but never indexed as authoritative (spec §5.1).
        if ch.quality != Quality::Garbled {
            c.execute(
                "INSERT INTO chunk_fts(text, chunk_id, course_id, version_id) VALUES (?1, ?2, ?3, ?4)",
                params![ch.text, id, course_id, version_id],
            )?;
        }
        n += 1;
    }
    Ok(n)
}

/// Make `version_id` the active version if it is newer than the current one, and
/// drop the superseded version's FTS rows (its chunks stay for historic citations).
fn maybe_activate(c: &Connection, version_id: &str) -> AppResult<()> {
    let (doc, no): (String, i64) = c.query_row("SELECT document_id, version_no FROM document_version WHERE id = ?1", [version_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let active: Option<(String, i64)> = c
        .query_row(
            "SELECT v.id, v.version_no FROM document d JOIN document_version v ON v.id = d.active_version_id WHERE d.id = ?1",
            [&doc],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match active {
        Some((aid, ano)) if aid != version_id && ano < no => {
            c.execute("UPDATE document SET active_version_id = ?2 WHERE id = ?1", params![doc, version_id])?;
            c.execute("DELETE FROM chunk_fts WHERE version_id = ?1", [aid])?;
        }
        None => {
            c.execute("UPDATE document SET active_version_id = ?2 WHERE id = ?1", params![doc, version_id])?;
        }
        _ => {}
    }
    Ok(())
}

/// Per-page extraction metadata persisted in `page_quality_json`. Keeping the
/// extractor's printed label here means a page with no text layer still keeps
/// its real label when text is entered manually (labels are never invented).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PageMeta {
    pub quality: String,
    pub label: String,
}

fn parse_page_meta(json: &str) -> Vec<PageMeta> {
    serde_json::from_str::<Vec<PageMeta>>(json).unwrap_or_default()
}

fn apply_quality(c: &Connection, version_id: &str, qualities: &[PageMeta], page_count: Option<i64>, now: i64, manual: bool) -> AppResult<IngestResult> {
    let q: Vec<Quality> = qualities
        .iter()
        .map(|m| match m.quality.as_str() {
            "low_text" => Quality::LowText,
            "garbled" => Quality::Garbled,
            _ => Quality::Ok,
        })
        .collect();
    let summary = summarize_quality(&q);
    let status = if summary.partial { "partial" } else { "ready" };
    c.execute(
        "UPDATE document_version SET extraction_status = ?2, page_count = COALESCE(?3, page_count), low_text_pages = ?4, garbled_pages = ?5,
                scan_suspected = ?6, page_quality_json = ?7, extracted_at = ?8, extraction_error = NULL,
                manual_text = CASE WHEN ?9 THEN 1 ELSE manual_text END
         WHERE id = ?1",
        params![
            version_id,
            status,
            page_count,
            summary.low_text_pages as i64,
            summary.garbled_pages as i64,
            summary.scan_suspected,
            serde_json::to_string(qualities)?,
            now,
            manual
        ],
    )?;
    let chunks: i64 = c.query_row("SELECT count(*) FROM document_chunk WHERE version_id = ?1", [version_id], |r| r.get(0))?;
    Ok(IngestResult {
        status: status.into(),
        chunks,
        pages: summary.pages as i64,
        low_text_pages: summary.low_text_pages as i64,
        garbled_pages: summary.garbled_pages as i64,
        scan_suspected: summary.scan_suspected,
    })
}

/// Store extracted pages: chunk, index, assess quality, activate. Rejects
/// cancelled / purged versions and pages with invalid indices.
pub fn ingest_pages(db: &Db, clock: &dyn Clock, version_id: &str, mut pages: Vec<PageText>, page_count: Option<i64>) -> AppResult<IngestResult> {
    if let Some(pc) = page_count {
        if pc < 0 || pc > 20_000 {
            return Err(AppError::invalid("Implausible page count."));
        }
    }
    pages.sort_by_key(|p| p.page_index);
    for (i, p) in pages.iter().enumerate() {
        if p.page_index < 0 || page_count.map(|pc| p.page_index >= pc).unwrap_or(false) || (i > 0 && pages[i - 1].page_index == p.page_index) {
            return Err(AppError::invalid("Extracted page indices are out of range or duplicated."));
        }
        if p.label.chars().count() > 32 {
            return Err(AppError::invalid("Page label too long."));
        }
    }
    let qualities: Vec<PageMeta> = {
        let max_index = pages.last().map(|p| p.page_index + 1).unwrap_or(0);
        let total = page_count.unwrap_or(max_index).max(max_index) as usize;
        // Pages the extractor did not return have no text and no known label.
        let mut q = vec![PageMeta { quality: "low_text".into(), label: String::new() }; total];
        for p in &pages {
            q[p.page_index as usize] = PageMeta { quality: assess_quality(&p.text).as_str().to_string(), label: p.label.clone() };
        }
        q
    };
    let now = clock.now_ms();
    db.tx(|tx| {
        let (status, course_id, purged): (String, String, Option<i64>) = tx
            .query_row("SELECT extraction_status, course_id, purged_at FROM document_version WHERE id = ?1", [version_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?
            .ok_or_else(|| AppError::not_found("Document version"))?;
        if purged.is_some() || status == "cancelled" {
            return Err(AppError::new(ErrorCode::Cancelled, "This import was cancelled."));
        }
        tx.execute("UPDATE document_version SET extraction_status = 'indexing' WHERE id = ?1", [version_id])?;
        clear_chunks(tx, version_id, None)?;
        insert_chunks(tx, version_id, &course_id, &pages, 0)?;
        let result = apply_quality(tx, version_id, &qualities, page_count, now, false)?;
        maybe_activate(tx, version_id)?;
        Ok(result)
    })
}

/// Manual-text workaround for scanned / garbled pages (or the whole document when
/// `page_index` is None). The text is labelled as manually entered; page labels
/// are kept from the original page (never invented).
pub fn ingest_manual_text(db: &Db, clock: &dyn Clock, version_id: &str, page_index: Option<i64>, text: &str) -> AppResult<IngestResult> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::invalid("Paste the text you want StudySpace to use."));
    }
    if text.chars().count() > 2_000_000 {
        return Err(AppError::invalid("That text is too long."));
    }
    let now = clock.now_ms();
    db.tx(|tx| {
        let (course_id, quality_json, page_count, purged): (String, String, Option<i64>, Option<i64>) = tx
            .query_row("SELECT course_id, page_quality_json, page_count, purged_at FROM document_version WHERE id = ?1", [version_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?
            .ok_or_else(|| AppError::not_found("Document version"))?;
        if purged.is_some() {
            return Err(AppError::invalid("This version was permanently deleted."));
        }
        let mut qualities = parse_page_meta(&quality_json);
        let next_ordinal: i64 = tx.query_row("SELECT COALESCE(max(ordinal), -1) + 1 FROM document_chunk WHERE version_id = ?1", [version_id], |r| r.get(0))?;
        match page_index {
            Some(p) => {
                if p < 0 || page_count.map(|pc| p >= pc).unwrap_or(false) {
                    return Err(AppError::invalid("That page doesn't exist in this document."));
                }
                if (p as usize) >= qualities.len() {
                    qualities.resize(p as usize + 1, PageMeta { quality: "low_text".into(), label: String::new() });
                }
                // Label from the extractor (may be empty if unknown) — never invented.
                let label = qualities[p as usize].label.clone();
                clear_chunks(tx, version_id, Some(p))?;
                insert_chunks(tx, version_id, &course_id, &[PageText { page_index: p, label, text: text.to_string() }], next_ordinal)?;
                qualities[p as usize].quality = "manual".into();
            }
            None => {
                clear_chunks(tx, version_id, None)?;
                insert_chunks(tx, version_id, &course_id, &[PageText { page_index: 0, label: String::new(), text: text.to_string() }], next_ordinal)?;
                for m in qualities.iter_mut() {
                    m.quality = "manual".into();
                }
                if qualities.is_empty() {
                    qualities.push(PageMeta { quality: "manual".into(), label: String::new() });
                }
            }
        }
        let r = apply_quality(tx, version_id, &qualities, page_count, now, true)?;
        maybe_activate(tx, version_id)?;
        Ok(r)
    })
}

// ---------------------------------------------------------------------------
// Updates, delete, purge
// ---------------------------------------------------------------------------

pub fn update(db: &Db, clock: &dyn Clock, id: &str, patch: DocumentPatch) -> AppResult<()> {
    if let Some(c) = &patch.category {
        if !CATEGORIES.contains(&c.as_str()) {
            return Err(AppError::invalid("Unknown document category."));
        }
    }
    let name = match &patch.display_name {
        Some(n) if n.trim().is_empty() || n.chars().count() > 200 => return Err(AppError::invalid("Name must be 1–200 characters.")),
        Some(n) => Some(n.trim().to_string()),
        None => None,
    };
    db.tx(|tx| {
        let course_id: String = tx
            .query_row("SELECT course_id FROM document WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| AppError::not_found("Document"))?;
        tx.execute(
            "UPDATE document SET display_name = COALESCE(?2, display_name), category = COALESCE(?3, category),
                    examinable = COALESCE(?4, examinable), retrieval_enabled = COALESCE(?5, retrieval_enabled), updated_at = ?6
             WHERE id = ?1",
            params![id, name, patch.category, patch.examinable, patch.retrieval_enabled, clock.now_ms()],
        )?;
        if let Some(chs) = &patch.chapter_ids {
            for ch in chs {
                ensure_chapter_in_course(tx, ch, &course_id)?;
            }
            tx.execute("DELETE FROM document_chapter WHERE document_id = ?1", [id])?;
            for ch in chs {
                tx.execute("INSERT OR IGNORE INTO document_chapter(document_id, chapter_id) VALUES (?1, ?2)", params![id, ch])?;
            }
        }
        Ok(())
    })
}

/// Soft delete: hidden and excluded from retrieval; history and citations keep resolving.
pub fn set_deleted(db: &Db, clock: &dyn Clock, id: &str, deleted: bool) -> AppResult<()> {
    db.with(|c| {
        let n = c.execute(
            "UPDATE document SET deleted_at = CASE WHEN ?2 THEN COALESCE(deleted_at, ?3) ELSE NULL END, updated_at = ?3 WHERE id = ?1",
            params![id, deleted, clock.now_ms()],
        )?;
        if n == 0 {
            return Err(AppError::not_found("Document"));
        }
        Ok(())
    })
}

/// Permanent delete: removes stored files and extracted text. Chunk rows that
/// are cited keep their ids (so references show "Source unavailable"). Returns
/// managed paths to delete after commit.
pub fn purge(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<Vec<String>> {
    db.tx(|tx| {
        let found: Option<i64> = tx.query_row("SELECT 1 FROM document WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if found.is_none() {
            return Err(AppError::not_found("Document"));
        }
        let mut st = tx.prepare("SELECT managed_path FROM document_version WHERE document_id = ?1 AND managed_path IS NOT NULL")?;
        let files: Vec<String> = st.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        drop(st);
        let now = clock.now_ms();
        tx.execute("DELETE FROM chunk_fts WHERE version_id IN (SELECT id FROM document_version WHERE document_id = ?1)", [id])?;
        tx.execute(
            "DELETE FROM document_chunk WHERE version_id IN (SELECT id FROM document_version WHERE document_id = ?1)
               AND id NOT IN (SELECT chunk_id FROM question_source) AND id NOT IN (SELECT chunk_id FROM topic_source)",
            [id],
        )?;
        tx.execute("UPDATE document_chunk SET text = '' WHERE version_id IN (SELECT id FROM document_version WHERE document_id = ?1)", [id])?;
        tx.execute("UPDATE document_version SET managed_path = NULL, purged_at = ?2, extraction_status = 'cancelled' WHERE document_id = ?1", params![id, now])?;
        tx.execute("UPDATE document SET deleted_at = COALESCE(deleted_at, ?2), retrieval_enabled = 0 WHERE id = ?1", params![id, now])?;
        // Other versions or documents may share the same content-addressed file.
        let mut keep = Vec::new();
        for f in files {
            let still: i64 = tx.query_row("SELECT count(*) FROM document_version WHERE managed_path = ?1", [&f], |r| r.get(0))?;
            if still == 0 {
                keep.push(f);
            }
        }
        Ok(keep)
    })
}

// ---------------------------------------------------------------------------
// Viewer helpers and source resolution
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageChunkText {
    pub page_index: i64,
    pub page_label: String,
    pub text: String,
    pub quality: String,
}

/// Extracted text per page (used to view text documents and to show what was indexed).
pub fn version_text(db: &Db, version_id: &str) -> AppResult<Vec<PageChunkText>> {
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT page_index, display_label, text, quality FROM document_chunk WHERE version_id = ?1 ORDER BY page_index, ordinal",
        )?;
        let rows: Vec<PageChunkText> = st
            .query_map([version_id], |r| Ok(PageChunkText { page_index: r.get(0)?, page_label: r.get(1)?, text: r.get(2)?, quality: r.get(3)? }))?
            .collect::<Result<_, _>>()?;
        // Merge chunks of the same page (overlaps are acceptable in a reading view).
        let mut out: Vec<PageChunkText> = Vec::new();
        for r in rows {
            match out.last_mut() {
                Some(last) if last.page_index == r.page_index => {
                    last.text.push_str("\n\n");
                    last.text.push_str(&r.text);
                }
                _ => out.push(r),
            }
        }
        Ok(out)
    })
}

pub fn resolve_sources(db: &Db, chunk_ids: &[String]) -> AppResult<Vec<SourceResolution>> {
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT ch.id, d.id, v.id, d.display_name, ch.page_index, ch.display_label, v.version_no, v.purged_at, d.active_version_id,
                    (SELECT version_no FROM document_version WHERE id = d.active_version_id), substr(ch.text, 1, 1200)
             FROM document_chunk ch JOIN document_version v ON v.id = ch.version_id JOIN document d ON d.id = v.document_id
             WHERE ch.id = ?1",
        )?;
        let mut out = Vec::new();
        for id in chunk_ids {
            let r = st
                .query_row([id], |r| {
                    let purged: Option<i64> = r.get(7)?;
                    let active_no: Option<i64> = r.get(9)?;
                    let no: i64 = r.get(6)?;
                    Ok(SourceResolution {
                        chunk_id: r.get(0)?,
                        document_id: Some(r.get(1)?),
                        document_version_id: Some(r.get(2)?),
                        document_name: Some(r.get(3)?),
                        page_index: Some(r.get(4)?),
                        page_label: Some(r.get(5)?),
                        version_no: Some(no),
                        available: purged.is_none(),
                        superseded: active_no.map(|a| a > no).unwrap_or(false),
                        excerpt: Some(r.get::<_, String>(10)?).filter(|t| !t.is_empty()),
                    })
                })
                .optional()?;
            out.push(r.unwrap_or(SourceResolution {
                chunk_id: id.clone(),
                document_id: None,
                document_version_id: None,
                document_name: None,
                page_index: None,
                page_label: None,
                version_no: None,
                available: false,
                superseded: false,
                excerpt: None,
            }));
        }
        Ok(out)
    })
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

/// Scoped lexical search over the course's active, enabled, non-deleted documents.
/// The course filter is applied before ranking, so other courses' material can
/// never be returned (T01).
pub fn search(db: &Db, course_id: &str, query: &str, opts: &SearchOptions) -> AppResult<Vec<SearchHit>> {
    let Some(expr) = fts::match_expression(query) else { return Ok(vec![]) };
    let terms = fts::terms(query);
    let limit = opts.limit.clamp(1, 50);
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT ch.id, v.id, d.id, d.display_name, ch.page_index, ch.display_label, d.examinable, ch.text, bm25(chunk_fts) AS score,
                    lower(d.display_name),
                    (SELECT lower(group_concat(t.title, ' ')) FROM topic_source ts JOIN topic t ON t.id = ts.topic_id WHERE ts.chunk_id = ch.id),
                    EXISTS (SELECT 1 FROM document_chapter dc WHERE dc.document_id = d.id AND dc.chapter_id = ?4)
             FROM chunk_fts
             JOIN document_chunk ch ON ch.id = chunk_fts.chunk_id
             JOIN document_version v ON v.id = ch.version_id
             JOIN document d ON d.id = v.document_id
             WHERE chunk_fts MATCH ?1 AND chunk_fts.course_id = ?2 AND d.course_id = ?2
               AND d.deleted_at IS NULL AND d.retrieval_enabled = 1 AND d.active_version_id = v.id AND v.purged_at IS NULL
               AND ch.quality <> 'garbled' AND (?3 = 0 OR d.examinable = 1)
             ORDER BY score LIMIT ?5",
        )?;
        let rows = st.query_map(params![expr, course_id, opts.examinable_only as i64, opts.chapter_id, (limit * 3) as i64], |r| {
            let name_l: String = r.get(9)?;
            let topics_l: Option<String> = r.get(10)?;
            let in_chapter: bool = r.get(11)?;
            let score: f64 = r.get(8)?;
            let mut boost = 0.0;
            for t in &terms {
                if name_l.contains(t.as_str()) {
                    boost += 0.5;
                }
                if topics_l.as_deref().map(|s| s.contains(t.as_str())).unwrap_or(false) {
                    boost += 0.5;
                }
            }
            if in_chapter {
                boost += 1.0;
            }
            Ok(SearchHit {
                rank: score - boost,
                evidence: Evidence {
                    label: String::new(),
                    chunk_id: r.get(0)?,
                    document_version_id: r.get(1)?,
                    document_id: r.get(2)?,
                    document_name: r.get(3)?,
                    page_index: r.get(4)?,
                    page_label: r.get(5)?,
                    examinable: r.get::<_, i64>(6)? != 0,
                    text: r.get(7)?,
                },
            })
        })?;
        let mut hits: Vec<SearchHit> = rows.collect::<Result<_, _>>()?;
        hits.sort_by(|a, b| a.rank.partial_cmp(&b.rank).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.evidence.chunk_id.cmp(&b.evidence.chunk_id)));
        hits.truncate(limit);
        Ok(hits)
    })
}

/// Representative chunks of a chapter or course (for inventory proposals where
/// there is no query): first chunks of each active document, round-robin.
pub fn representative_chunks(db: &Db, course_id: &str, chapter_id: Option<&str>, examinable_only: bool, max_chunks: usize) -> AppResult<Vec<Evidence>> {
    db.with(|c| {
        let mut st = c.prepare(
            "SELECT ch.id, v.id, d.id, d.display_name, ch.page_index, ch.display_label, d.examinable, ch.text, ch.ordinal
             FROM document d JOIN document_version v ON v.id = d.active_version_id JOIN document_chunk ch ON ch.version_id = v.id
             WHERE d.course_id = ?1 AND d.deleted_at IS NULL AND d.retrieval_enabled = 1 AND v.purged_at IS NULL
               AND ch.quality = 'ok' AND (?2 = 0 OR d.examinable = 1)
               AND (?3 IS NULL OR EXISTS (SELECT 1 FROM document_chapter dc WHERE dc.document_id = d.id AND dc.chapter_id = ?3))
             ORDER BY d.created_at, ch.ordinal",
        )?;
        let rows: Vec<(Evidence, String)> = st
            .query_map(params![course_id, examinable_only as i64, chapter_id], |r| {
                Ok((
                    Evidence {
                        label: String::new(),
                        chunk_id: r.get(0)?,
                        document_version_id: r.get(1)?,
                        document_id: r.get(2)?,
                        document_name: r.get(3)?,
                        page_index: r.get(4)?,
                        page_label: r.get(5)?,
                        examinable: r.get::<_, i64>(6)? != 0,
                        text: r.get(7)?,
                    },
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        // Round-robin across documents so one long textbook doesn't crowd out slides.
        let mut by_doc: Vec<(String, Vec<Evidence>)> = Vec::new();
        for (e, d) in rows {
            match by_doc.iter_mut().find(|(k, _)| *k == d) {
                Some((_, v)) => v.push(e),
                None => by_doc.push((d, vec![e])),
            }
        }
        let mut out = Vec::new();
        let mut i = 0;
        while out.len() < max_chunks {
            let mut any = false;
            for (_, v) in &by_doc {
                if let Some(e) = v.get(i) {
                    out.push(e.clone());
                    any = true;
                    if out.len() >= max_chunks {
                        break;
                    }
                }
            }
            if !any {
                break;
            }
            i += 1;
        }
        Ok(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::services::courses::{course_create, CourseInput};

    fn setup() -> (Db, FixedClock, AppPaths, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(dir.path().to_path_buf());
        paths.ensure().unwrap();
        (Db::open_in_memory().unwrap(), FixedClock::new(1_000), paths, dir)
    }

    fn course(db: &Db, clock: &FixedClock, code: &str) -> String {
        course_create(
            db,
            clock,
            CourseInput { semester_id: None, code: code.into(), title: code.into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap()
        .id
    }

    const WACC: &str = "The weighted average cost of capital (WACC) blends the cost of debt and the cost of equity using market value weights.";

    #[test]
    fn rejects_unsafe_and_mislabelled_files() {
        assert!(classify("evil.pdf", b"MZ\x90\x00 not a pdf").is_err());
        assert!(classify("deck.pptx", b"PK\x03\x04").is_err());
        assert!(classify("notes.txt", &[0xff, 0xfe, 0x00]).is_err());
        assert!(classify("run.exe", b"MZ").is_err());
        assert_eq!(classify("a.PDF", b"%PDF-1.7\n").unwrap(), FileKind::Pdf);
        assert_eq!(classify("a.md", "# Title\nText".as_bytes()).unwrap(), FileKind::Markdown);
    }

    #[test]
    fn text_import_indexes_and_duplicate_is_detected() {
        let (db, clock, paths, _d) = setup();
        let c = course(&db, &clock, "FIN301");
        let r = import_bytes(&db, &clock, &paths, &c, "wacc_notes.txt", WACC.as_bytes(), ImportOptions::default()).unwrap();
        assert_eq!(r.outcome, "imported");
        assert_eq!(r.display_name, "wacc notes");
        let docs = list(&db, &c, None, false).unwrap();
        assert_eq!(docs[0].active_version.as_ref().unwrap().extraction_status, "ready");
        // file is content-addressed under the course
        let stored = std::fs::read_dir(paths.files_dir.join(&c)).unwrap().count();
        assert_eq!(stored, 1);
        // T02 duplicate
        let dup = import_bytes(&db, &clock, &paths, &c, "copy.txt", WACC.as_bytes(), ImportOptions::default()).unwrap();
        assert_eq!(dup.outcome, "duplicate");
        assert_eq!(dup.document_id, r.document_id);
        let hits = search(&db, &c, "cost of capital", &SearchOptions { limit: 5, ..Default::default() }).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].evidence.page_label, "");
    }

    #[test]
    fn new_version_keeps_old_citations_resolvable() {
        let (db, clock, paths, _d) = setup();
        let c = course(&db, &clock, "FIN301");
        let v1 = import_bytes(&db, &clock, &paths, &c, "ch12.txt", WACC.as_bytes(), ImportOptions::default()).unwrap();
        let old_chunk: String = db.with(|cn| Ok(cn.query_row("SELECT id FROM document_chunk WHERE version_id = ?1", [&v1.version_id], |r| r.get(0))?)).unwrap();
        let v2 = import_bytes(
            &db,
            &clock,
            &paths,
            &c,
            "ch12.txt",
            b"Version two explains the capital asset pricing model for the cost of equity.",
            ImportOptions { replaces_document_id: Some(v1.document_id.clone()), ..Default::default() },
        )
        .unwrap();
        assert_eq!(v2.outcome, "new_version");
        // retrieval only returns the active version
        assert!(search(&db, &c, "weighted", &SearchOptions { limit: 5, ..Default::default() }).unwrap().is_empty());
        assert_eq!(search(&db, &c, "asset pricing", &SearchOptions { limit: 5, ..Default::default() }).unwrap().len(), 1);
        // the old citation still resolves, flagged as superseded
        let res = resolve_sources(&db, &[old_chunk, "missing".into()]).unwrap();
        assert!(res[0].available && res[0].superseded);
        assert_eq!(res[0].version_no, Some(1));
        assert!(!res[1].available);
    }

    #[test]
    fn search_never_crosses_courses_and_respects_exam_scope() {
        let (db, clock, paths, _d) = setup();
        let a = course(&db, &clock, "FIN301");
        let b = course(&db, &clock, "LAW210");
        import_bytes(&db, &clock, &paths, &a, "slides.txt", WACC.as_bytes(), ImportOptions { examinable: Some(true), ..Default::default() }).unwrap();
        import_bytes(&db, &clock, &paths, &b, "law.txt", b"Contract law: the cost of capital is irrelevant to offer and acceptance in chapter 12.", ImportOptions::default()).unwrap();
        import_bytes(&db, &clock, &paths, &a, "notes.txt", b"Supporting notes: some authors define the cost of capital differently.", ImportOptions { examinable: Some(false), ..Default::default() }).unwrap();
        let hits = search(&db, &a, "cost of capital", &SearchOptions { limit: 10, ..Default::default() }).unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|h| h.evidence.document_name != "law"));
        let exam = search(&db, &a, "cost of capital", &SearchOptions { limit: 10, examinable_only: true, ..Default::default() }).unwrap();
        assert_eq!(exam.len(), 1);
        assert!(exam[0].evidence.examinable);
    }

    #[test]
    fn pdf_flow_detects_scans_and_accepts_manual_text() {
        let (db, clock, paths, _d) = setup();
        let c = course(&db, &clock, "FIN301");
        let r = import_bytes(&db, &clock, &paths, &c, "scan.pdf", b"%PDF-1.4\n% synthetic\n", ImportOptions::default()).unwrap();
        assert!(r.needs_renderer_extraction);
        assert_eq!(pending_extractions(&db).unwrap().len(), 1);
        assert!(begin_extraction(&db, &r.version_id).unwrap());
        // invalid page indices rejected
        assert!(ingest_pages(&db, &clock, &r.version_id, vec![PageText { page_index: 5, label: "6".into(), text: "x".into() }], Some(3)).is_err());
        let res = ingest_pages(
            &db,
            &clock,
            &r.version_id,
            vec![
                PageText { page_index: 0, label: "i".into(), text: "".into() },
                PageText { page_index: 1, label: "ii".into(), text: "  ".into() },
                PageText { page_index: 2, label: "1".into(), text: WACC.into() },
            ],
            Some(3),
        )
        .unwrap();
        assert_eq!(res.status, "partial");
        assert!(res.scan_suspected);
        let fixed = ingest_manual_text(&db, &clock, &r.version_id, Some(0), "Manually typed text about the dividend discount model for this page.").unwrap();
        assert_eq!(fixed.low_text_pages, 1);
        let text = version_text(&db, &r.version_id).unwrap();
        assert_eq!(text[0].page_label, "i"); // label preserved, never invented
        // cancel after completion is a conflict; retry only for failed
        assert!(cancel(&db, &r.version_id).is_err());
    }

    #[test]
    fn purge_marks_citations_unavailable() {
        let (db, clock, paths, _d) = setup();
        let c = course(&db, &clock, "FIN301");
        let r = import_bytes(&db, &clock, &paths, &c, "x.txt", WACC.as_bytes(), ImportOptions::default()).unwrap();
        let chunk: String = db.with(|cn| Ok(cn.query_row("SELECT id FROM document_chunk", [], |r| r.get(0))?)).unwrap();
        // simulate a citation
        db.with(|cn| {
            cn.execute("INSERT INTO topic(id, course_id, title, created_at, updated_at) VALUES ('t', ?1, 'T', 0, 0)", [&c])?;
            cn.execute("INSERT INTO topic_source(topic_id, chunk_id) VALUES ('t', ?1)", [&chunk])?;
            Ok(())
        })
        .unwrap();
        let files = purge(&db, &clock, &r.document_id).unwrap();
        assert_eq!(files.len(), 1);
        let res = resolve_sources(&db, &[chunk]).unwrap();
        assert!(!res[0].available);
        assert!(search(&db, &c, "capital", &SearchOptions { limit: 5, ..Default::default() }).unwrap().is_empty());
        assert!(read_bytes(&db, &paths, &r.version_id).is_err());
    }
}
