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
            // A restore interrupted by a crash is rolled back (or finished) before the
            // database is opened (review L4).
            if let Err(e) = services::backup::recover_interrupted_restore(&paths) {
                tracing::error!("could not recover an interrupted restore: {}", e.message);
            }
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
            app.manage(platform::file_grants::FileGrants::default());
            // timer: menu-bar/tray controls, checkpoint loop and startup recovery (Phase 2)
            app.manage(platform::tray::TimerRuntime::default());
            platform::tray::setup(app.handle())?;
            platform::tray::start_background(app.handle());
            // calendar: Google Calendar read-only sync runtime and polling (Phase 4)
            {
                let st = app.state::<AppState>();
                app.manage(platform::calendar_runtime::CalendarRuntime::new(st.db.clone(), st.clock.clone()));
            }
            platform::calendar_runtime::start_polling(app.handle());
            #[cfg(target_os = "macos")]
            {
                let menu = platform::menu::build(app.handle())?;
                app.set_menu(menu)?;
            }
            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if id.starts_with("tray:") {
                platform::tray::handle_menu(app, id);
            } else {
                platform::menu::forward_event(app, id);
            }
        })
        .on_window_event(|window, event| {
            platform::tray::on_window_event(window, event);
            // OS drag-and-drop paths become import grants here, not in the renderer (L3).
            platform::file_grants::on_window_event(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            // core
            commands::core::app_bootstrap,
            // files (review L3)
            commands::files::file_pick_open,
            commands::files::file_pick_save,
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
            // timer
            commands::timer::timer_state,
            commands::timer::timer_start,
            commands::timer::timer_pause,
            commands::timer::timer_resume,
            commands::timer::timer_stop,
            commands::timer::timer_save,
            commands::timer::timer_discard,
            commands::timer::timer_update_active,
            commands::timer::timer_set_start,
            commands::timer::timer_resolve_gap,
            commands::timer::session_get,
            commands::timer::session_create_manual,
            commands::timer::session_update,
            commands::timer::session_set_deleted,
            commands::timer::session_set_segments,
            commands::timer::app_close_choice,
            commands::timer::app_quit,
            // analytics (time)
            commands::timer::time_history,
            commands::timer::time_analytics,
            commands::timer::time_export_csv,
            // planner (Phase 3)
            commands::planner::assessment_list,
            commands::planner::assessment_save,
            commands::planner::assessment_archive,
            commands::planner::assignment_list,
            commands::planner::assignment_save,
            commands::planner::assignment_archive,
            commands::planner::milestone_add,
            commands::planner::milestone_set_done,
            commands::planner::milestone_delete,
            commands::planner::task_list,
            commands::planner::task_save,
            commands::planner::task_set_status,
            commands::planner::task_archive,
            commands::planner::planner_view,
            commands::planner::planner_status,
            commands::planner::planner_preview,
            commands::planner::planner_get_plan,
            commands::planner::planner_apply,
            commands::planner::planner_discard,
            commands::planner::planner_undo,
            commands::planner::planner_auto,
            commands::planner::planner_review,
            commands::planner::planner_carry_forward,
            commands::planner::planner_export_ics,
            commands::planner::block_create,
            commands::planner::block_move,
            commands::planner::block_set_locked,
            commands::planner::block_skip,
            commands::planner::block_complete,
            commands::planner::block_delete,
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
            // calendar (Phase 4)
            commands::calendar::calendar_status,
            commands::calendar::calendar_set_client,
            commands::calendar::calendar_clear_client,
            commands::calendar::calendar_connect,
            commands::calendar::calendar_connect_cancel,
            commands::calendar::calendar_sync_now,
            commands::calendar::calendar_focus,
            commands::calendar::calendar_set_selected,
            commands::calendar::calendar_set_policy,
            commands::calendar::calendar_disconnect,
            // practice (Phase 6)
            commands::practice::round_list,
            commands::practice::round_get,
            commands::practice::round_create,
            commands::practice::round_create_default_plan,
            commands::practice::round_create_review,
            commands::practice::round_create_mixed_weak,
            commands::practice::round_update,
            commands::practice::round_archive,
            commands::practice::round_pause,
            commands::practice::question_generate,
            commands::practice::question_create_manual,
            commands::practice::question_history,
            commands::practice::practice_open,
            commands::practice::practice_goto,
            commands::practice::practice_save_draft,
            commands::practice::practice_hint,
            commands::practice::practice_reveal,
            commands::practice::practice_skip,
            commands::practice::practice_next,
            commands::practice::practice_try_again,
            commands::practice::practice_follow_up,
            commands::practice::practice_submit,
            commands::practice::practice_retry_evaluation,
            commands::practice::practice_cancel_evaluation,
            commands::practice::attempt_dispute,
            commands::practice::practice_resume_target,
            // revision (Phase 6)
            commands::practice::revision_flag,
            commands::practice::revision_list,
            commands::practice::revision_update,
            commands::practice::revision_workload,
            commands::practice::revision_export_csv,
            commands::practice::mastery_override,
            // cheatsheets (Phase 7)
            commands::cheatsheets::cheat_sheet_list,
            commands::cheatsheets::cheat_sheet_create,
            commands::cheatsheets::cheat_sheet_rename,
            commands::cheatsheets::cheat_sheet_archive,
            commands::cheatsheets::cheat_entry_list,
            commands::cheatsheets::cheat_entry_get,
            commands::cheatsheets::cheat_entry_lookup,
            commands::cheatsheets::cheat_entry_draft,
            commands::cheatsheets::cheat_entry_save,
            commands::cheatsheets::cheat_entry_merge,
            commands::cheatsheets::cheat_entry_update,
            commands::cheatsheets::cheat_entry_add_answer,
            commands::cheatsheets::cheat_entry_set_pinned,
            commands::cheatsheets::cheat_entry_reorder,
            commands::cheatsheets::cheat_entry_archive,
            commands::cheatsheets::cheat_entry_suggest,
            commands::cheatsheets::cheat_export_markdown,
            // backup (Phase 7)
            commands::cheatsheets::backup_status,
            commands::cheatsheets::backup_export,
            commands::cheatsheets::backup_inspect,
            commands::cheatsheets::backup_discard,
            commands::cheatsheets::backup_restore,
            // insights (Phase 8): dashboard, learning analytics, suggested tasks, example course
            commands::insights::dashboard_today,
            commands::insights::learning_analytics,
            commands::insights::suggestions_list,
            commands::insights::suggestions_for_assessment,
            commands::insights::suggestions_confirm,
            commands::insights::assignment_propose_tasks,
            commands::insights::revision_tasks_pending,
            commands::insights::example_course_status,
            commands::insights::example_course_create,
            commands::insights::example_course_remove,
        ])
        .build(tauri::generate_context!())
        .expect("error while building StudySpace")
        .run(|app, event| match event {
            // macOS: clicking the Dock icon re-opens a window hidden to the menu bar.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => platform::tray::show_main(app),
            tauri::RunEvent::ExitRequested { api, code, .. } => platform::tray::on_exit_requested(app, &api, code),
            tauri::RunEvent::Exit => {
                if let Some(state) = app.try_state::<AppState>() {
                    let _ = services::timer::checkpoint_now(&state.db, state.clock.as_ref());
                }
            }
            _ => {}
        });
}
