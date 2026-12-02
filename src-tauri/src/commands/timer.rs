//! Timer, session log and time-analytics commands. Every mutation that changes
//! the global timer broadcasts `timer://state` and refreshes the tray.

use crate::error::{AppError, AppResult};
use crate::platform::tray;
use crate::services::time_analytics::{self, History, RangeSpec, TimeAnalytics};
use crate::services::timer::{self, Attribution, ManualInput, SaveInput, SegmentInput, SessionDto, SessionEdit, TimerState};
use crate::services::settings;
use crate::state::AppState;
use tauri::{AppHandle, Manager, State};

fn tz(state: &AppState) -> AppResult<String> {
    Ok(settings::get(&state.db)?.timezone)
}

fn publish(app: &AppHandle, st: &TimerState) {
    tray::publish(app, st);
}

fn republish(app: &AppHandle, state: &AppState) {
    if let Ok(st) = timer::state(&state.db, state.clock.as_ref()) {
        publish(app, &st);
    }
}

#[tauri::command]
pub async fn timer_state(state: State<'_, AppState>) -> AppResult<TimerState> {
    timer::state(&state.db, state.clock.as_ref())
}

#[tauri::command]
pub async fn timer_start(app: AppHandle, state: State<'_, AppState>, request_id: String, attribution: Attribution) -> AppResult<TimerState> {
    let st = timer::start(&state.db, state.clock.as_ref(), &request_id, attribution, &tz(&state)?)?;
    publish(&app, &st);
    Ok(st)
}

#[tauri::command]
pub async fn timer_pause(app: AppHandle, state: State<'_, AppState>, request_id: String) -> AppResult<TimerState> {
    let st = timer::pause(&state.db, state.clock.as_ref(), &request_id)?;
    publish(&app, &st);
    Ok(st)
}

#[tauri::command]
pub async fn timer_resume(app: AppHandle, state: State<'_, AppState>, request_id: String) -> AppResult<TimerState> {
    let st = timer::resume(&state.db, state.clock.as_ref(), &request_id)?;
    publish(&app, &st);
    Ok(st)
}

#[tauri::command]
pub async fn timer_stop(app: AppHandle, state: State<'_, AppState>, request_id: String) -> AppResult<TimerState> {
    let st = timer::stop(&state.db, state.clock.as_ref(), &request_id)?;
    publish(&app, &st);
    Ok(st)
}

#[tauri::command]
pub async fn timer_save(app: AppHandle, state: State<'_, AppState>, request_id: String, input: SaveInput) -> AppResult<SessionDto> {
    let s = timer::save(&state.db, state.clock.as_ref(), &request_id, input)?;
    republish(&app, &state);
    Ok(s)
}

#[tauri::command]
pub async fn timer_discard(app: AppHandle, state: State<'_, AppState>, request_id: String) -> AppResult<TimerState> {
    let st = timer::discard(&state.db, state.clock.as_ref(), &request_id)?;
    publish(&app, &st);
    Ok(st)
}

#[tauri::command]
pub async fn timer_update_active(app: AppHandle, state: State<'_, AppState>, attribution: Attribution) -> AppResult<TimerState> {
    let st = timer::update_active(&state.db, state.clock.as_ref(), attribution)?;
    publish(&app, &st);
    Ok(st)
}

#[tauri::command]
pub async fn timer_set_start(app: AppHandle, state: State<'_, AppState>, started_at: i64) -> AppResult<TimerState> {
    let st = timer::set_active_start(&state.db, state.clock.as_ref(), started_at)?;
    publish(&app, &st);
    Ok(st)
}

#[tauri::command]
pub async fn timer_resolve_gap(app: AppHandle, state: State<'_, AppState>, gap_id: String, resolution: String) -> AppResult<SessionDto> {
    let s = timer::resolve_gap(&state.db, state.clock.as_ref(), &gap_id, &resolution)?;
    republish(&app, &state);
    Ok(s)
}

