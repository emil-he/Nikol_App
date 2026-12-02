//! Full backup and restore (spec §14, §17; T24, T28).
//!
//! Backup = a zip with a consistent database snapshot (SQLite backup API),
//! every managed course file, and `manifest.json` (app/schema version, creation
//! time and a SHA-256 for every file). Credentials are never included: the OS
//! keychain is not read, and connection metadata that points at credentials is
//! scrubbed from the snapshot, so a restored install must reconnect.
//!
//! Restore is two-step: `inspect` extracts into a staging directory with strict
//! path and size checks and verifies hashes; `restore` (which needs the token
//! from inspect, i.e. explicit user confirmation) backs up the current
//! workspace, migrates the staged database, swaps it in atomically and then
//! swaps the files. Any failure rolls back to the pre-restore copy.

use crate::domain::clock::{new_id, Clock};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::{latest_schema_version, Db};
use crate::state::AppPaths;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub const FORMAT: &str = "studyspace-backup";
pub const FORMAT_VERSION: u32 = 1;
const MAX_TOTAL_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 200_000;
const DB_ENTRY: &str = "db.sqlite3";
const MANIFEST_ENTRY: &str = "manifest.json";
const LAST_BACKUP_KEY: &str = "last_backup_at";
const LAST_BACKUP_PATH_KEY: &str = "last_backup_path";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub app_version: String,
    pub schema_version: i64,
    pub created_at: i64,
    pub files: Vec<ManifestFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub path: String,
    pub created_at: i64,
    pub schema_version: i64,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupCounts {
    pub courses: i64,
    pub documents: i64,
    pub sessions: i64,
    pub attempts: i64,
    pub cheat_entries: i64,
    pub files: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreInspection {
    /// Confirmation token required by `restore`.
    pub token: String,
    pub created_at: i64,
    pub app_version: String,
    pub schema_version: i64,
    pub needs_migration: bool,
    pub total_bytes: u64,
    pub counts: BackupCounts,
    /// Same counts for the data that will be replaced.
    pub current: BackupCounts,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub pre_restore_backup: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatus {
    pub last_backup_at: Option<i64>,
    /// Where the last backup was written (shown with "Show in Finder/Explorer").
    pub last_backup_path: Option<String>,
    pub data_dir: String,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn io_err(e: impl std::fmt::Display) -> AppError {
    AppError::storage(format!("File error: {e}"))
}

fn zip_err(e: zip::result::ZipError) -> AppError {
    AppError::new(ErrorCode::InvalidInput, format!("This isn't a readable StudySpace backup ({e})."))
}

/// All regular files under `root`, as forward-slash relative paths (sorted).
fn list_files(root: &Path) -> AppResult<Vec<String>> {
    let mut out = Vec::new();
    if !root.exists() {
        return Ok(out);
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).map_err(io_err)? {
            let entry = entry.map_err(io_err)?;
            let ft = entry.file_type().map_err(io_err)?;
            if ft.is_symlink() {
                continue; // never follow links out of the data directory
            }
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                let rel = entry.path().strip_prefix(root).map_err(io_err)?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
                out.push(rel);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn copy_dir(src: &Path, dst: &Path) -> AppResult<()> {
    std::fs::create_dir_all(dst).map_err(io_err)?;
    for rel in list_files(src)? {
        let to = dst.join(&rel);
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(io_err)?;
        }
        std::fs::copy(src.join(&rel), &to).map_err(io_err)?;
    }
    Ok(())
}

/// Accept only `manifest.json`, `db.sqlite3` and `files/<normal components>`.
/// Rejects absolute paths, drive prefixes, backslashes, `..`, `.` and empty segments (zip-slip).
pub fn safe_entry_name(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('\\') || name.contains(':') || name.starts_with('/') || name.contains('\0') {
        return None;
    }
    let trimmed = name.trim_end_matches('/');
    if trimmed.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return None;
    }
    let p = PathBuf::from(trimmed);
    if p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    if trimmed == MANIFEST_ENTRY || trimmed == DB_ENTRY || trimmed == "files" || trimmed.starts_with("files/") {
        Some(p)
    } else {
        None
    }
}

fn counts(c: &Connection, files: usize) -> AppResult<BackupCounts> {
    let n = |sql: &str| -> AppResult<i64> { Ok(c.query_row(sql, [], |r| r.get(0)).unwrap_or(0)) };
    Ok(BackupCounts {
        courses: n("SELECT count(*) FROM course")?,
        documents: n("SELECT count(*) FROM document WHERE deleted_at IS NULL")?,
        sessions: n("SELECT count(*) FROM study_session WHERE state = 'saved'")?,
        attempts: n("SELECT count(*) FROM question_attempt")?,
        cheat_entries: n("SELECT count(*) FROM cheat_entry WHERE archived_at IS NULL")?,
        files,
    })
}

/// Remove anything that references credentials from a snapshot.
fn scrub_snapshot(path: &Path) -> AppResult<()> {
    let c = Connection::open(path)?;
    c.execute_batch(
        "UPDATE calendar_account SET vault_ref = '', status = 'needs_reauth', last_error = NULL;
         UPDATE sync_state SET sync_token = NULL, status = 'never', error = NULL;
         UPDATE ai_connection SET status = 'not_connected', plan_usage_enabled = 0, account_subject = NULL, email = NULL,
                scopes = '', issued_client_id = NULL, host_id = NULL, status_detail = NULL, connected_at = NULL;
         DELETE FROM request_journal;",
    )?;
    // Rewrite the file so freed pages can't retain scrubbed values; single-file journal for the archive.
    let _: String = c.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get(0))?;
    c.execute_batch("VACUUM;")?;
    Ok(())
}

#[cfg(test)]
fn hash_file(path: &Path) -> AppResult<(u64, String)> {
    let mut f = std::fs::File::open(path).map_err(io_err)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(io_err)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        h.update(&buf[..n]);
    }
    Ok((size, format!("{:x}", h.finalize())))
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

pub fn export(db: &Db, paths: &AppPaths, clock: &dyn Clock, app_version: &str, dest: &Path) -> AppResult<BackupSummary> {
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !name.to_ascii_lowercase().ends_with(".zip") {
        return Err(AppError::invalid("Choose a file name ending in .zip."));
    }
    let work = paths.data_dir.join("tmp").join(new_id());
    std::fs::create_dir_all(&work).map_err(io_err)?;
    let result = (|| -> AppResult<BackupSummary> {
        let snap = work.join(DB_ENTRY);
        db.backup_to(&snap)?;
        scrub_snapshot(&snap)?;
        let created_at = clock.now_ms();
        let partial = dest.with_file_name(format!("{name}.partial"));
        let file = std::fs::File::create(&partial).map_err(io_err)?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        let mut entries: Vec<(String, PathBuf)> = vec![(DB_ENTRY.to_string(), snap.clone())];
        for rel in list_files(&paths.files_dir)? {
            entries.push((format!("files/{rel}"), paths.files_dir.join(&rel)));
        }
        let mut manifest_files = Vec::new();
        let mut total = 0u64;
        for (entry, src) in &entries {
            zip.start_file(entry.as_str(), opts).map_err(zip_err)?;
            let mut f = std::fs::File::open(src).map_err(io_err)?;
            let mut h = Sha256::new();
            let mut buf = vec![0u8; 64 * 1024];
            let mut size = 0u64;
            loop {
                let n = f.read(&mut buf).map_err(io_err)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                zip.write_all(&buf[..n]).map_err(io_err)?;
                size += n as u64;
            }
            total += size;
            manifest_files.push(ManifestFile { path: entry.clone(), size, sha256: format!("{:x}", h.finalize()) });
        }
        let manifest = Manifest {
            format: FORMAT.into(),
            format_version: FORMAT_VERSION,
            app_version: app_version.into(),
            schema_version: db.schema_version()?,
            created_at,
            files: manifest_files,
        };
        zip.start_file(MANIFEST_ENTRY, opts).map_err(zip_err)?;
        zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes()).map_err(io_err)?;
        let f = zip.finish().map_err(zip_err)?;
        f.sync_all().map_err(io_err)?;
        drop(f);
        std::fs::rename(&partial, dest).map_err(io_err)?;
        db.with(|c| {
            for (k, v) in [(LAST_BACKUP_KEY, created_at.to_string()), (LAST_BACKUP_PATH_KEY, dest.display().to_string())] {
                c.execute("INSERT INTO app_meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![k, v])?;
            }
            Ok(())
        })?;
        Ok(BackupSummary { path: dest.display().to_string(), created_at, schema_version: manifest.schema_version, file_count: manifest.files.len() - 1, total_bytes: total })
    })();
    let _ = std::fs::remove_dir_all(&work);
    if result.is_err() {
        let _ = std::fs::remove_file(dest.with_file_name(format!("{name}.partial")));
    }
    result
}

pub fn status(db: &Db, paths: &AppPaths) -> AppResult<BackupStatus> {
    let get = |k: &str| -> AppResult<Option<String>> { db.with(|c| Ok(c.query_row("SELECT value FROM app_meta WHERE key = ?1", [k], |r| r.get(0)).optional()?)) };
    Ok(BackupStatus {
        last_backup_at: get(LAST_BACKUP_KEY)?.and_then(|v| v.parse().ok()),
        last_backup_path: get(LAST_BACKUP_PATH_KEY)?,
        data_dir: paths.data_dir.display().to_string(),
    })
}

// ---------------------------------------------------------------------------
// Restore
// ---------------------------------------------------------------------------

fn staging_root(paths: &AppPaths) -> PathBuf {
    paths.data_dir.join("restore-staging")
}

fn staging_dir(paths: &AppPaths, token: &str) -> AppResult<PathBuf> {
    if token.len() != 32 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::invalid("Invalid restore confirmation."));
    }
    Ok(staging_root(paths).join(token))
}

