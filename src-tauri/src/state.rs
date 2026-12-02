//! Shared application state managed by Tauri.

use crate::domain::clock::SharedClock;
use crate::persistence::db::Db;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Root of all StudySpace data (OS app-data dir, e.g. ~/Library/Application Support/com.studyspace.desktop).
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    /// Managed copies of imported course files.
    pub files_dir: PathBuf,
    /// Automatic pre-migration and user-requested backups.
    pub backups_dir: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            db_path: data_dir.join("studyspace.sqlite3"),
            files_dir: data_dir.join("files"),
            backups_dir: data_dir.join("backups"),
            data_dir,
        }
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(&self.files_dir)?;
        std::fs::create_dir_all(&self.backups_dir)?;
        Ok(())
    }
}

pub struct AppState {
    pub db: Arc<Db>,
    pub clock: SharedClock,
    pub paths: AppPaths,
}
