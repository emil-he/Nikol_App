//! Menu-bar extra (macOS) / system-tray icon (Windows) with timer controls, the
//! close-to-tray behaviour, and the background timer loops (checkpoint + tray
//! title ticker). The renderer derives the display from persisted timestamps;
//! these loops never change measured time except by recording uncertain gaps.

use crate::error::AppError;
use crate::services::{settings, timer};
use crate::state::AppState;
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime, WindowEvent};

pub const STATE_EVENT: &str = "timer://state";
pub const NEEDS_SAVE_EVENT: &str = "timer://needs-save";
pub const CLOSE_REQUESTED_EVENT: &str = "app://close-requested";
pub const QUIT_REQUESTED_EVENT: &str = "app://quit-requested";

/// Latest timer snapshot, cached for the cheap 1 s tray ticker.
#[derive(Default)]
pub struct TimerRuntime {
    pub last: Mutex<Option<timer::TimerState>>,
}

pub struct TrayHandles<R: Runtime> {
    pub tray: TrayIcon<R>,
    pub status: MenuItem<R>,
    pub start: MenuItem<R>,
    pub pause: MenuItem<R>,
    pub resume: MenuItem<R>,
    pub stop: MenuItem<R>,
    /// Last rendered (title, status, paused-icon) so the tray only changes on real changes.
    pub rendered: Mutex<(String, String, bool)>,
}

pub fn setup<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "tray:status", "No timer running", false, None::<&str>)?;
    let start = MenuItem::with_id(app, "tray:start", "Start Timer", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "tray:pause", "Pause", false, None::<&str>)?;
    let resume = MenuItem::with_id(app, "tray:resume", "Resume", false, None::<&str>)?;
    let stop = MenuItem::with_id(app, "tray:stop", "Stop…", false, None::<&str>)?;
    let show = MenuItem::with_id(app, "tray:show", "Open StudySpace", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "tray:quit", "Quit StudySpace", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&status, &PredefinedMenuItem::separator(app)?, &start, &pause, &resume, &stop, &PredefinedMenuItem::separator(app)?, &show, &quit],
    )?;
    let mut builder = TrayIconBuilder::with_id("studyspace-timer").menu(&menu).tooltip("StudySpace");
    #[cfg(target_os = "macos")]
    {
        let icon = tauri::image::Image::from_bytes(include_bytes!("../../icons/tray-template.png"))?;
        builder = builder.icon(icon).icon_as_template(true).show_menu_on_left_click(true);
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        builder = builder.show_menu_on_left_click(false).on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    }
    let tray = builder.build(app)?;
    app.manage(TrayHandles { tray, status, start, pause, resume, stop, rendered: Mutex::new((String::new(), String::new(), false)) });
    Ok(())
}

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn elapsed_s(st: &timer::TimerState, now: i64) -> Option<(i64, String, String)> {
    let s = st.session.as_ref()?;
    let live = if s.state == "running" { ((now - st.snapshot_at).max(0)) / 1000 } else { 0 };
    let mut label = s.course_code.clone().unwrap_or_default();
    if let Some(ch) = &s.chapter_name {
        label = if label.is_empty() { ch.clone() } else { format!("{label} — {ch}") };
    }
    Some((s.net_s + live, label, s.state.clone()))
}

/// Menu-bar title text: minute resolution ("H:MM") so the status item never
/// changes width every second (proportional digits) and changes at most once a minute.
fn clock_text(secs: i64) -> String {
    format!("{}:{:02}", secs / 3600, (secs % 3600) / 60)
}

fn clock_text_full(secs: i64) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

/// Update menu enablement from a snapshot, then re-render the title/status.
pub fn refresh<R: Runtime>(app: &AppHandle<R>, st: &timer::TimerState) {
    if let Some(rt) = app.try_state::<TimerRuntime>() {
        *rt.last.lock().unwrap_or_else(|p| p.into_inner()) = Some(st.clone());
    }
    let Some(h) = app.try_state::<TrayHandles<R>>() else { return };
    let state = st.session.as_ref().map(|s| s.state.as_str()).unwrap_or("idle");
    let _ = h.start.set_enabled(state == "idle");
    let _ = h.pause.set_enabled(state == "running");
    let _ = h.resume.set_enabled(state == "paused");
    let _ = h.stop.set_enabled(state == "running" || state == "paused");
    tick(app);
}

