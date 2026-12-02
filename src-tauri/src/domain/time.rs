//! Time-zone aware helpers. All persisted instants are UTC milliseconds; local
//! wall-clock concepts (dates, "09:00 on weekdays") are resolved here with the
//! IANA database so DST gaps and overlaps are handled explicitly.

use crate::error::{AppError, AppResult};
use chrono::{Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

pub const MS_PER_MIN: i64 = 60_000;
pub const MS_PER_HOUR: i64 = 3_600_000;
pub const MS_PER_DAY: i64 = 86_400_000;

pub fn parse_tz(name: &str) -> AppResult<Tz> {
    name.parse::<Tz>().map_err(|_| AppError::invalid(format!("Unknown time zone '{name}'.")))
}

pub fn parse_date(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| AppError::invalid(format!("Invalid date '{s}' (expected YYYY-MM-DD).")))
}

/// Resolve a local wall-clock time to a UTC instant.
///
/// * DST gap (time does not exist): the first valid instant after the gap.
/// * DST overlap (time occurs twice): the earlier occurrence.
pub fn local_to_utc_ms(date: NaiveDate, minute_of_day: i64, tz: Tz) -> i64 {
    let base = NaiveDateTime::new(date, NaiveTime::MIN) + Duration::minutes(minute_of_day);
    let mut probe = base;
    // Gaps are at most a few hours; step forward minute by minute (bounded).
    for _ in 0..(3 * 60 + 1) {
        match tz.from_local_datetime(&probe) {
            LocalResult::Single(dt) => return dt.with_timezone(&Utc).timestamp_millis(),
            LocalResult::Ambiguous(a, b) => return a.min(b).with_timezone(&Utc).timestamp_millis(),
            LocalResult::None => probe += Duration::minutes(1),
        }
    }
    // Unreachable for real zones; fall back to interpreting as UTC.
    Utc.from_utc_datetime(&base).timestamp_millis()
}

/// Start of the local day (00:00, or the first valid instant) as UTC ms.
pub fn local_day_start_ms(date: NaiveDate, tz: Tz) -> i64 {
    local_to_utc_ms(date, 0, tz)
}

/// Local calendar date containing the instant.
pub fn local_date(ms: i64, tz: Tz) -> NaiveDate {
    Utc.timestamp_millis_opt(ms).single().unwrap_or_default().with_timezone(&tz).date_naive()
}

/// Minutes after local midnight for the instant.
pub fn local_minute(ms: i64, tz: Tz) -> i64 {
    let dt = Utc.timestamp_millis_opt(ms).single().unwrap_or_default().with_timezone(&tz);
    let t = dt.time();
    (chrono::Timelike::hour(&t) * 60 + chrono::Timelike::minute(&t)) as i64
}

/// ISO weekday index, Monday = 0 … Sunday = 6.
pub fn weekday_index(date: NaiveDate) -> u32 {
    date.weekday().num_days_from_monday()
}

/// Split the half-open interval [start, end) at local midnights.
/// Returns (local date, start, end) pieces whose lengths sum to the input.
pub fn split_at_local_midnight(start: i64, end: i64, tz: Tz) -> Vec<(NaiveDate, i64, i64)> {
    let mut out = Vec::new();
    if end <= start {
        return out;
    }
    let mut cur = start;
    while cur < end {
        let d = local_date(cur, tz);
        let next_midnight = local_day_start_ms(d.succ_opt().unwrap_or(d), tz);
        let piece_end = next_midnight.min(end).max(cur + 1);
        out.push((d, cur, piece_end));
        cur = piece_end;
    }
    out
}

/// Resolve a date-only deadline using an explicit local cutoff (minutes after midnight).
/// A cutoff of 1440 means "end of day" = start of the following day.
pub fn resolve_date_only(date: NaiveDate, cutoff_minute: i64, tz: Tz) -> i64 {
    if cutoff_minute >= 1440 {
        local_day_start_ms(date.succ_opt().unwrap_or(date), tz)
    } else {
        local_to_utc_ms(date, cutoff_minute, tz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        parse_date(s).unwrap()
    }

    #[test]
    fn spring_forward_gap_moves_to_first_valid_instant() {
        // Europe/Amsterdam 2026-03-29: 02:00 -> 03:00
        let tz = parse_tz("Europe/Amsterdam").unwrap();
        let ms = local_to_utc_ms(d("2026-03-29"), 2 * 60 + 30, tz);
        assert_eq!(local_minute(ms, tz), 3 * 60);
    }

    #[test]
    fn fall_back_overlap_uses_earlier_instant() {
        // Europe/Amsterdam 2026-10-25: 03:00 -> 02:00, 02:30 happens twice.
        let tz = parse_tz("Europe/Amsterdam").unwrap();
        let ms = local_to_utc_ms(d("2026-10-25"), 2 * 60 + 30, tz);
        // Earlier occurrence is still CEST (UTC+2) => 00:30 UTC.
        let utc = Utc.timestamp_millis_opt(ms).unwrap();
        assert_eq!(utc.format("%H:%M").to_string(), "00:30");
    }

    #[test]
    fn split_across_midnight_preserves_total() {
        let tz = parse_tz("America/New_York").unwrap();
        let start = local_to_utc_ms(d("2026-12-01"), 23 * 60, tz);
        let end = start + 2 * MS_PER_HOUR;
        let parts = split_at_local_midnight(start, end, tz);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0, d("2026-12-01"));
        assert_eq!(parts[1].0, d("2026-12-02"));
        let total: i64 = parts.iter().map(|(_, s, e)| e - s).sum();
        assert_eq!(total, 2 * MS_PER_HOUR);
        assert_eq!(parts[0].2 - parts[0].1, MS_PER_HOUR);
    }

    #[test]
    fn dst_day_has_23_hours() {
        let tz = parse_tz("Europe/Amsterdam").unwrap();
        let a = local_day_start_ms(d("2026-03-29"), tz);
        let b = local_day_start_ms(d("2026-03-30"), tz);
        assert_eq!(b - a, 23 * MS_PER_HOUR);
    }

    #[test]
    fn date_only_end_of_day_is_next_midnight() {
        let tz = parse_tz("UTC").unwrap();
        let ms = resolve_date_only(d("2026-12-10"), 1440, tz);
        assert_eq!(ms, local_day_start_ms(d("2026-12-11"), tz));
        let ms2 = resolve_date_only(d("2026-12-10"), 23 * 60 + 59, tz);
        assert_eq!(ms - ms2, MS_PER_MIN);
    }
}
