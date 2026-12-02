//! StudySpace backend.
//!
//! Layers (see docs/ARCHITECTURE.md):
//! `commands` (typed Tauri IPC) → `services` (application logic, transactions)
//! → `domain` (pure, deterministic engines) + `persistence` (SQLite) →
//! `providers` (ChatGPT, Google Calendar adapters) and `platform` (OS: vault, files, tray).

pub mod commands;
pub mod domain;
pub mod error;
pub mod persistence;
pub mod platform;
pub mod providers;
pub mod services;
pub mod state;

use crate::domain::clock::SystemClock;
use crate::persistence::db::Db;
use crate::state::{AppPaths, AppState};
use std::sync::Arc;
use tauri::Manager;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "studyspace_lib=info".into()),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            // STUDYSPACE_DATA_DIR overrides the data location for development, tests and
            // screenshot automation, so they never touch the owner's real data.
            let data_dir = match std::env::var_os("STUDYSPACE_DATA_DIR") {
                Some(dir) => std::path::PathBuf::from(dir),
                None => app.path().app_data_dir().expect("no app data directory available"),
            };
            let paths = AppPaths::new(data_dir);
            paths.ensure()?;
            let db = Db::open(&paths.db_path, Some(&paths.backups_dir)).map_err(|e| e.message.clone())?;
            tracing::info!("data directory: {}", paths.data_dir.display());
            let db = Arc::new(db);
            let clock: crate::domain::clock::SharedClock = Arc::new(SystemClock);
            // ai / tutor: anything left mid-stream by a crash or quit becomes an interrupted draft.
            let _ = services::tutor::recover_interrupted(&db);
            app.manage(providers::ai::AiState::new(Arc::new(providers::ai::chatgpt::ChatGptProvider::new(
                db.clone(),
                clock.clone(),
                Arc::new(providers::ai::token_store::KeyringStore::default()),
            ))));
            app.manage(AppState { db, clock, paths });
            #[cfg(target_os = "macos")]
            {
                let menu = platform::menu::build(app.handle())?;
                app.set_menu(menu)?;
            }
            Ok(())
        })
        .on_menu_event(|app, event| platform::menu::forward_event(app, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            // core
            commands::core::app_bootstrap,
            commands::core::settings_get,
            commands::core::settings_update,
            commands::core::onboarding_complete,
            commands::core::sidebar_counts,
            // courses
            commands::courses::semester_list,
            commands::courses::semester_create,
            commands::courses::course_list,
            commands::courses::course_get,
            commands::courses::course_create,
            commands::courses::course_update,
            commands::courses::course_set_pinned,
            commands::courses::course_touch,
            commands::courses::course_set_archived,
            commands::courses::course_delete_preview,
            commands::courses::course_delete_permanently,
            commands::courses::chapter_list,
            commands::courses::chapter_create,
            commands::courses::chapter_update,
            commands::courses::chapter_reorder,
            commands::courses::chapter_set_archived,
            commands::courses::topic_list,
            commands::courses::topic_create,
            commands::courses::topic_update,
            commands::courses::topic_set_status,
            commands::courses::topic_archive,
            // availability
            commands::availability::availability_list,
            commands::availability::availability_create,
            commands::availability::availability_update,
            commands::availability::availability_delete,
            commands::availability::availability_exception_list,
            commands::availability::availability_exception_create,
            commands::availability::availability_exception_delete,
            // documents
            commands::documents::document_list,
            commands::documents::document_versions,
            commands::documents::document_import,
            commands::documents::document_update,
            commands::documents::document_set_deleted,
            commands::documents::document_purge,
            commands::documents::document_pending,
            commands::documents::document_begin_extraction,
            commands::documents::document_read_bytes,
            commands::documents::document_ingest_pages,
            commands::documents::document_ingest_manual_text,
            commands::documents::document_mark_failed,
            commands::documents::document_cancel,
            commands::documents::document_retry,
            commands::documents::document_text,
            commands::documents::document_search,
            commands::documents::source_resolve,
            // ai
            commands::ai::ai_status,
            commands::ai::ai_connect,
            commands::ai::ai_connect_cancel,
            commands::ai::ai_disconnect,
            commands::ai::ai_refresh_models,
            commands::ai::ai_set_model,
            commands::ai::ai_mark_welcome_shown,
            commands::ai::ai_cancel,
            commands::ai::ai_context_preview,
            commands::ai::inventory_propose,
            // tutor
            commands::ai::conversation_list,
            commands::ai::conversation_create,
            commands::ai::conversation_rename,
            commands::ai::conversation_archive,
            commands::ai::message_list,
            commands::ai::tutor_send,
        ])
        .run(tauri::generate_context!())
        .expect("error while running StudySpace");
}