#[tauri::command]
pub async fn session_get(state: State<'_, AppState>, id: String) -> AppResult<SessionDto> {
    let now = state.clock.now_ms();
    state.db.with(|c| timer::load_session(c, &id, now))
}

#[tauri::command]
pub async fn session_create_manual(state: State<'_, AppState>, request_id: String, input: ManualInput) -> AppResult<SessionDto> {
    timer::create_manual(&state.db, state.clock.as_ref(), &request_id, input, &tz(&state)?)
}

#[tauri::command]
pub async fn session_update(state: State<'_, AppState>, id: String, edit: SessionEdit) -> AppResult<SessionDto> {
    timer::update_session(&state.db, state.clock.as_ref(), &id, edit)
}

#[tauri::command]
pub async fn session_set_deleted(state: State<'_, AppState>, id: String, deleted: bool) -> AppResult<()> {
    timer::set_deleted(&state.db, state.clock.as_ref(), &id, deleted)
}

#[tauri::command]
pub async fn session_set_segments(state: State<'_, AppState>, id: String, segments: Vec<SegmentInput>) -> AppResult<SessionDto> {
    timer::set_segments(&state.db, state.clock.as_ref(), &id, segments)
}

#[tauri::command]
pub async fn time_history(state: State<'_, AppState>, spec: RangeSpec) -> AppResult<History> {
    time_analytics::history(&state.db, state.clock.as_ref(), spec)
}

#[tauri::command]
pub async fn time_analytics(state: State<'_, AppState>, spec: RangeSpec) -> AppResult<TimeAnalytics> {
    time_analytics::time_analytics(&state.db, state.clock.as_ref(), spec)
}

/// Write the CSV to a path the user picked in the native save dialog.
#[tauri::command]
pub async fn time_export_csv(state: State<'_, AppState>, grants: State<'_, crate::platform::file_grants::FileGrants>, spec: RangeSpec, grant: String) -> AppResult<i64> {
    let p = grants.take(&grant, crate::platform::file_grants::Purpose::Save("csv"))?;
    if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("csv")) != Some(true) {
        return Err(AppError::invalid("Export files must use the .csv extension."));
    }
    if p.starts_with(&state.paths.data_dir) {
        return Err(AppError::invalid("Choose a location outside StudySpace's data folder."));
    }
    let (csv, rows) = time_analytics::export_csv(&state.db, state.clock.as_ref(), spec)?;
    // UTF-8 BOM so spreadsheet apps detect the encoding.
    std::fs::write(&p, format!("\u{feff}{csv}"))?;
    Ok(rows)
}

/// Answer to the "close while a timer runs" question.
#[tauri::command]
pub async fn app_close_choice(app: AppHandle, state: State<'_, AppState>, choice: String, remember: bool) -> AppResult<()> {
    let to_tray = match choice.as_str() {
        "tray" => true,
        "quit" => false,
        _ => return Err(AppError::invalid("Unknown choice.")),
    };
    if remember {
        let mut prefs = settings::get(&state.db)?.preferences;
        prefs.timer.close_to_tray = Some(to_tray);
        settings::update(
            &state.db,
            state.clock.as_ref(),
            settings::SettingsPatch { profile_name: None, timezone: None, theme: None, week_start: None, landing_page: None, preferences: Some(prefs) },
        )?;
    }
    if to_tray {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.hide();
        }
    } else {
        timer::checkpoint_now(&state.db, state.clock.as_ref())?;
        app.exit(0);
    }
    Ok(())
}

/// Answer to the quit-while-running question (Cmd-Q / "Quit StudySpace").
#[tauri::command]
pub async fn app_quit(app: AppHandle, state: State<'_, AppState>, pause_first: bool) -> AppResult<()> {
    if pause_first {
        if let Ok(st) = timer::pause(&state.db, state.clock.as_ref(), &crate::domain::clock::new_id()) {
            publish(&app, &st);
        }
    }
    timer::checkpoint_now(&state.db, state.clock.as_ref())?;
    app.exit(0);
    Ok(())
}