/// Extract and verify a backup into staging. Nothing in the live workspace changes.
pub fn inspect(db: &Db, paths: &AppPaths, zip_path: &Path) -> AppResult<RestoreInspection> {
    let token = uuid::Uuid::new_v4().simple().to_string();
    let stage = staging_dir(paths, &token)?;
    std::fs::create_dir_all(&stage).map_err(io_err)?;
    let r = inspect_into(db, zip_path, &stage, &token);
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&stage);
    }
    r
}

fn inspect_into(db: &Db, zip_path: &Path, stage: &Path, token: &str) -> AppResult<RestoreInspection> {
    let file = std::fs::File::open(zip_path).map_err(io_err)?;
    let mut zip = zip::ZipArchive::new(file).map_err(zip_err)?;
    if zip.len() > MAX_ENTRIES {
        return Err(AppError::invalid("This backup has too many entries."));
    }
    let mut total: u64 = 0;
    let mut extracted: Vec<(String, u64, String)> = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(zip_err)?;
        let name = f.name().to_string();
        let rel = safe_entry_name(&name).ok_or_else(|| AppError::invalid(format!("Unsafe or unexpected entry in backup: {name}")))?;
        if f.is_dir() {
            continue;
        }
        if f.is_symlink() {
            return Err(AppError::invalid("Backups may not contain links."));
        }
        let declared = f.size();
        let to = stage.join(&rel);
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(io_err)?;
        }
        let mut out = std::fs::File::create(&to).map_err(io_err)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut size = 0u64;
        loop {
            let n = f.read(&mut buf).map_err(|e| AppError::invalid(format!("The backup is damaged ({e}).")))?;
            if n == 0 {
                break;
            }
            size += n as u64;
            total += n as u64;
            if size > declared || total > MAX_TOTAL_BYTES {
                return Err(AppError::invalid("The backup is larger than it claims to be or exceeds the size limit."));
            }
            h.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(io_err)?;
        }
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        if extracted.iter().any(|(p, _, _)| p == &rel_s) {
            return Err(AppError::invalid(format!("Duplicate entry in backup: {rel_s}")));
        }
        extracted.push((rel_s, size, format!("{:x}", h.finalize())));
    }
    let manifest_path = stage.join(MANIFEST_ENTRY);
    let manifest: Manifest = serde_json::from_slice(&std::fs::read(&manifest_path).map_err(|_| AppError::invalid("The backup has no manifest."))?)
        .map_err(|_| AppError::invalid("The backup manifest is unreadable."))?;
    if manifest.format != FORMAT || manifest.format_version > FORMAT_VERSION {
        return Err(AppError::invalid("This file isn't a StudySpace backup this version can read."));
    }
    // Every file must be listed with a matching hash, and nothing unlisted may be present.
    let listed: std::collections::HashMap<&str, &ManifestFile> = manifest.files.iter().map(|f| (f.path.as_str(), f)).collect();
    if !listed.contains_key(DB_ENTRY) {
        return Err(AppError::invalid("The backup has no database."));
    }
    // Compare path SETS, not counts (review L5): every listed file present exactly once,
    // nothing unlisted, every hash matching.
    let mut present: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (path, size, sha) in &extracted {
        if path == MANIFEST_ENTRY {
            continue;
        }
        let m = listed.get(path.as_str()).ok_or_else(|| AppError::invalid(format!("Unlisted file in backup: {path}")))?;
        if m.size != *size || !m.sha256.eq_ignore_ascii_case(sha) {
            return Err(AppError::invalid(format!("The backup failed its integrity check ({path}).")));
        }
        present.insert(path.as_str());
    }
    if listed.len() != manifest.files.len() || listed.keys().any(|k| !present.contains(k)) {
        return Err(AppError::invalid("The backup is missing files listed in its manifest."));
    }
    let staged_db = stage.join(DB_ENTRY);
    let c = Connection::open_with_flags(&staged_db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| AppError::invalid("The backup database can't be opened."))?;
    let schema: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if schema > latest_schema_version() {
        return Err(AppError::new(
            ErrorCode::InvalidInput,
            format!("This backup was made by a newer StudySpace (schema {schema}). Update StudySpace, then restore it."),
        )
        .retryable(false));
    }
    if schema < 1 {
        return Err(AppError::invalid("The backup database is empty or not a StudySpace database."));
    }
    let integrity: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" {
        return Err(AppError::invalid("The backup database failed SQLite's integrity check."));
    }
    let file_count = manifest.files.iter().filter(|f| f.path.starts_with("files/")).count();
    let backup_counts = counts(&c, file_count)?;
    drop(c);
    let current = db.with(|c| counts(c, 0))?;
    Ok(RestoreInspection {
        token: token.to_string(),
        created_at: manifest.created_at,
        app_version: manifest.app_version,
        schema_version: schema,
        needs_migration: schema < latest_schema_version(),
        total_bytes: total,
        counts: backup_counts,
        current,
    })
}

