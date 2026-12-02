//! Profile, preferences and onboarding state (single settings row).

use crate::domain::clock::Clock;
use crate::domain::time::parse_tz;
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct StudyPrefs {
    pub simple_language: bool,
    pub no_tables: bool,
    pub examples_beneath_definitions: bool,
    pub extra_instructions: String,
}
impl Default for StudyPrefs {
    fn default() -> Self {
        Self { simple_language: true, no_tables: false, examples_beneath_definitions: true, extra_instructions: String::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SchedulePrefs {
    pub max_study_minutes_per_day: i64,
    pub min_block_minutes: i64,
    pub max_block_minutes: i64,
    pub break_minutes: i64,
    /// Preferred local study hours (soft constraint).
    pub preferred_start_minute: Option<i64>,
    pub preferred_end_minute: Option<i64>,
    pub horizon_days: i64,
    /// Local cutoff used when a deadline is entered as a date only (minutes after midnight; 1440 = end of day).
    pub date_only_cutoff_minute: i64,
    /// Automatically apply replans to future unlocked internal blocks (default: manual approval).
    pub auto_replan: bool,
}
impl Default for SchedulePrefs {
    fn default() -> Self {
        Self {
            max_study_minutes_per_day: 360,
            min_block_minutes: 30,
            max_block_minutes: 120,
            break_minutes: 10,
            preferred_start_minute: None,
            preferred_end_minute: None,
            horizon_days: 28,
            date_only_cutoff_minute: 23 * 60 + 59,
            auto_replan: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TimerPrefs {
    /// None = not decided yet (ask the user the first time the window is closed while a timer runs).
    pub close_to_tray: Option<bool>,
    pub checkpoint_seconds: i64,
    /// Wall-clock gaps longer than this between checkpoints are flagged as uncertain.
    pub gap_threshold_seconds: i64,
}
impl Default for TimerPrefs {
    fn default() -> Self {
        Self { close_to_tray: None, checkpoint_seconds: 30, gap_threshold_seconds: 120 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MasteryPrefs {
    /// Independent score ratio below which a topic is `relearn`.
    pub relearn_below: f64,
    /// Independent score ratio at or above which a topic counts as a pass.
    pub pass_at: f64,
    /// Minimum hours between the two independent passes needed for `mastered`.
    pub mastered_min_gap_hours: i64,
}
impl Default for MasteryPrefs {
    fn default() -> Self {
        Self { relearn_below: 0.5, pass_at: 0.9, mastered_min_gap_hours: 24 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearancePrefs {
    pub density: String, // "comfortable" | "compact"
    pub text_size: i64,  // 15 | 16 | 18
    pub reduce_motion: bool,
    pub sidebar_width: i64,
    pub sidebar_collapsed: bool,
}
impl Default for AppearancePrefs {
    fn default() -> Self {
        Self { density: "comfortable".into(), text_size: 16, reduce_motion: false, sidebar_width: 232, sidebar_collapsed: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CalendarPrefs {
    pub poll_minutes: i64,
}
impl Default for CalendarPrefs {
    fn default() -> Self {
        Self { poll_minutes: 5 }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub study: StudyPrefs,
    pub schedule: SchedulePrefs,
    pub timer: TimerPrefs,
    pub mastery: MasteryPrefs,
    pub appearance: AppearancePrefs,
    pub calendar: CalendarPrefs,
}

impl Preferences {
    pub fn validate(&self) -> AppResult<()> {
        let s = &self.schedule;
        if !(0..=1440).contains(&s.max_study_minutes_per_day) {
            return Err(AppError::invalid("Daily study limit must be between 0 and 24 hours."));
        }
        if s.min_block_minutes < 5 || s.min_block_minutes > s.max_block_minutes || s.max_block_minutes > 480 {
            return Err(AppError::invalid("Block sizes must satisfy 5 ≤ minimum ≤ maximum ≤ 480 minutes."));
        }
        if !(0..=120).contains(&s.break_minutes) {
            return Err(AppError::invalid("Breaks must be between 0 and 120 minutes."));
        }
        if !(1..=120).contains(&s.horizon_days) {
            return Err(AppError::invalid("Planning horizon must be between 1 and 120 days."));
        }
        if !(0..=1440).contains(&s.date_only_cutoff_minute) {
            return Err(AppError::invalid("Date-only cutoff must be a time of day."));
        }
        for m in [s.preferred_start_minute, s.preferred_end_minute].into_iter().flatten() {
            if !(0..=1440).contains(&m) {
                return Err(AppError::invalid("Preferred hours must be times of day."));
            }
        }
        let m = &self.mastery;
        if !(0.0..1.0).contains(&m.relearn_below) || !(m.relearn_below < m.pass_at && m.pass_at <= 1.0) {
            return Err(AppError::invalid("Mastery thresholds must satisfy 0 ≤ relearn < pass ≤ 100%."));
        }
        if !(1..=24 * 30).contains(&m.mastered_min_gap_hours) {
            return Err(AppError::invalid("The mastery interval must be between 1 hour and 30 days."));
        }
        if !(15..=600).contains(&self.timer.checkpoint_seconds) || self.timer.gap_threshold_seconds < self.timer.checkpoint_seconds * 2 {
            return Err(AppError::invalid("Timer checkpoint settings are out of range."));
        }
        if !matches!(self.appearance.density.as_str(), "comfortable" | "compact") || ![15, 16, 18].contains(&self.appearance.text_size) {
            return Err(AppError::invalid("Unsupported appearance setting."));
        }
        if !(1..=240).contains(&self.calendar.poll_minutes) {
            return Err(AppError::invalid("Calendar polling must be between 1 and 240 minutes."));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub profile_name: Option<String>,
    pub timezone: String,
    pub theme: String,
    pub week_start: i64,
    pub landing_page: String,
    pub onboarding_completed: bool,
    pub preferences: Preferences,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub profile_name: Option<Option<String>>,
    pub timezone: Option<String>,
    pub theme: Option<String>,
    pub week_start: Option<i64>,
    pub landing_page: Option<String>,
    pub preferences: Option<Preferences>,
}

/// Ensure the settings row exists. The renderer supplies the OS time zone
/// (`Intl.DateTimeFormat().resolvedOptions().timeZone`) on first launch.
pub fn ensure(db: &Db, clock: &dyn Clock, client_timezone: &str) -> AppResult<Settings> {
    let tz = if parse_tz(client_timezone).is_ok() { client_timezone } else { "UTC" };
    db.tx(|tx| {
        tx.execute(
            "INSERT INTO settings(id, timezone, updated_at) VALUES (1, ?1, ?2) ON CONFLICT(id) DO NOTHING",
            params![tz, clock.now_ms()],
        )?;
        tx.execute(
            "INSERT INTO ai_connection(id, updated_at) VALUES (1, ?1) ON CONFLICT(id) DO NOTHING",
            params![clock.now_ms()],
        )?;
        Ok(())
    })?;
    get(db)
}

pub fn get(db: &Db) -> AppResult<Settings> {
    db.with(|c| {
        let row = c
            .query_row(
                "SELECT profile_name, timezone, theme, week_start, landing_page, onboarding_completed_at, preferences_json
                 FROM settings WHERE id = 1",
                [],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<i64>>(5)?,
                        r.get::<_, String>(6)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| AppError::not_found("Settings"))?;
        // Unknown/legacy fields fall back to defaults rather than failing startup.
        let preferences: Preferences = serde_json::from_str(&row.6).unwrap_or_default();
        Ok(Settings {
            profile_name: row.0,
            timezone: row.1,
            theme: row.2,
            week_start: row.3,
            landing_page: row.4,
            onboarding_completed: row.5.is_some(),
            preferences,
        })
    })
}

pub fn update(db: &Db, clock: &dyn Clock, patch: SettingsPatch) -> AppResult<Settings> {
    let mut s = get(db)?;
    if let Some(n) = patch.profile_name {
        s.profile_name = n.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    }
    if let Some(tz) = patch.timezone {
        parse_tz(&tz)?;
        s.timezone = tz;
    }
    if let Some(t) = patch.theme {
        if !matches!(t.as_str(), "system" | "light" | "dark") {
            return Err(AppError::invalid("Theme must be system, light or dark."));
        }
        s.theme = t;
    }
    if let Some(w) = patch.week_start {
        if !(1..=7).contains(&w) {
            return Err(AppError::invalid("Week start must be a weekday."));
        }
        s.week_start = w;
    }
    if let Some(l) = patch.landing_page {
        if !matches!(l.as_str(), "overview" | "courses") {
            return Err(AppError::invalid("Unsupported landing page."));
        }
        s.landing_page = l;
    }
    let schedule_changed = patch.preferences.as_ref().map(|p| p.schedule != s.preferences.schedule).unwrap_or(false);
    if let Some(p) = patch.preferences {
        p.validate()?;
        s.preferences = p;
    }
    let prefs_json = serde_json::to_string(&s.preferences)?;
    db.tx(|tx| {
        tx.execute(
            "UPDATE settings SET profile_name = ?1, timezone = ?2, theme = ?3, week_start = ?4, landing_page = ?5,
                    preferences_json = ?6, updated_at = ?7 WHERE id = 1",
            params![s.profile_name, s.timezone, s.theme, s.week_start, s.landing_page, prefs_json, clock.now_ms()],
        )?;
        if schedule_changed {
            crate::services::planning_revision::bump(tx, "preferences")?;
        }
        Ok(())
    })?;
    get(db)
}

pub fn complete_onboarding(db: &Db, clock: &dyn Clock) -> AppResult<Settings> {
    db.with(|c| {
        c.execute(
            "UPDATE settings SET onboarding_completed_at = COALESCE(onboarding_completed_at, ?1) WHERE id = 1",
            params![clock.now_ms()],
        )?;
        Ok(())
    })?;
    get(db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;

    #[test]
    fn ensure_creates_row_with_valid_timezone_and_defaults() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(1_000);
        let s = ensure(&db, &clock, "Europe/Amsterdam").unwrap();
        assert_eq!(s.timezone, "Europe/Amsterdam");
        assert!(!s.onboarding_completed);
        assert_eq!(s.preferences, Preferences::default());
        // invalid tz falls back to UTC only on first creation
        let db2 = Db::open_in_memory().unwrap();
        assert_eq!(ensure(&db2, &clock, "Not/AZone").unwrap().timezone, "UTC");
    }

    #[test]
    fn update_validates_preferences() {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(1_000);
        ensure(&db, &clock, "UTC").unwrap();
        let mut p = Preferences::default();
        p.schedule.min_block_minutes = 200;
        p.schedule.max_block_minutes = 100;
        let err = update(&db, &clock, SettingsPatch { profile_name: None, timezone: None, theme: None, week_start: None, landing_page: None, preferences: Some(p) });
        assert!(err.is_err());
        let ok = update(&db, &clock, SettingsPatch { profile_name: Some(Some("  Sam ".into())), timezone: None, theme: Some("dark".into()), week_start: None, landing_page: None, preferences: None }).unwrap();
        assert_eq!(ok.profile_name.as_deref(), Some("Sam"));
        assert_eq!(ok.theme, "dark");
    }
}