/// Cheap refresh from the cached snapshot; only touches the native title/icon
/// when the rendered text or paused state actually changes.
pub fn tick<R: Runtime>(app: &AppHandle<R>) {
    let (Some(rt), Some(h)) = (app.try_state::<TimerRuntime>(), app.try_state::<TrayHandles<R>>()) else { return };
    let snap = rt.last.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let now = chrono::Utc::now().timestamp_millis();
    let (title, status, tooltip, paused) = match snap.as_ref().and_then(|s| elapsed_s(s, now)) {
        Some((secs, label, state)) => {
            let word = match state.as_str() {
                "running" => "Running",
                "paused" => "Paused",
                _ => "Stopped — open StudySpace to save",
            };
            let t = clock_text(secs);
            let status = if label.is_empty() { format!("{word} · {t}") } else { format!("{word} · {t} · {label}") };
            let tip = format!(
                "StudySpace — {} {}{}",
                word.to_lowercase(),
                clock_text_full(secs),
                if label.is_empty() { String::new() } else { format!(" · {label}") }
            );
            (t, status, tip, state == "paused")
        }
        None => (String::new(), "No timer running".to_string(), "StudySpace".to_string(), false),
    };
    let mut last = h.rendered.lock().unwrap_or_else(|p| p.into_inner());
    if last.0 != title || last.2 != paused {
        #[cfg(target_os = "macos")]
        {
            let _ = h.tray.set_title(if title.is_empty() { None } else { Some(title.clone()) });
            let bytes: &[u8] = if paused {
                include_bytes!("../../icons/tray-paused-template.png")
            } else {
                include_bytes!("../../icons/tray-template.png")
            };
            if let Ok(icon) = tauri::image::Image::from_bytes(bytes) {
                let _ = h.tray.set_icon(Some(icon));
                let _ = h.tray.set_icon_as_template(true);
            }
        }
    }
    if last.1 != status {
        let _ = h.status.set_text(&status);
    }
    // Windows has no tray title: elapsed time and state live in the tooltip.
    let _ = h.tray.set_tooltip(Some(tooltip));
    *last = (title, status, paused);
}

/// Persist-then-broadcast helper used by commands and tray actions.
pub fn publish<R: Runtime>(app: &AppHandle<R>, st: &timer::TimerState) {
    let _ = app.emit(STATE_EVENT, st);
    refresh(app, st);
}

fn tz_of(state: &AppState) -> String {
    settings::get(&state.db).map(|s| s.timezone).unwrap_or_else(|_| "UTC".into())
}

/// Tray menu items (ids prefixed `tray:`), routed from the app-wide menu handler.
pub fn handle_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let rid = crate::domain::clock::new_id();
    let clock = state.clock.as_ref();
    let result: Result<Option<timer::TimerState>, AppError> = match id {
        "tray:start" => timer::start(&state.db, clock, &rid, timer::Attribution::default(), &tz_of(&state)).map(Some),
        "tray:pause" => timer::pause(&state.db, clock, &rid).map(Some),
        "tray:resume" => timer::resume(&state.db, clock, &rid).map(Some),
        "tray:stop" => {
            let r = timer::stop(&state.db, clock, &rid);
            if r.is_ok() {
                show_main(app);
                let _ = app.emit(NEEDS_SAVE_EVENT, ());
            }
            r.map(Some)
        }
        "tray:show" => {
            show_main(app);
            Ok(None)
        }
        "tray:quit" => {
            request_quit(app);
            Ok(None)
        }
        _ => Ok(None),
    };
    match result {
        Ok(Some(st)) => publish(app, &st),
        Ok(None) => {}
        Err(e) => tracing::warn!("tray action {id} failed: {}", e.message),
    }
}

