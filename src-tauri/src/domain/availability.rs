//! Expand recurring local-time availability rules and date exceptions into
//! UTC intervals (DST-safe via `domain::time`). Pure: no I/O, no clock.

use crate::domain::intervals::{normalize, subtract, Iv};
use crate::domain::time::{local_day_start_ms, local_to_utc_ms, parse_date, parse_tz, weekday_index};
use chrono::{Duration, NaiveDate};
use chrono_tz::Tz;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct RuleIn {
    pub kind: String,
    pub label: String,
    pub weekdays: i64,
    pub start_minute: i64,
    pub end_minute: i64,
    pub timezone: String,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExceptionIn {
    pub date: String,
    pub kind: String,
    pub start_minute: Option<i64>,
    pub end_minute: Option<i64>,
    pub timezone: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LabeledIv {
    pub kind: String,
    pub label: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Expanded {
    /// Normalized study windows.
    pub windows: Vec<Iv>,
    /// Normalized union of protected time (sleep, commute, work, class, gym, break, other, busy exceptions).
    pub protected: Vec<Iv>,
    /// Protected intervals with their kind/label, for display (e.g. the planner's sleep band).
    pub protected_labeled: Vec<LabeledIv>,
}

fn tz_or(name: &str, fallback: Tz) -> Tz {
    parse_tz(name).unwrap_or(fallback)
}

fn date_in_range(d: NaiveDate, from: &Option<String>, until: &Option<String>) -> bool {
    if let Some(f) = from.as_deref().and_then(|s| parse_date(s).ok()) {
        if d < f {
            return false;
        }
    }
    if let Some(u) = until.as_deref().and_then(|s| parse_date(s).ok()) {
        if d > u {
            return false;
        }
    }
    true
}

fn rule_interval(d: NaiveDate, start_minute: i64, end_minute: i64, tz: Tz) -> Iv {
    let start = local_to_utc_ms(d, start_minute, tz);
    let end = if end_minute >= 1440 {
        local_day_start_ms(d + Duration::days(1), tz)
    } else if end_minute > start_minute {
        local_to_utc_ms(d, end_minute, tz)
    } else {
        local_to_utc_ms(d + Duration::days(1), end_minute, tz)
    };
    (start, end.max(start))
}

/// Expand rules over local dates covering `[from_ms, to_ms)` (one extra day each
/// side so rules crossing midnight are captured), clipped to that range.
pub fn expand(rules: &[RuleIn], exceptions: &[ExceptionIn], default_tz: Tz, from_ms: i64, to_ms: i64) -> Expanded {
    let first = crate::domain::time::local_date(from_ms, default_tz) - Duration::days(1);
    let last = crate::domain::time::local_date(to_ms, default_tz) + Duration::days(1);
    let mut windows = Vec::new();
    let mut protected_labeled = Vec::new();
    let mut d = first;
    while d <= last {
        let wd = weekday_index(d);
        for r in rules {
            if r.weekdays & (1 << wd) == 0 || !date_in_range(d, &r.valid_from, &r.valid_until) {
                continue;
            }
            let tz = tz_or(&r.timezone, default_tz);
            let iv = rule_interval(d, r.start_minute, r.end_minute, tz);
            if r.kind == "study_window" {
                windows.push(iv);
            } else {
                protected_labeled.push(LabeledIv { kind: r.kind.clone(), label: r.label.clone(), start: iv.0, end: iv.1 });
            }
        }
        d += Duration::days(1);
    }
    let mut windows = normalize(windows);
    // Exceptions.
    let mut day_off = Vec::new();
    for e in exceptions {
        let Ok(date) = parse_date(&e.date) else { continue };
        if date < first || date > last {
            continue;
        }
        let tz = tz_or(&e.timezone, default_tz);
        match e.kind.as_str() {
            "day_off" => day_off.push((local_day_start_ms(date, tz), local_day_start_ms(date + Duration::days(1), tz))),
            "busy" => {
                if let (Some(s), Some(en)) = (e.start_minute, e.end_minute) {
                    let iv = rule_interval(date, s, en, tz);
                    protected_labeled.push(LabeledIv { kind: "other_busy".into(), label: "Busy".into(), start: iv.0, end: iv.1 });
                }
            }
            "available" => {
                if let (Some(s), Some(en)) = (e.start_minute, e.end_minute) {
                    windows.push(rule_interval(date, s, en, tz));
                }
            }
            _ => {}
        }
    }
    windows = normalize(windows);
    windows = subtract(&windows, &normalize(day_off));
    let clip = |v: Vec<Iv>| crate::domain::intervals::clip(&normalize(v), from_ms, to_ms);
    let windows = clip(windows);
    protected_labeled.retain(|l| l.end > from_ms && l.start < to_ms);
    protected_labeled.sort_by(|a, b| (a.start, a.end, &a.kind).cmp(&(b.start, b.end, &b.kind)));
    let protected = clip(protected_labeled.iter().map(|l| (l.start, l.end)).collect());
    Expanded { windows, protected, protected_labeled }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::time::{local_minute, MS_PER_HOUR};

    fn rule(kind: &str, wd: i64, s: i64, e: i64, tz: &str) -> RuleIn {
        RuleIn { kind: kind.into(), label: String::new(), weekdays: wd, start_minute: s, end_minute: e, timezone: tz.into(), valid_from: None, valid_until: None }
    }

    #[test]
    fn sleep_crossing_midnight_and_weekday_filter() {
        let tz = parse_tz("UTC").unwrap();
        // 2026-12-07 is a Monday.
        let from = local_day_start_ms(parse_date("2026-12-07").unwrap(), tz);
        let to = from + 7 * 24 * MS_PER_HOUR;
        let ex = expand(
            &[rule("study_window", 0b0011111, 9 * 60, 17 * 60, "UTC"), rule("sleep", 127, 23 * 60, 7 * 60, "UTC")],
            &[],
            tz,
            from,
            to,
        );
        assert_eq!(ex.windows.len(), 5);
        assert_eq!(crate::domain::intervals::total(&ex.windows), 5 * 8 * MS_PER_HOUR);
        // Sleep: Sunday-night piece from the previous day + 7 nights clipped to the week.
        assert!(ex.protected.iter().all(|(s, e)| e > s));
        assert_eq!(local_minute(ex.protected[1].0, tz), 23 * 60);
    }

    #[test]
    fn exceptions_day_off_busy_available() {
        let tz = parse_tz("UTC").unwrap();
        let from = local_day_start_ms(parse_date("2026-12-07").unwrap(), tz);
        let to = from + 2 * 24 * MS_PER_HOUR;
        let ex = expand(
            &[rule("study_window", 127, 9 * 60, 17 * 60, "UTC")],
            &[
                ExceptionIn { date: "2026-12-07".into(), kind: "day_off".into(), start_minute: None, end_minute: None, timezone: "UTC".into() },
                ExceptionIn { date: "2026-12-08".into(), kind: "busy".into(), start_minute: Some(10 * 60), end_minute: Some(11 * 60), timezone: "UTC".into() },
                ExceptionIn { date: "2026-12-08".into(), kind: "available".into(), start_minute: Some(18 * 60), end_minute: Some(19 * 60), timezone: "UTC".into() },
            ],
            tz,
            from,
            to,
        );
        assert_eq!(ex.windows.len(), 2); // Monday removed; Tuesday 9–17 and 18–19
        assert_eq!(ex.protected, vec![(from + 34 * MS_PER_HOUR, from + 35 * MS_PER_HOUR)]);
    }

    #[test]
    fn dst_spring_forward_window_counts_real_time() {
        // Europe/Amsterdam 2026-03-29 (Sunday): 02:00 -> 03:00. Window 01:00–05:00 local = 3 real hours.
        let tz = parse_tz("Europe/Amsterdam").unwrap();
        let d = parse_date("2026-03-29").unwrap();
        let from = local_day_start_ms(d, tz);
        let ex = expand(&[rule("study_window", 1 << 6, 60, 5 * 60, "Europe/Amsterdam")], &[], tz, from, from + 24 * MS_PER_HOUR);
        assert_eq!(crate::domain::intervals::total(&ex.windows), 3 * MS_PER_HOUR);
    }
}
