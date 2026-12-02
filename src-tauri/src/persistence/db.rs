//! SQLite connection management and versioned migrations.
//!
//! A single connection guarded by a mutex: StudySpace is a single-user desktop
//! app and SQLite serializes writers anyway. All multi-statement writes go
//! through [`Db::tx`] so they commit atomically or not at all.

use crate::error::{AppError, AppResult};
use rusqlite::{Connection, OpenFlags, Transaction};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Ordered list of embedded migrations. Never edit a shipped migration; append a new one.
pub const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../../migrations/0001_initial.sql")),
    (2, include_str!("../../migrations/0002_planning.sql")),
    (3, include_str!("../../migrations/0003_documents_ai.sql")),
    (4, include_str!("../../migrations/0004_calendar.sql")),
    (5, include_str!("../../migrations/0005_practice.sql")),
    (6, include_str!("../../migrations/0006_adaptive.sql")),
];

pub fn latest_schema_version() -> i64 {
    MIGRATIONS.last().map(|(v, _)| *v).unwrap_or(0)
}

pub struct Db {
    conn: Mutex<Connection>,
    path: Option<PathBuf>,
}

impl Db {
    /// Open (creating if needed) the database file and apply pending migrations.
    /// If an existing database needs migrating, a consistent backup is written to
    /// `backup_dir` first.
    pub fn open(path: &Path, backup_dir: Option<&Path>) -> AppResult<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure(&conn)?;
        let db = Self { conn: Mutex::new(conn), path: Some(path.to_path_buf()) };
        db.migrate(backup_dir)?;
        Ok(db)
    }

    /// In-memory database for tests.
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        configure(&conn)?;
        let db = Self { conn: Mutex::new(conn), path: None };
        db.migrate(None)?;
        Ok(db)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // A poisoned lock means a panic happened mid-operation; SQLite's own
        // transaction rollback keeps the data consistent, so we continue.
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Run read-only or single-statement work.
    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
        let guard = self.lock();
        f(&guard)
    }

    /// Run work inside an IMMEDIATE transaction; commits only if `f` returns Ok.
    pub fn tx<T>(&self, f: impl FnOnce(&Transaction) -> AppResult<T>) -> AppResult<T> {
        let mut guard = self.lock();
        let tx = guard.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    pub fn schema_version(&self) -> AppResult<i64> {
        self.with(|c| Ok(c.query_row("PRAGMA user_version", [], |r| r.get(0))?))
    }

    fn migrate(&self, backup_dir: Option<&Path>) -> AppResult<()> {
        let mut guard = self.lock();
        let current: i64 = guard.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let latest = latest_schema_version();
        if current > latest {
            return Err(AppError::storage(format!(
                "This data was created by a newer version of StudySpace (schema {current}, this app supports {latest}). \
                 Update StudySpace to open it."
            ))
            .retryable(false));
        }
        if current == latest {
            return Ok(());
        }
        if current > 0 {
            if let Some(dir) = backup_dir {
                std::fs::create_dir_all(dir)?;
                let ts = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
                let target = dir.join(format!("pre-migration-v{current}-{ts}.sqlite3"));
                guard.backup(rusqlite::MAIN_DB, &target, None)?;
                tracing::info!("wrote pre-migration backup to {}", target.display());
            }
        }
        for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
            let tx = guard.transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)?;
            tx.execute_batch(sql)
                .map_err(|e| AppError::storage(format!("Migration {version} failed: {e}")))?;
            tx.pragma_update(None, "user_version", version)?;
            tx.commit()?;
            tracing::info!("applied migration {version}");
        }
        Ok(())
    }

    /// Consistent online copy of the database (SQLite backup API), safe while the app runs.
    pub fn backup_to(&self, target: &Path) -> AppResult<()> {
        let guard = self.lock();
        guard.backup(rusqlite::MAIN_DB, target, None)?;
        Ok(())
    }

    /// Replace the entire live database with the contents of `source` (restore).
    ///
    /// Uses the SQLite online-backup API in the restore direction while holding
    /// the connection mutex, so no other command observes a half-restored state.
    /// SQLite writes the destination inside one write transaction that commits
    /// only when the copy completes; a failure leaves the previous contents.
    /// `source` must already be migrated to this app's schema.
    pub fn replace_from(&self, source: &Path) -> AppResult<()> {
        let mut guard = self.lock();
        guard
            .restore(rusqlite::MAIN_DB, source, None::<fn(rusqlite::backup::Progress)>)
            .map_err(|e| AppError::storage(format!("Restoring the database failed: {e}")))?;
        // Re-apply connection settings; the restored file carries its own pragmas.
        configure(&guard)?;
        let v: i64 = guard.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v != latest_schema_version() {
            return Err(AppError::storage(format!("Restored database has schema {v}, expected {}.", latest_schema_version())));
        }
        Ok(())
    }
}

