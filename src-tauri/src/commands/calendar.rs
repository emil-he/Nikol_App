//! Google Calendar (read-only) commands. Tokens and the OAuth client never leave Rust.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::calendar_runtime::{self as rt, CalendarRuntime};
use crate::services::calendar_sync::{CalendarStatus, SyncReport};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
pub async fn calendar_status(app: AppHandle) -> AppResult<CalendarStatus> {
    rt::status(&app)
}

#[tauri::command]
pub async fn calendar_set_client(app: AppHandle, runtime: State<'_, CalendarRuntime>, client_id: String, client_secret: Option<String>) -> AppResult<CalendarStatus> {
    runtime.svc.set_client_config(&client_id, client_secret)?;
    rt::emit_status(&app);
    rt::status(&app)
}

#[tauri::command]
pub async fn calendar_clear_client(app: AppHandle, runtime: State<'_, CalendarRuntime>) -> AppResult<CalendarStatus> {
    runtime.svc.clear_client_config()?;
    rt::emit_status(&app);
    rt::status(&app)
}

/// Opens the system browser for Google sign-in and waits for the loopback callback.
#[tauri::command]
pub async fn calendar_connect(app: AppHandle, runtime: State<'_, CalendarRuntime>) -> AppResult<CalendarStatus> {
    let cancel = runtime.begin_connect();
    let opener_app = app.clone();
    runtime
        .svc
        .connect(
            move |url| {
                opener_app
                    .opener()
                    .open_url(url, None::<&str>)
                    .map_err(|e| AppError::new(ErrorCode::Internal, format!("Could not open the browser: {e}")))
            },
            cancel,
        )
        .await?;
    // The browser is frontmost after the redirect (especially on macOS): bring StudySpace back.
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
    runtime.wake_now();
    rt::emit_status(&app);
    rt::status(&app)
}

#[tauri::command]
pub async fn calendar_connect_cancel(runtime: State<'_, CalendarRuntime>) -> AppResult<()> {
    runtime.cancel_connect();
    Ok(())
}

#[tauri::command]
pub async fn calendar_sync_now(app: AppHandle) -> AppResult<SyncReport> {
    rt::sync_and_emit(&app).await
}

/// Window regained focus: sync if the last sync is older than the debounce interval.
#[tauri::command]
pub async fn calendar_focus(runtime: State<'_, CalendarRuntime>) -> AppResult<()> {
    runtime.on_focus(runtime.svc.clock.now_ms());
    Ok(())
}

#[tauri::command]
pub async fn calendar_set_selected(app: AppHandle, runtime: State<'_, CalendarRuntime>, calendar_id: String, selected: bool) -> AppResult<CalendarStatus> {
    if runtime.svc.set_selected(&calendar_id, selected)? {
        rt::emit_changed(&app);
    }
    if selected {
        runtime.wake_now();
    }
    rt::emit_status(&app);
    rt::status(&app)
}

#[tauri::command]
pub async fn calendar_set_policy(
    app: AppHandle,
    runtime: State<'_, CalendarRuntime>,
    calendar_id: String,
    tentative_busy: bool,
    all_day_busy: bool,
    privacy_generic: bool,
) -> AppResult<CalendarStatus> {
    if runtime.svc.set_policy(&calendar_id, tentative_busy, all_day_busy, privacy_generic)? {
        rt::emit_changed(&app);
    }
    if !privacy_generic {
        runtime.wake_now();
    }
    rt::emit_status(&app);
    rt::status(&app)
}

/// `purge = true` also deletes cached calendars and events from this computer.
#[tauri::command]
pub async fn calendar_disconnect(app: AppHandle, runtime: State<'_, CalendarRuntime>, account_id: String, purge: bool) -> AppResult<CalendarStatus> {
    if runtime.svc.disconnect(&account_id, purge).await? {
        rt::emit_changed(&app);
    }
    rt::emit_status(&app);
    rt::status(&app)
}
