//! Single source of truth for turning cached external calendar events into busy
//! intervals (spec §11 default busy handling; SCHEDULING_ENGINE §3.4). Used by the
//! planner (free-slot construction) and by calendar sync (deciding whether a sync
//! changed availability enough to require replanning).
//!
//! Rules:
//! * accepted / needsAction / no-attendee timed events that are `opaque` block time;
//! * `transparent` ("Show me as: Available") never blocks;
//! * `cancelled` events and events the user `declined` never block;
//! * `tentative` (event status or the user's own response) blocks only if the
//!   calendar's `tentative_busy` policy is on;
//! * all-day events block only if the calendar's `all_day_busy` policy is on, as
//!   whole local days in the event/calendar time zone with an **exclusive** end date;
//! * privacy mode (`privacy_generic`) or an empty title shows the label "Busy".

use crate::domain::scheduler::BusyIn;
use crate::domain::time::{local_day_start_ms, parse_date, parse_tz};
use chrono_tz::Tz;

#[derive(Clone, Debug)]
pub struct EventRow {
    pub event_id: String,
    pub summary: String,
    pub calendar: String,
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
    pub all_day: bool,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub status: String,
    pub transparency: String,
    pub self_response: Option<String>,
    pub tentative_busy: bool,
    pub all_day_busy: bool,
    pub privacy_generic: bool,
    pub timezone: Option<String>,
}

/// Returns `(busy interval, calendar name, is_all_day)` sorted by start then id.
pub fn busy_from_events(rows: &[EventRow], default_tz: Tz) -> Vec<(BusyIn, String, bool)> {
    let mut out = Vec::new();
    for e in rows {
        if e.status == "cancelled" || e.transparency == "transparent" || e.self_response.as_deref() == Some("declined") {
            continue;
        }
        let tentative = e.status == "tentative" || e.self_response.as_deref() == Some("tentative");
        if tentative && !e.tentative_busy {
            continue;
        }
        let label = if e.privacy_generic || e.summary.trim().is_empty() { "Busy".to_string() } else { e.summary.clone() };
        if e.all_day {
            if !e.all_day_busy {
                continue;
            }
            let tz = e.timezone.as_deref().and_then(|t| parse_tz(t).ok()).unwrap_or(default_tz);
            let (Some(sd), Some(ed)) = (e.start_date.as_deref().and_then(|d| parse_date(d).ok()), e.end_date.as_deref().and_then(|d| parse_date(d).ok())) else {
                continue;
            };
            let (s, en) = (local_day_start_ms(sd, tz), local_day_start_ms(ed, tz)); // end date is exclusive
            if en > s {
                out.push((BusyIn { id: e.event_id.clone(), label, start: s, end: en }, e.calendar.clone(), true));
            }
        } else if let (Some(s), Some(en)) = (e.start_at, e.end_at) {
            if en > s {
                out.push((BusyIn { id: e.event_id.clone(), label, start: s, end: en }, e.calendar.clone(), false));
            }
        }
    }
    out.sort_by(|a, b| (a.0.start, &a.0.id).cmp(&(b.0.start, &b.0.id)));
    out
}

/// Merged busy time inside `[from, to)` as a canonical list of half-open intervals.
/// Two syncs that produce the same signature did not change availability, so no
/// replanning is triggered (labels and event ids are deliberately ignored).
pub fn busy_signature(busy: &[(BusyIn, String, bool)], from: i64, to: i64) -> Vec<(i64, i64)> {
    let mut ivs: Vec<(i64, i64)> = busy
        .iter()
        .filter(|(b, _, _)| b.end > from && b.start < to)
        .map(|(b, _, _)| (b.start.max(from), b.end.min(to)))
        .collect();
    ivs.sort();
    let mut merged: Vec<(i64, i64)> = Vec::new();
    for (s, e) in ivs {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(id: &str) -> EventRow {
        EventRow {
            event_id: id.into(),
            summary: "Standup".into(),
            calendar: "Work".into(),
            start_at: Some(10),
            end_at: Some(20),
            all_day: false,
            start_date: None,
            end_date: None,
            status: "confirmed".into(),
            transparency: "opaque".into(),
            self_response: None,
            tentative_busy: true,
            all_day_busy: false,
            privacy_generic: false,
            timezone: None,
        }
    }

    #[test]
    fn tentative_response_follows_calendar_policy() {
        let tz = parse_tz("UTC").unwrap();
        let mut r = base("x");
        r.self_response = Some("tentative".into());
        assert_eq!(busy_from_events(&[r.clone()], tz).len(), 1);
        r.tentative_busy = false;
        assert!(busy_from_events(&[r], tz).is_empty());
    }

    #[test]
    fn all_day_uses_calendar_zone_and_exclusive_end() {
        let tz = parse_tz("UTC").unwrap();
        let mut r = base("a");
        r.all_day = true;
        r.all_day_busy = true;
        r.start_date = Some("2026-12-07".into());
        r.end_date = Some("2026-12-09".into());
        r.timezone = Some("America/New_York".into());
        let out = busy_from_events(&[r], tz);
        assert_eq!(out[0].0.end - out[0].0.start, 2 * 86_400_000);
        // Midnight New York = 05:00 UTC in December.
        assert_eq!(out[0].0.start % 86_400_000, 5 * 3_600_000);
    }

    #[test]
    fn signature_merges_and_ignores_labels() {
        let tz = parse_tz("UTC").unwrap();
        let mut a = base("a");
        a.start_at = Some(0);
        a.end_at = Some(10);
        let mut b = base("b");
        b.start_at = Some(5);
        b.end_at = Some(20);
        b.summary = "Different".into();
        let sig = busy_signature(&busy_from_events(&[a, b], tz), 0, 100);
        assert_eq!(sig, vec![(0, 20)]);
        assert!(busy_signature(&[], 0, 100).is_empty());
    }
}