fn configure(conn: &Connection) -> AppResult<()> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "busy_timeout", 5000)?;
    // journal_mode returns a row, so query it rather than execute.
    let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0)).unwrap_or_default();
    if !mode.eq_ignore_ascii_case("wal") && !mode.eq_ignore_ascii_case("memory") {
        tracing::warn!("SQLite WAL mode unavailable (journal_mode = {mode}); continuing with rollback journal");
    }
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_fresh_database_to_latest() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), latest_schema_version());
        let fk: i64 = db.with(|c| Ok(c.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?)).unwrap();
        assert_eq!(fk, 1);
    }

    #[test]
    fn reopening_is_idempotent_and_backs_up_only_when_migrating() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite3");
        let backups = dir.path().join("backups");
        {
            Db::open(&path, Some(&backups)).unwrap();
        }
        let db = Db::open(&path, Some(&backups)).unwrap();
        assert_eq!(db.schema_version().unwrap(), latest_schema_version());
        assert!(!backups.exists() || std::fs::read_dir(&backups).unwrap().next().is_none());
    }

    /// Upgrade path: a v1 database with data migrates to the latest schema, keeps its
    /// rows, and gets a pre-migration backup.
    #[test]
    fn upgrades_v1_database_preserving_data_with_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite3");
        let backups = dir.path().join("backups");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(MIGRATIONS[0].1).unwrap();
            c.pragma_update(None, "user_version", 1).unwrap();
            c.execute(
                "INSERT INTO course(id, code, title, color, created_at, updated_at) VALUES ('c1', 'FIN301', 'Finance', 'ink', 0, 0)",
                [],
            )
            .unwrap();
        }
        let db = Db::open(&path, Some(&backups)).unwrap();
        assert_eq!(db.schema_version().unwrap(), latest_schema_version());
        let code: String = db.with(|c| Ok(c.query_row("SELECT code FROM course WHERE id = 'c1'", [], |r| r.get(0))?)).unwrap();
        assert_eq!(code, "FIN301");
        let n_backups = std::fs::read_dir(&backups).unwrap().count();
        assert_eq!(n_backups, 1);
    }

    #[test]
    fn migration_versions_are_contiguous() {
        for (i, (v, _)) in MIGRATIONS.iter().enumerate() {
            assert_eq!(*v, i as i64 + 1, "migration versions must be 1..=N without gaps");
        }
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite3");
        {
            let c = Connection::open(&path).unwrap();
            c.pragma_update(None, "user_version", 999).unwrap();
        }
        let err = Db::open(&path, None).err().expect("should refuse");
        assert_eq!(err.code, crate::error::ErrorCode::StorageError);
    }

    #[test]
    fn failed_transaction_rolls_back() {
        let db = Db::open_in_memory().unwrap();
        let r: AppResult<()> = db.tx(|tx| {
            tx.execute("INSERT INTO app_meta(key, value) VALUES ('a', '1')", [])?;
            Err(AppError::invalid("boom"))
        });
        assert!(r.is_err());
        let n: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM app_meta", [], |r| r.get(0))?)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn single_active_session_enforced_by_schema() {
        let db = Db::open_in_memory().unwrap();
        let insert = |id: &str| {
            db.with(|c| {
                c.execute(
                    "INSERT INTO study_session(id, state, active_slot, timezone, started_at, created_at, updated_at)
                     VALUES (?1, 'running', 1, 'UTC', 0, 0, 0)",
                    [id],
                )?;
                Ok(())
            })
        };
        insert("a").unwrap();
        let err = insert("b").unwrap_err();
        assert_eq!(err.code, crate::error::ErrorCode::Conflict);
    }
}
