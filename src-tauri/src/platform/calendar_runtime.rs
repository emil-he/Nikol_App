//! Calendar sync runtime: background polling while the app runs, focus/manual
//! triggers, connect cancellation, and `calendar://status` / `calendar://changed`
//! events. Sync logic itself lives in `services::calendar_sync`.

use crate::domain::clock::SharedClock;
use crate::error::AppResult;
use crate::persistence::db::Db;
use crate::platform::keychain::KeyringStore;
use crate::providers::google::GoogleEndpoints;
use crate::services::calendar_sync::{CalendarService, CalendarStatus, SyncReport};
use crate::services::settings;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

pub const STATUS_EVENT: &str = "calendar://status";
/// Emitted when a sync or a calendar choice changed busy time (planner should refresh).
pub const CHANGED_EVENT: &str = "calendar://changed";
/// Minimum gap between focus-triggered syncs.
const FOCUS_DEBOUNCE_MS: i64 = 120_000;
const MAX_BACKOFF_S: u64 = 3600;

pub struct CalendarRuntime {
    pub svc: Arc<CalendarService>,
    connect_cancel: Mutex<Option<Arc<Notify>>>,
    wake: Notify,
    last_trigger: AtomicI64,
    fail_streak: AtomicU32,
}

impl CalendarRuntime {
    pub fn new(db: Arc<Db>, clock: SharedClock) -> Self {
        let svc = CalendarService::new(db, clock, Arc::new(KeyringStore::default()), GoogleEndpoints::from_env());
        Self { svc: Arc::new(svc), connect_cancel: Mutex::new(None), wake: Notify::new(), last_trigger: AtomicI64::new(0), fail_streak: AtomicU32::new(0) }
    }

    pub fn begin_connect(&self) -> Arc<Notify> {
        let n = Arc::new(Notify::new());
        *self.connect_cancel.lock().unwrap() = Some(n.clone());
        n
    }

    pub fn cancel_connect(&self) {
        if let Some(n) = self.connect_cancel.lock().unwrap().take() {
            n.notify_waiters();
        }
    }

    /// Ask the polling loop to sync now (manual refresh, newly selected calendar).
    pub fn wake_now(&self) {
        self.wake.notify_one();
    }

    /// Debounced trigger used when the window regains focus.
    pub fn on_focus(&self, now_ms: i64) {
        let last = self.last_trigger.load(Ordering::SeqCst);
        if now_ms - last >= FOCUS_DEBOUNCE_MS {
            self.last_trigger.store(now_ms, Ordering::SeqCst);
            self.wake.notify_one();
        }
    }
}

fn poll_minutes(app: &AppHandle) -> i64 {
    app.try_state::<crate::state::AppState>()
        .and_then(|s| settings::get(&s.db).ok())
        .map(|s| s.preferences.calendar.poll_minutes)
        .unwrap_or(5)
}

pub fn status(app: &AppHandle) -> AppResult<CalendarStatus> {
    let rt = app.state::<CalendarRuntime>();
    rt.svc.status(poll_minutes(app), rt.svc.is_syncing())
}

pub fn emit_status(app: &AppHandle) {
    if let Ok(st) = status(app) {
        let _ = app.emit(STATUS_EVENT, st);
    }
}

pub fn emit_changed(app: &AppHandle) {
    let _ = app.emit(CHANGED_EVENT, ());
}

/// Run one sync for all connected accounts and publish status.
pub async fn sync_and_emit(app: &AppHandle) -> AppResult<SyncReport> {
    let svc = app.state::<CalendarRuntime>().svc.clone();
    emit_status(app);
    let result = svc.sync_all().await;
    let rt = app.state::<CalendarRuntime>();
    rt.last_trigger.store(svc.clock.now_ms(), Ordering::SeqCst);
    match &result {
        Ok(r) if r.errors.is_empty() => rt.fail_streak.store(0, Ordering::SeqCst),
        _ => {
            rt.fail_streak.fetch_add(1, Ordering::SeqCst);
        }
    }
    if let Ok(r) = &result {
        if r.availability_changed {
            emit_changed(app);
        }
    }
    emit_status(app);
    result
}

/// Poll on launch and every `preferences.calendar.pollMinutes` while the app runs.
/// Failures back off exponentially (capped at 1 h). Google push channels need a
/// public webhook and are out of scope (spec §11), so nothing syncs while closed.
pub fn start_polling(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        loop {
            let _ = sync_and_emit(&app).await;
            let rt = app.state::<CalendarRuntime>();
            let base = (poll_minutes(&app).max(1) as u64) * 60;
            let streak = rt.fail_streak.load(Ordering::SeqCst).min(6);
            let delay = if streak == 0 { base } else { (base << streak).min(MAX_BACKOFF_S) };
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(delay)) => {}
                _ = rt.wake.notified() => {}
            }
        }
    });
}