pub fn discard(paths: &AppPaths, token: &str) -> AppResult<()> {
    let stage = staging_dir(paths, token)?;
    if stage.exists() {
        std::fs::remove_dir_all(stage).map_err(io_err)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FailAt {
    None,
    AfterDbSwap,
    AfterFilesMoved,
    /// Simulated process death (no in-process rollback) for the restore journal tests.
    CrashAfterDbSwap,
    CrashAfterFilesParked,
    CrashAfterFilesMoved,
}

/// Restore journal (review L4): written next to the database before the swap and
/// advanced at each step. If the process dies mid-restore, the next launch rolls the
/// workspace back to the pre-restore copy (or finishes cleanup when the swap had
/// completed) before the database is opened.
pub const JOURNAL_FILE: &str = "restore-journal.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RestoreJournal {
    /// started | db_swapped | files_parked | files_moved
    phase: String,
    pre_db: PathBuf,
    stage: PathBuf,
    old_files: PathBuf,
    had_files: bool,
}

fn write_journal(paths: &AppPaths, j: &RestoreJournal) -> AppResult<()> {
    let tmp = paths.data_dir.join(format!("{JOURNAL_FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(j)?).map_err(io_err)?;
    std::fs::rename(&tmp, paths.data_dir.join(JOURNAL_FILE)).map_err(io_err)?;
    Ok(())
}

fn clear_journal(paths: &AppPaths) {
    let _ = std::fs::remove_file(paths.data_dir.join(JOURNAL_FILE));
}

/// Call at startup, before opening the database. Returns a description of what was
/// done, if anything.
pub fn recover_interrupted_restore(paths: &AppPaths) -> AppResult<Option<String>> {
    let jp = paths.data_dir.join(JOURNAL_FILE);
    let Ok(bytes) = std::fs::read(&jp) else { return Ok(None) };
    let j: RestoreJournal = match serde_json::from_slice(&bytes) {
        Ok(j) => j,
        Err(_) => {
            clear_journal(paths);
            return Ok(Some("Discarded an unreadable restore journal.".into()));
        }
    };
    let msg = match j.phase.as_str() {
        // The live database was never replaced.
        "started" => "An interrupted restore had not changed anything.".to_string(),
        // Swap completed; only cleanup was pending.
        "files_moved" => {
            let _ = std::fs::remove_dir_all(&j.old_files);
            let _ = std::fs::remove_dir_all(&j.stage);
            "Finished an interrupted restore.".to_string()
        }
        _ => {
            // db_swapped / files_parked: roll back files, then the database file.
            if j.old_files.exists() {
                if paths.files_dir.exists() {
                    std::fs::remove_dir_all(&paths.files_dir).map_err(io_err)?;
                }
                std::fs::rename(&j.old_files, &paths.files_dir).map_err(io_err)?;
            } else if !paths.files_dir.exists() {
                std::fs::create_dir_all(&paths.files_dir).map_err(io_err)?;
            }
            for suffix in ["-wal", "-shm"] {
                let side = PathBuf::from(format!("{}{suffix}", paths.db_path.display()));
                if side.exists() {
                    std::fs::remove_file(&side).map_err(io_err)?;
                }
            }
            std::fs::copy(&j.pre_db, &paths.db_path).map_err(io_err)?;
            let _ = std::fs::remove_dir_all(&j.stage);
            "Rolled back an interrupted restore; your previous data is back.".to_string()
        }
    };
    clear_journal(paths);
    tracing::warn!("{msg}");
    Ok(Some(msg))
}

pub fn restore(db: &Db, paths: &AppPaths, clock: &dyn Clock, token: &str) -> AppResult<RestoreResult> {
    restore_with(db, paths, clock, token, FailAt::None)
}

/// `fail_at` injects failures for T28 tests.
pub fn restore_with(db: &Db, paths: &AppPaths, clock: &dyn Clock, token: &str, fail_at: FailAt) -> AppResult<RestoreResult> {
    let stage = staging_dir(paths, token)?;
    let staged_db = stage.join(DB_ENTRY);
    if !staged_db.exists() {
        return Err(AppError::invalid("This restore has expired. Choose the backup file again."));
    }
    let active: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM study_session WHERE active_slot = 1", [], |r| r.get(0))?))?;
    if active > 0 {
        return Err(AppError::conflict("Stop and save (or discard) the running timer before restoring a backup."));
    }
    // 1. Bring the staged copy to the current schema (with its own pre-migration backup disabled; it's a copy).
    {
        let staged = Db::open(&staged_db, None)?;
        drop(staged);
    }
    // 2. Pre-restore copy of the current workspace.
    let ts = chrono::DateTime::from_timestamp_millis(clock.now_ms()).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string();
    let pre = paths.backups_dir.join(format!("pre-restore-{ts}-{}", &token[..6]));
    std::fs::create_dir_all(&pre).map_err(io_err)?;
    let pre_db = pre.join(DB_ENTRY);
    db.backup_to(&pre_db)?;
    copy_dir(&paths.files_dir, &pre.join("files"))?;
    let old_files = paths.data_dir.join(format!("files.old-{}", &token[..8]));
    let staged_files = stage.join("files");
    let had_files = paths.files_dir.exists();
    let mut journal = RestoreJournal { phase: "started".into(), pre_db: pre_db.clone(), stage: stage.clone(), old_files: old_files.clone(), had_files };
    write_journal(paths, &journal)?;
    let crash = |e: &str| Err(AppError::storage(format!("Injected crash {e}.")));
    // 3. Swap the database (atomic inside SQLite; failure leaves the live DB unchanged).
    if let Err(e) = db.replace_from(&staged_db) {
        clear_journal(paths);
        return Err(e);
    }
    journal.phase = "db_swapped".into();
    write_journal(paths, &journal)?;
    if fail_at == FailAt::CrashAfterDbSwap {
        return crash("after database swap");
    }
    let rollback_db = |e: AppError| -> AppError {
        match db.replace_from(&pre_db) {
            Ok(()) => {
                clear_journal(paths);
                e
            }
            // Journal stays: the next launch retries the rollback.
            Err(r) => AppError::storage(format!("{} Rolling back also failed: {}. Your previous data is in {}.", e.message, r.message, pre.display())),
        }
    };
    if fail_at == FailAt::AfterDbSwap {
        return Err(rollback_db(AppError::storage("Injected failure after database swap.")));
    }
    // 4. Swap the managed files (rename within the data volume).
    if !staged_files.exists() {
        std::fs::create_dir_all(&staged_files).map_err(io_err)?;
    }
    if had_files {
        if let Err(e) = std::fs::rename(&paths.files_dir, &old_files) {
            return Err(rollback_db(io_err(e)));
        }
    }
    journal.phase = "files_parked".into();
    write_journal(paths, &journal)?;
    if fail_at == FailAt::CrashAfterFilesParked {
        return crash("after parking the old files");
    }
    let moved = std::fs::rename(&staged_files, &paths.files_dir).map_err(io_err).and_then(|_| {
        if fail_at == FailAt::AfterFilesMoved {
            Err(AppError::storage("Injected failure after files swap."))
        } else {
            Ok(())
        }
    });
    if moved.is_ok() {
        journal.phase = "files_moved".into();
        write_journal(paths, &journal)?;
        if fail_at == FailAt::CrashAfterFilesMoved {
            return crash("after moving the restored files");
        }
    }
    if let Err(e) = moved {
        if paths.files_dir.exists() {
            let _ = std::fs::remove_dir_all(&paths.files_dir);
        }
        if had_files {
            let _ = std::fs::rename(&old_files, &paths.files_dir);
        } else {
            let _ = std::fs::create_dir_all(&paths.files_dir);
        }
        return Err(rollback_db(e));
    }
    // 5. Success: clean up, keep the pre-restore copy; anything planning-related must recompute.
    let _ = std::fs::remove_dir_all(&old_files);
    let _ = std::fs::remove_dir_all(&stage);
    clear_journal(paths);
    db.with(|c| {
        crate::services::planning_revision::bump(c, "backup restored")?;
        Ok(())
    })?;
    Ok(RestoreResult { pre_restore_backup: pre.display().to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;

    fn workspace(dir: &Path) -> (Db, AppPaths) {
        let paths = AppPaths::new(dir.to_path_buf());
        paths.ensure().unwrap();
        let db = Db::open(&paths.db_path, Some(&paths.backups_dir)).unwrap();
        (db, paths)
    }

    fn seed(db: &Db, paths: &AppPaths, code: &str) {
        db.with(|c| {
            c.execute(
                "INSERT INTO course(id, code, title, color, created_at, updated_at) VALUES (?1, ?1, 'T', 'ink', 0, 0)",
                [code],
            )?;
            c.execute("INSERT INTO ai_connection(id, status, plan_usage_enabled, email, issued_client_id, host_id, updated_at) VALUES (1, 'connected', 1, 'me@example.org', 'oaiapp_x', 'urn:uuid:h', 0)", [])?;
            c.execute(
                "INSERT INTO calendar_account(id, provider, email, vault_ref, connected_at, updated_at) VALUES ('acc', 'google', 'me@example.org', 'google:acc', 0, 0)",
                [],
            )?;
            c.execute("INSERT INTO calendar(id, account_id, remote_id, updated_at) VALUES ('cal', 'acc', 'primary', 0)", [])?;
            c.execute("INSERT INTO sync_state(calendar_id, sync_token, status) VALUES ('cal', 'SYNC_TOKEN_SECRET', 'ok')", [])?;
            Ok(())
        })
        .unwrap();
        std::fs::create_dir_all(paths.files_dir.join(code)).unwrap();
        std::fs::write(paths.files_dir.join(code).join("slides.pdf"), format!("%PDF-1.4 {code}")).unwrap();
    }

    #[test]
    fn backup_restores_into_fresh_workspace_without_secrets() {
        let src_dir = tempfile::tempdir().unwrap();
        let (db, paths) = workspace(src_dir.path());
        let clock = FixedClock::new(1_700_000_000_000);
        seed(&db, &paths, "FIN301");
        let zip_path = src_dir.path().join("out.studyspace-backup.zip");
        let summary = export(&db, &paths, &clock, "0.1.0", &zip_path).unwrap();
        assert_eq!(summary.file_count, 1);
        assert_eq!(status(&db, &paths).unwrap().last_backup_at, Some(1_700_000_000_000));
        // The archive must not contain credentials or credential references.
        let mut raw = Vec::new();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap();
        let mut dbf = z.by_name(DB_ENTRY).unwrap();
        dbf.read_to_end(&mut raw).unwrap();
        let hay = String::from_utf8_lossy(&raw);
        for secret in ["SYNC_TOKEN_SECRET", "google:acc", "oaiapp_x", "urn:uuid:h"] {
            assert!(!hay.contains(secret), "{secret} leaked into backup");
        }
        drop(dbf);
        // Restore into a different, fresh workspace.
        let dst_dir = tempfile::tempdir().unwrap();
        let (db2, paths2) = workspace(dst_dir.path());
        seed(&db2, &paths2, "OLD100");
        let insp = inspect(&db2, &paths2, &zip_path).unwrap();
        assert_eq!(insp.counts.courses, 1);
        assert_eq!(insp.counts.files, 1);
        assert_eq!(insp.current.courses, 1);
        let r = restore(&db2, &paths2, &clock, &insp.token).unwrap();
        assert!(Path::new(&r.pre_restore_backup).join(DB_ENTRY).exists());
        let code: String = db2.with(|c| Ok(c.query_row("SELECT code FROM course", [], |r| r.get(0))?)).unwrap();
        assert_eq!(code, "FIN301");
        assert!(paths2.files_dir.join("FIN301/slides.pdf").exists());
        assert!(!paths2.files_dir.join("OLD100").exists());
        let (status, vault, token): (String, String, Option<String>) = db2
            .with(|c| {
                Ok(c.query_row(
                    "SELECT (SELECT status FROM ai_connection), (SELECT vault_ref FROM calendar_account), (SELECT sync_token FROM sync_state)",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?)
            })
            .unwrap();
        assert_eq!(status, "not_connected");
        assert_eq!(vault, "");
        assert!(token.is_none());
        // The staging dir is gone and the token can't be reused.
        assert!(restore(&db2, &paths2, &clock, &insp.token).is_err());
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (n, b) in entries {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn zip_slip_and_unexpected_entries_rejected() {
        for bad in ["../evil.txt", "files/../../evil", "/abs", "C:/x", "files\\..\\x", "other.txt", "files/./x", "files//x"] {
            assert!(safe_entry_name(bad).is_none(), "{bad}");
        }
        assert!(safe_entry_name("files/course/abc.pdf").is_some());
        let dir = tempfile::tempdir().unwrap();
        let (db, paths) = workspace(dir.path());
        let z = dir.path().join("slip.zip");
        make_zip(&z, &[("manifest.json", b"{}"), ("../../escape.txt", b"x")]);
        assert!(inspect(&db, &paths, &z).is_err());
        assert!(!dir.path().parent().unwrap().join("escape.txt").exists());
        // Nothing left behind in staging.
        assert_eq!(std::fs::read_dir(staging_root(&paths)).map(|d| d.count()).unwrap_or(0), 0);
    }

    #[test]
    fn tampered_file_fails_integrity_check() {
        let dir = tempfile::tempdir().unwrap();
        let (db, paths) = workspace(dir.path());
        let clock = FixedClock::new(0);
        seed(&db, &paths, "FIN301");
        let good = dir.path().join("good.zip");
        export(&db, &paths, &clock, "0.1.0", &good).unwrap();
        // Rebuild the archive with one file's bytes changed but the original manifest.
        let mut src = zip::ZipArchive::new(std::fs::File::open(&good).unwrap()).unwrap();
        let bad = dir.path().join("bad.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
        for i in 0..src.len() {
            let mut f = src.by_index(i).unwrap();
            let name = f.name().to_string();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).unwrap();
            if name.ends_with("slides.pdf") {
                buf = b"%PDF-1.4 TAMPERED".to_vec();
            }
            w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(&buf).unwrap();
        }
        w.finish().unwrap();
        let err = inspect(&db, &paths, &bad).unwrap_err();
        assert!(err.message.contains("integrity"), "{}", err.message);
    }

    #[test]
    fn newer_schema_backup_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (db, paths) = workspace(dir.path());
        let clock = FixedClock::new(0);
        let good = dir.path().join("b.zip");
        export(&db, &paths, &clock, "0.1.0", &good).unwrap();
        // Bump user_version inside the archive (and fix the manifest hash) to simulate a newer app.
        let stage = tempfile::tempdir().unwrap();
        let mut src = zip::ZipArchive::new(std::fs::File::open(&good).unwrap()).unwrap();
        src.extract(stage.path()).unwrap();
        let dbp = stage.path().join(DB_ENTRY);
        Connection::open(&dbp).unwrap().pragma_update(None, "user_version", 999).unwrap();
        let (size, sha) = hash_file(&dbp).unwrap();
        let mut m: Manifest = serde_json::from_slice(&std::fs::read(stage.path().join(MANIFEST_ENTRY)).unwrap()).unwrap();
        m.files.iter_mut().find(|f| f.path == DB_ENTRY).map(|f| {
            f.size = size;
            f.sha256 = sha;
        });
        let newer = dir.path().join("newer.zip");
        let dbb = std::fs::read(&dbp).unwrap();
        let mj = serde_json::to_vec(&m).unwrap();
        make_zip(&newer, &[(DB_ENTRY, &dbb), (MANIFEST_ENTRY, &mj)]);
        let err = inspect(&db, &paths, &newer).unwrap_err();
        assert!(err.message.contains("newer"), "{}", err.message);
    }

    #[test]
    fn failure_mid_restore_leaves_original_intact() {
        for fail in [FailAt::AfterDbSwap, FailAt::AfterFilesMoved] {
            let src_dir = tempfile::tempdir().unwrap();
            let (db, paths) = workspace(src_dir.path());
            let clock = FixedClock::new(0);
            seed(&db, &paths, "NEW200");
            let z = src_dir.path().join("b.zip");
            export(&db, &paths, &clock, "0.1.0", &z).unwrap();
            let dst = tempfile::tempdir().unwrap();
            let (db2, paths2) = workspace(dst.path());
            seed(&db2, &paths2, "KEEP100");
            let insp = inspect(&db2, &paths2, &z).unwrap();
            assert!(restore_with(&db2, &paths2, &clock, &insp.token, fail).is_err());
            let code: String = db2.with(|c| Ok(c.query_row("SELECT code FROM course", [], |r| r.get(0))?)).unwrap();
            assert_eq!(code, "KEEP100", "{fail:?}: database rolled back");
            assert!(paths2.files_dir.join("KEEP100/slides.pdf").exists(), "{fail:?}: files rolled back");
            assert!(!paths2.files_dir.join("NEW200").exists());
        }
    }

    /// Review L5: a duplicated entry must not mask a missing listed file.
    #[test]
    fn duplicate_entries_cannot_mask_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let (db, paths) = workspace(dir.path());
        let clock = FixedClock::new(0);
        seed(&db, &paths, "FIN301");
        let good = dir.path().join("good.zip");
        export(&db, &paths, &clock, "0.1.0", &good).unwrap();
        // Rebuild: drop slides.pdf, add a second copy of the database under a same-length
        // placeholder name that is then patched to the real name (ZipWriter refuses duplicates).
        let mut src = zip::ZipArchive::new(std::fs::File::open(&good).unwrap()).unwrap();
        let bad = dir.path().join("bad.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
            let mut db_bytes = Vec::new();
            for i in 0..src.len() {
                let mut f = src.by_index(i).unwrap();
                let name = f.name().to_string();
                let mut buf = Vec::new();
                f.read_to_end(&mut buf).unwrap();
                if name.ends_with("slides.pdf") {
                    continue;
                }
                if name == DB_ENTRY {
                    db_bytes = buf.clone();
                }
                w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                w.write_all(&buf).unwrap();
            }
            w.start_file("dc.sqlite3", zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(&db_bytes).unwrap();
            w.finish().unwrap();
        }
        assert_eq!(DB_ENTRY.len(), "dc.sqlite3".len());
        let mut bytes = std::fs::read(&bad).unwrap();
        let needle = b"dc.sqlite3";
        let mut i = 0;
        while i + needle.len() <= bytes.len() {
            if &bytes[i..i + needle.len()] == needle {
                bytes[i..i + needle.len()].copy_from_slice(DB_ENTRY.as_bytes());
            }
            i += 1;
        }
        std::fs::write(&bad, bytes).unwrap();
        let e = inspect(&db, &paths, &bad).unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidInput);
    }

    /// Review L4: a crash (process death, no in-process rollback) at any point of the
    /// swap is resolved deterministically on the next launch.
    #[test]
    fn interrupted_restore_is_recovered_at_startup() {
        for (crash, expect_new) in [(FailAt::CrashAfterDbSwap, false), (FailAt::CrashAfterFilesParked, false), (FailAt::CrashAfterFilesMoved, true)] {
            let src_dir = tempfile::tempdir().unwrap();
            let (db, paths) = workspace(src_dir.path());
            let clock = FixedClock::new(0);
            seed(&db, &paths, "NEW200");
            let z = src_dir.path().join("b.zip");
            export(&db, &paths, &clock, "0.1.0", &z).unwrap();
            let dst = tempfile::tempdir().unwrap();
            let paths2 = {
                let (db2, paths2) = workspace(dst.path());
                seed(&db2, &paths2, "KEEP100");
                let insp = inspect(&db2, &paths2, &z).unwrap();
                assert!(restore_with(&db2, &paths2, &clock, &insp.token, crash).is_err());
                paths2
            }; // the process "dies" here: connection dropped, nothing rolled back
            assert!(paths2.data_dir.join(JOURNAL_FILE).exists(), "{crash:?}: journal left behind");
            recover_interrupted_restore(&paths2).unwrap();
            assert!(!paths2.data_dir.join(JOURNAL_FILE).exists(), "{crash:?}: journal cleared");
            let db3 = Db::open(&paths2.db_path, None).unwrap();
            let code: String = db3.with(|c| Ok(c.query_row("SELECT code FROM course", [], |r| r.get(0))?)).unwrap();
            let (want, gone) = if expect_new { ("NEW200", "KEEP100") } else { ("KEEP100", "NEW200") };
            assert_eq!(code, want, "{crash:?}: database consistent");
            assert!(paths2.files_dir.join(format!("{want}/slides.pdf")).exists(), "{crash:?}: files consistent with database");
            assert!(!paths2.files_dir.join(gone).exists(), "{crash:?}");
        }
    }

    #[test]
    fn restore_refused_while_timer_runs_and_token_validated() {
        let dir = tempfile::tempdir().unwrap();
        let (db, paths) = workspace(dir.path());
        let clock = FixedClock::new(0);
        let z = dir.path().join("b.zip");
        export(&db, &paths, &clock, "0.1.0", &z).unwrap();
        let insp = inspect(&db, &paths, &z).unwrap();
        db.with(|c| {
            c.execute("INSERT INTO study_session(id, state, active_slot, timezone, started_at, created_at, updated_at) VALUES ('s', 'running', 1, 'UTC', 0, 0, 0)", [])?;
            Ok(())
        })
        .unwrap();
        assert_eq!(restore(&db, &paths, &clock, &insp.token).unwrap_err().code, ErrorCode::Conflict);
        assert!(restore(&db, &paths, &clock, "../../etc").is_err());
        discard(&paths, &insp.token).unwrap();
    }
}