/// Main-window close: if a timer is active, follow the user's preference
/// (keep running in the menu bar / quit), or ask the renderer when undecided.
pub fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else { return };
    if window.label() != "main" {
        return;
    }
    // macOS: closing the window never quits; the app stays in the Dock and menu
    // bar (Cmd-Q quits, asking first if a timer is active; see `request_quit`).
    #[cfg(target_os = "macos")]
    {
        api.prevent_close();
        let _ = window.hide();
    }
    #[cfg(not(target_os = "macos"))]
    close_requested_windows(window, api);
}

#[cfg(not(target_os = "macos"))]
fn close_requested_windows<R: Runtime>(window: &tauri::Window<R>, api: &tauri::CloseRequestApi) {
    let app = window.app_handle();
    let Some(state) = app.try_state::<AppState>() else { return };
    let active = timer::state(&state.db, state.clock.as_ref()).ok().and_then(|s| s.session).is_some();
    if !active {
        return; // normal close → app exits
    }
    let pref = settings::get(&state.db).ok().and_then(|s| s.preferences.timer.close_to_tray);
    match pref {
        Some(true) => {
            api.prevent_close();
            let _ = window.hide();
        }
        Some(false) => {
            let _ = timer::checkpoint_now(&state.db, state.clock.as_ref());
        }
        None => {
            api.prevent_close();
            let _ = app.emit(CLOSE_REQUESTED_EVENT, ());
        }
    }
}

fn timer_active<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_state::<AppState>()
        .and_then(|s| timer::state(&s.db, s.clock.as_ref()).ok())
        .and_then(|s| s.session)
        .is_some()
}

/// Quit, or (if a timer is active) show the window and ask first
/// (Cancel / Pause & Quit / Quit). The answer arrives via `app_quit`.
pub fn request_quit<R: Runtime>(app: &AppHandle<R>) {
    if timer_active(app) {
        show_main(app);
        let _ = app.emit(QUIT_REQUESTED_EVENT, ());
    } else {
        if let Some(state) = app.try_state::<AppState>() {
            let _ = timer::checkpoint_now(&state.db, state.clock.as_ref());
        }
        app.exit(0);
    }
}

/// `RunEvent::ExitRequested`: user-initiated quits (Cmd-Q / app menu, `code == None`)
/// are intercepted while a timer is active; programmatic `app.exit(code)` passes.
pub fn on_exit_requested<R: Runtime>(app: &AppHandle<R>, api: &tauri::ExitRequestApi, code: Option<i32>) {
    if code.is_none() && timer_active(app) {
        api.prevent_exit();
        show_main(app);
        let _ = app.emit(QUIT_REQUESTED_EVENT, ());
    }
}

/// Start the checkpoint loop and the tray ticker; run startup recovery first.
pub fn start_background<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        {
            let state = handle.state::<AppState>();
            let threshold = settings::get(&state.db).map(|s| s.preferences.timer.gap_threshold_seconds).unwrap_or(120);
            match timer::recover_on_startup(&state.db, state.clock.as_ref(), threshold) {
                Ok(true) => tracing::info!("recovered an active timer with an uncertain gap"),
                Ok(false) => {}
                Err(e) => tracing::warn!("timer recovery failed: {}", e.message),
            }
            if let Ok(st) = timer::state(&state.db, state.clock.as_ref()) {
                publish(&handle, &st);
            }
        }
        loop {
            let (every, threshold) = {
                let state = handle.state::<AppState>();
                settings::get(&state.db)
                    .map(|s| (s.preferences.timer.checkpoint_seconds, s.preferences.timer.gap_threshold_seconds))
                    .unwrap_or((30, 120))
            };
            tokio::time::sleep(Duration::from_secs(every.clamp(15, 600) as u64)).await;
            let state = handle.state::<AppState>();
            match timer::checkpoint(&state.db, state.clock.as_ref(), threshold) {
                Ok(true) => {
                    if let Ok(st) = timer::state(&state.db, state.clock.as_ref()) {
                        publish(&handle, &st);
                    }
                }
                Ok(false) => {}
                Err(e) => tracing::warn!("timer checkpoint failed: {}", e.message),
            }
        }
    });
    let ticker = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            tick(&ticker);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_text_formats() {
        assert_eq!(clock_text(0), "0:00");
        assert_eq!(clock_text(4038), "1:07");
        assert_eq!(clock_text_full(4038), "1:07:18");
    }
}
