//! Pure study-session arithmetic (spec §12). No I/O, no clock: callers pass
//! every instant explicitly so results are deterministic and testable.
//!
//! * All intervals are half-open `[start, end)` in UTC milliseconds.
//! * Net duration = session span − pauses − uncertain gaps that are not
//!   explicitly included (+ credit for included backwards clock jumps).
//! * Seconds are integer and floored once, from the exact millisecond total.

use crate::domain::time::split_at_local_midnight;
use crate::error::{AppError, AppResult};
use chrono::NaiveDate;
use chrono_tz::Tz;
use std::collections::BTreeMap;

/// Longest single session the app accepts (manual entries and edits).
pub const MAX_SESSION_MS: i64 = 16 * 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Interval {
    pub start: i64,
    pub end: i64,
}

impl Interval {
    pub fn new(start: i64, end: i64) -> Self {
        Self { start, end }
    }
    pub fn len(&self) -> i64 {
        (self.end - self.start).max(0)
    }
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }
    pub fn intersect(&self, other: &Interval) -> Option<Interval> {
        let s = self.start.max(other.start);
        let e = self.end.min(other.end);
        (e > s).then_some(Interval::new(s, e))
    }
}

/// Sorted union of intervals (overlapping or touching intervals are merged).
pub fn merge(mut v: Vec<Interval>) -> Vec<Interval> {
    v.retain(|i| !i.is_empty());
    v.sort();
    let mut out: Vec<Interval> = Vec::with_capacity(v.len());
    for i in v {
        match out.last_mut() {
            Some(last) if i.start <= last.end => last.end = last.end.max(i.end),
            _ => out.push(i),
        }
    }
    out
}

/// `base` minus the union of `holes`.
pub fn subtract(base: Interval, holes: &[Interval]) -> Vec<Interval> {
    let mut out = Vec::new();
    let mut cursor = base.start;
    for h in merge(holes.to_vec()) {
        if h.end <= cursor || h.start >= base.end {
            continue;
        }
        if h.start > cursor {
            out.push(Interval::new(cursor, h.start.min(base.end)));
        }
        cursor = cursor.max(h.end);
        if cursor >= base.end {
            break;
        }
    }
    if cursor < base.end {
        out.push(Interval::new(cursor, base.end));
    }
    out
}

