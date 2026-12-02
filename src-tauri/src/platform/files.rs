//! Managed file storage. Imported files are copied under `<data>/files/` and
//! referenced by relative path, so backups/restores are portable across machines.

use crate::error::{AppError, AppResult};
use crate::state::AppPaths;
use std::path::{Component, Path, PathBuf};

/// Resolve a stored relative path, rejecting traversal or absolute paths.
pub fn resolve_managed(paths: &AppPaths, rel: &str) -> AppResult<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() || p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(AppError::invalid("Invalid managed file path."));
    }
    Ok(paths.files_dir.join(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal() {
        let paths = AppPaths::new(PathBuf::from("/data"));
        assert!(resolve_managed(&paths, "../etc/passwd").is_err());
        assert!(resolve_managed(&paths, "/etc/passwd").is_err());
        assert!(resolve_managed(&paths, "ab/cd.pdf").is_ok());
    }
}
