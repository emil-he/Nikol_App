//! File-access grants (review L3).
//!
//! The renderer never hands the backend a raw filesystem path. Native open/save
//! dialogs are shown from Rust, and OS drag-and-drop paths are captured from the
//! window event in Rust; both register the chosen paths here and return opaque,
//! single-use tokens bound to a purpose. Commands that read or write user files
//! take a token and resolve it with [`FileGrants::take`]. A compromised renderer can
//! therefore only touch files the user explicitly picked or dropped, for the purpose
//! they were picked for.

use crate::error::{AppError, AppResult, ErrorCode};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Runtime, WindowEvent};
use tauri_plugin_dialog::DialogExt;

const TTL: Duration = Duration::from_secs(15 * 60);

/// What a grant may be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Read a course material (PDF / text / Markdown).
    Import,
    /// Read a backup archive.
    OpenBackup,
    /// Write a file with this extension.
    Save(&'static str),
}

impl Purpose {
    pub fn save_kind(kind: &str) -> AppResult<Self> {
        match kind {
            "backup" => Ok(Purpose::Save("zip")),
            "markdown" => Ok(Purpose::Save("md")),
            "ics" => Ok(Purpose::Save("ics")),
            "csv" => Ok(Purpose::Save("csv")),
            _ => Err(AppError::invalid("Unknown export type.")),
        }
    }
}

struct Grant {
    path: PathBuf,
    purpose: Purpose,
    issued: Instant,
}

#[derive(Default)]
pub struct FileGrants(Mutex<HashMap<String, Grant>>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrantedFile {
    pub token: String,
    /// File name only (never the full path) for display.
    pub name: String,
}

impl FileGrants {
    pub fn issue(&self, path: PathBuf, purpose: Purpose) -> GrantedFile {
        let token = crate::providers::chatgpt::oauth::random_token(24);
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        m.retain(|_, g| g.issued.elapsed() < TTL);
        m.insert(token.clone(), Grant { path, purpose, issued: Instant::now() });
        GrantedFile { token, name }
    }

    /// Resolve and consume a token for `purpose`. Unknown, expired, reused or
    /// wrong-purpose tokens are refused.
    pub fn take(&self, token: &str, purpose: Purpose) -> AppResult<PathBuf> {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let g = m.remove(token).ok_or_else(|| AppError::new(ErrorCode::PermissionDenied, "Choose the file again."))?;
        if g.issued.elapsed() >= TTL {
            return Err(AppError::new(ErrorCode::PermissionDenied, "That file choice expired. Choose the file again."));
        }
        if g.purpose != purpose {
            return Err(AppError::new(ErrorCode::PermissionDenied, "That file was chosen for something else."));
        }
        if let Purpose::Save(ext) = purpose {
            let ok = g.path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case(ext)).unwrap_or(false);
            if !ok {
                return Err(AppError::invalid(format!("Choose a location ending in .{ext}.")));
            }
        }
        Ok(g.path)
    }
}

/// Window drag-and-drop: capture the OS-provided paths here (not from the renderer)
/// and send the renderer tokens to import.
pub fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &WindowEvent) {
    if let WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
        let app = window.app_handle();
        if let Some(grants) = app.try_state::<FileGrants>() {
            let files: Vec<GrantedFile> = paths.iter().map(|p| grants.issue(p.clone(), Purpose::Import)).collect();
            let _ = app.emit("files://dropped", files);
        }
    }
}

const IMPORT_FILTER: (&str, &[&str]) = ("Course materials", &["pdf", "txt", "md", "markdown"]);

/// Show a native open dialog from Rust. `kind`: "import" | "import_one" | "backup".
pub async fn pick_open<R: Runtime>(app: &AppHandle<R>, kind: &str, title: Option<String>) -> AppResult<Vec<GrantedFile>> {
    let (purpose, multiple) = match kind {
        "import" => (Purpose::Import, true),
        "import_one" => (Purpose::Import, false),
        "backup" => (Purpose::OpenBackup, false),
        _ => return Err(AppError::invalid("Unknown file type.")),
    };
    let mut b = app.dialog().file();
    b = match purpose {
        Purpose::Import => b.add_filter(IMPORT_FILTER.0, IMPORT_FILTER.1),
        _ => b.add_filter("StudySpace backup", &["zip"]),
    };
    if let Some(t) = title {
        b = b.set_title(t);
    }
    let (tx, rx) = tokio::sync::oneshot::channel::<Vec<PathBuf>>();
    if multiple {
        b.pick_files(move |r| {
            let _ = tx.send(r.unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect());
        });
    } else {
        b.pick_file(move |r| {
            let _ = tx.send(r.and_then(|f| f.into_path().ok()).into_iter().collect());
        });
    }
    let paths = rx.await.unwrap_or_default();
    let grants = app.state::<FileGrants>();
    Ok(paths.into_iter().map(|p| grants.issue(p, purpose)).collect())
}

/// Show a native save dialog from Rust. `kind`: "backup" | "markdown" | "ics" | "csv".
pub async fn pick_save<R: Runtime>(app: &AppHandle<R>, kind: &str, default_name: &str, directory: Option<PathBuf>) -> AppResult<Option<GrantedFile>> {
    let purpose = Purpose::save_kind(kind)?;
    let Purpose::Save(ext) = purpose else { unreachable!() };
    let label = match ext {
        "zip" => "StudySpace backup",
        "md" => "Markdown",
        "ics" => "Calendar",
        _ => "CSV",
    };
    let safe_name: String = default_name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '-' } else { c }).collect();
    let mut b = app.dialog().file().add_filter(label, &[ext]).set_file_name(safe_name);
    if let Some(d) = directory.filter(|d| d.is_dir()) {
        b = b.set_directory(d);
    }
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<PathBuf>>();
    b.save_file(move |r| {
        let _ = tx.send(r.and_then(|f| f.into_path().ok()));
    });
    let Some(mut path) = rx.await.ok().flatten() else { return Ok(None) };
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    Ok(Some(app.state::<FileGrants>().issue(path, purpose)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_are_single_use_and_purpose_bound() {
        let g = FileGrants::default();
        let a = g.issue(PathBuf::from("/tmp/slides.pdf"), Purpose::Import);
        assert_eq!(a.name, "slides.pdf");
        assert!(g.take(&a.token, Purpose::OpenBackup).is_err(), "wrong purpose");
        // A refused attempt consumes the token too: no probing.
        assert!(g.take(&a.token, Purpose::Import).is_err());
        let b = g.issue(PathBuf::from("/tmp/slides.pdf"), Purpose::Import);
        assert_eq!(g.take(&b.token, Purpose::Import).unwrap(), PathBuf::from("/tmp/slides.pdf"));
        assert!(g.take(&b.token, Purpose::Import).is_err(), "single use");
        assert!(g.take("/etc/passwd", Purpose::Import).is_err(), "raw paths are not tokens");
        let s = g.issue(PathBuf::from("/tmp/out.txt"), Purpose::Save("csv"));
        assert!(g.take(&s.token, Purpose::Save("csv")).is_err(), "extension enforced");
    }
}