pub fn total_ms(v: &[Interval]) -> i64 {
    v.iter().map(Interval::len).sum()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapReason {
    AppNotRunning,
    Suspended,
    ClockJump,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapResolution {
    Pending,
    Included,
    Excluded,
}

#[derive(Debug, Clone, Copy)]
pub struct Gap {
    pub interval: Interval,
    pub reason: GapReason,
    pub resolution: GapResolution,
}

/// Everything needed to compute a session's measured time.
#[derive(Debug, Clone)]
pub struct SessionTimes {
    pub started_at: i64,
    /// `None` while running/paused: the caller's `now` closes the span.
    pub ended_at: Option<i64>,
    /// `(start, end)`; `end = None` for a currently open pause.
    pub pauses: Vec<(i64, Option<i64>)>,
    pub gaps: Vec<Gap>,
}

impl SessionTimes {
    /// Effective end of the session span at `now`.
    pub fn span_end(&self, now: i64) -> i64 {
        self.ended_at.unwrap_or(now).max(self.started_at)
    }

    /// Active (counted) intervals at `now`.
    ///
    /// Uncertain time (`app_not_running` / `suspended` gaps) is excluded unless
    /// the user explicitly included it — pending counts as excluded, so sleep is
    /// never added automatically.
    pub fn active_intervals(&self, now: i64) -> Vec<Interval> {
        let end = self.span_end(now);
        let span = Interval::new(self.started_at, end);
        let mut holes: Vec<Interval> = self
            .pauses
            .iter()
            .map(|(s, e)| Interval::new(*s, e.unwrap_or(end)))
            .collect();
        for g in &self.gaps {
            if g.reason != GapReason::ClockJump && g.resolution != GapResolution::Included {
                holes.push(g.interval);
            }
        }
        subtract(span, &holes)
    }

    /// Extra time credited for backwards clock jumps the user chose to include.
    pub fn clock_jump_credit_ms(&self) -> i64 {
        self.gaps
            .iter()
            .filter(|g| g.reason == GapReason::ClockJump && g.resolution == GapResolution::Included)
            .map(|g| g.interval.len())
            .sum()
    }

    pub fn net_ms(&self, now: i64) -> i64 {
        total_ms(&self.active_intervals(now)) + self.clock_jump_credit_ms()
    }

    /// Integer seconds, floored once from the exact millisecond total.
    pub fn net_seconds(&self, now: i64) -> i64 {
        self.net_ms(now).max(0) / 1000
    }

    /// Validate structural integrity (used for edits and manual entries).
    pub fn validate(&self, now: i64) -> AppResult<()> {
        let end = self.span_end(now);
        if let Some(e) = self.ended_at {
            if e < self.started_at {
                return Err(AppError::invalid("The session must end after it starts."));
            }
            if e > now + 60_000 {
                return Err(AppError::invalid("A session can't end in the future."));
            }
        }
        if self.started_at > now + 60_000 {
            return Err(AppError::invalid("A session can't start in the future."));
        }
        if end - self.started_at > MAX_SESSION_MS {
            return Err(AppError::invalid("Sessions are limited to 16 hours. Split longer periods into separate entries."));
        }
        let mut pauses: Vec<Interval> = Vec::new();
        let mut open = 0;
        for (s, e) in &self.pauses {
            if e.is_none() {
                open += 1;
            }
            let pe = e.unwrap_or(end);
            if pe < *s {
                return Err(AppError::invalid("A pause can't end before it starts."));
            }
            if *s < self.started_at || pe > end {
                return Err(AppError::invalid("Pauses must fall inside the session."));
            }
            pauses.push(Interval::new(*s, pe));
        }
        if open > 1 {
            return Err(AppError::invalid("Only one pause can be open at a time."));
        }
        pauses.sort();
        for w in pauses.windows(2) {
            if w[1].start < w[0].end {
                return Err(AppError::invalid("Pauses can't overlap each other."));
            }
        }
        Ok(())
    }
}

/// Split active time by local calendar day (for daily analytics). Pieces sum to
/// the active total; days are local to `tz` (DST-correct).
pub fn seconds_by_local_day(active: &[Interval], tz: Tz) -> BTreeMap<NaiveDate, i64> {
    let mut ms: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for i in active {
        for (d, s, e) in split_at_local_midnight(i.start, i.end, tz) {
            *ms.entry(d).or_default() += e - s;
        }
    }
    ms.into_iter().map(|(d, v)| (d, v / 1000)).collect()
}

/// Clip intervals to a window.
pub fn clip(active: &[Interval], window: Interval) -> Vec<Interval> {
    active.iter().filter_map(|i| i.intersect(&window)).collect()
}

/// Allocation-only segments must not exceed the session's net time; the
/// remainder stays with the session's own attribution (spec §12).
pub fn validate_allocations(net_s: i64, allocations: &[i64]) -> AppResult<()> {
    if allocations.iter().any(|a| *a < 0) {
        return Err(AppError::invalid("Allocated time can't be negative."));
    }
    let sum: i64 = allocations.iter().sum();
    if sum > net_s {
        return Err(AppError::invalid(format!(
            "Allocated time ({} min) exceeds the session's measured time ({} min).",
            sum / 60,
            net_s / 60
        )));
    }
    Ok(())
}

/// Distribute `total` integer units across `weights` proportionally with the
/// largest-remainder method so the parts always sum exactly to `total`.
pub fn proportional_split(total: i64, weights: &[i64]) -> Vec<i64> {
    let wsum: i64 = weights.iter().copied().filter(|w| *w > 0).sum();
    if wsum <= 0 || total <= 0 {
        return vec![0; weights.len()];
    }
    let mut parts: Vec<i64> = Vec::with_capacity(weights.len());
    let mut rema: Vec<(i128, usize)> = Vec::with_capacity(weights.len());
    for (i, w) in weights.iter().enumerate() {
        let w = (*w).max(0) as i128;
        let num = total as i128 * w;
        parts.push((num / wsum as i128) as i64);
        rema.push((num % wsum as i128, i));
    }
    let mut rest = total - parts.iter().sum::<i64>();
    rema.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, i) in rema {
        if rest <= 0 {
            break;
        }
        parts[i] += 1;
        rest -= 1;
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::time::{local_to_utc_ms, parse_date, parse_tz, MS_PER_HOUR, MS_PER_MIN};

    const H: i64 = MS_PER_HOUR;
    const M: i64 = MS_PER_MIN;

    fn session(start: i64, end: Option<i64>, pauses: Vec<(i64, Option<i64>)>) -> SessionTimes {
        SessionTimes { started_at: start, ended_at: end, pauses, gaps: vec![] }
    }

    #[test]
    fn spec_example_1130_to_1345_with_15_min_pause_is_120_min() {
        let t0 = 11 * H + 30 * M;
        let s = session(t0, Some(13 * H + 45 * M), vec![(12 * H, Some(12 * H + 15 * M))]);
        assert_eq!(s.net_seconds(0), 120 * 60);
        s.validate(20 * H).unwrap();
    }

    #[test]
    fn open_pause_stops_the_clock() {
        let s = session(0, None, vec![(10 * M, None)]);
        assert_eq!(s.net_seconds(60 * M), 10 * 60);
        assert_eq!(s.net_seconds(120 * M), 10 * 60);
    }

    #[test]
    fn pending_and_excluded_gaps_are_not_counted_included_are() {
        let mut s = session(0, Some(4 * H), vec![]);
        s.gaps.push(Gap { interval: Interval::new(H, 3 * H), reason: GapReason::Suspended, resolution: GapResolution::Pending });
        assert_eq!(s.net_seconds(0), 2 * 3600);
        s.gaps[0].resolution = GapResolution::Included;
        assert_eq!(s.net_seconds(0), 4 * 3600);
        s.gaps[0].resolution = GapResolution::Excluded;
        assert_eq!(s.net_seconds(0), 2 * 3600);
    }

    #[test]
    fn gap_overlapping_pause_is_not_double_subtracted() {
        let mut s = session(0, Some(4 * H), vec![(H, Some(2 * H))]);
        s.gaps.push(Gap { interval: Interval::new(90 * M, 3 * H), reason: GapReason::AppNotRunning, resolution: GapResolution::Pending });
        // active: [0,1h) + [3h,4h) = 2h
        assert_eq!(s.net_seconds(0), 2 * 3600);
    }

    #[test]
    fn included_clock_jump_adds_credit() {
        let mut s = session(0, Some(H), vec![]);
        s.gaps.push(Gap { interval: Interval::new(30 * M, 40 * M), reason: GapReason::ClockJump, resolution: GapResolution::Pending });
        assert_eq!(s.net_seconds(0), 3600);
        s.gaps[0].resolution = GapResolution::Included;
        assert_eq!(s.net_seconds(0), 3600 + 600);
    }

    #[test]
    fn validation_rejects_bad_shapes() {
        assert!(session(10, Some(5), vec![]).validate(100).is_err());
        assert!(session(0, Some(10 * M), vec![(5 * M, Some(4 * M))]).validate(H).is_err());
        assert!(session(0, Some(10 * M), vec![(M, Some(5 * M)), (4 * M, Some(6 * M))]).validate(H).is_err());
        assert!(session(0, Some(10 * M), vec![(M, Some(11 * M))]).validate(H).is_err());
        assert!(session(0, Some(17 * H), vec![]).validate(20 * H).is_err());
        assert!(session(0, Some(2 * H), vec![]).validate(H).is_err(), "future end");
        assert!(session(0, None, vec![(M, None), (2 * M, None)]).validate(H).is_err());
    }

    #[test]
    fn subtract_and_merge() {
        let base = Interval::new(0, 100);
        let r = subtract(base, &[Interval::new(10, 20), Interval::new(15, 30), Interval::new(90, 120)]);
        assert_eq!(r, vec![Interval::new(0, 10), Interval::new(30, 90)]);
        assert_eq!(merge(vec![Interval::new(5, 6), Interval::new(0, 5)]), vec![Interval::new(0, 6)]);
    }

    #[test]
    fn midnight_split_sums_to_total() {
        let tz = parse_tz("America/Toronto").unwrap();
        let start = local_to_utc_ms(parse_date("2026-12-01").unwrap(), 23 * 60, tz);
        let active = vec![Interval::new(start, start + 3 * H)];
        let by_day = seconds_by_local_day(&active, tz);
        assert_eq!(by_day.len(), 2);
        assert_eq!(by_day.values().sum::<i64>(), 3 * 3600);
        assert_eq!(by_day[&parse_date("2026-12-01").unwrap()], 3600);
    }

    #[test]
    fn dst_night_session_counts_real_elapsed_time() {
        // Europe/Amsterdam 2026-10-25: 03:00 -> 02:00. 00:30 to 04:30 local = 5 real hours.
        let tz = parse_tz("Europe/Amsterdam").unwrap();
        let d = parse_date("2026-10-25").unwrap();
        let start = local_to_utc_ms(d, 30, tz);
        let end = local_to_utc_ms(d, 4 * 60 + 30, tz);
        let s = session(start, Some(end), vec![]);
        assert_eq!(s.net_seconds(end), 5 * 3600);
        assert_eq!(seconds_by_local_day(&s.active_intervals(end), tz)[&d], 5 * 3600);
    }

    #[test]
    fn allocations_and_proportional_split() {
        validate_allocations(180 * 60, &[60 * 60, 120 * 60]).unwrap();
        assert!(validate_allocations(180 * 60, &[60 * 60, 121 * 60]).is_err());
        let p = proportional_split(100, &[1, 1, 1]);
        assert_eq!(p.iter().sum::<i64>(), 100);
        assert_eq!(p, vec![34, 33, 33]);
        assert_eq!(proportional_split(10, &[0, 0]), vec![0, 0]);
    }
}
