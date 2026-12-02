//! Time analytics and history (spec §13, time parts).
//!
//! Counting rules (documented in docs/progress/phase-2.md):
//! * Local date boundaries in the settings time zone; durations are integer seconds.
//! * Each session's active time (pauses and non-included uncertain gaps removed)
//!   is clipped to the range and counted exactly once.
//! * Time-ranged segments take the active time inside their range. Allocation
//!   segments share the remaining time; on each local day the remainder is split
//!   proportionally between allocations and the session's own attribution
//!   (largest-remainder rounding), so per-day parts always sum to that day.
//! * Unallocated remainder keeps the session's own attribution; time with no
//!   course is "uncategorized".
//! * The active (unsaved) session is included up to `now`.

use crate::domain::clock::Clock;
use crate::domain::time::{local_day_start_ms, local_date, parse_date, parse_tz};
use crate::domain::timer::{clip, proportional_split, seconds_by_local_day, subtract, Interval};
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use crate::services::timer::{load_session, load_times, SessionDto};
use chrono::{Datelike, Duration, NaiveDate};
use chrono_tz::Tz;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeSpec {
    /// day | week | month | semester | custom
    pub kind: String,
    /// Any date inside the period (YYYY-MM-DD). Defaults to today.
    pub anchor: Option<String>,
    /// Custom range, inclusive dates.
    pub start: Option<String>,
    pub end: Option<String>,
    pub semester_id: Option<String>,
    #[serde(default = "yes")]
    pub include_archived: bool,
    /// Restrict to one course (Course › Analytics). Global views exclude the example course.
    #[serde(default)]
    pub course_id: Option<String>,
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedRange {
    pub kind: String,
    pub start_date: String,
    /// Inclusive last date.
    pub end_date: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub timezone: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bucket {
    pub key: String,
    pub label: String,
    pub sublabel: Option<String>,
    pub color: Option<String>,
    pub seconds: i64,
    pub percent: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayPoint {
    pub date: String,
    pub total_s: i64,
    pub planned_s: i64,
    /// course id (or "uncategorized") → seconds
    pub by_course: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedVsActual {
    pub has_plan: bool,
    pub block_count: i64,
    pub planned_s: i64,
    /// Actual time from sessions started from a planned block.
    pub linked_actual_s: i64,
    /// Actual time not linked to any planned block (reported separately, never subtracted).
    pub unlinked_actual_s: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeAnalytics {
    pub range: ResolvedRange,
    pub total_s: i64,
    pub uncategorized_s: i64,
    pub session_count: i64,
    pub includes_active_session: bool,
    pub by_course: Vec<Bucket>,
    pub by_chapter: Vec<Bucket>,
    pub by_activity: Vec<Bucket>,
    pub daily: Vec<DayPoint>,
    pub planned_vs_actual: PlannedVsActual,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub session: SessionDto,
    /// Seconds of this session that fall on this local day.
    pub seconds_in_day: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDay {
    pub date: String,
    pub total_s: i64,
    pub entries: Vec<HistoryEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub range: ResolvedRange,
    pub total_s: i64,
    pub days: Vec<HistoryDay>,
}

// ---------------------------------------------------------------------------
// Ranges
// ---------------------------------------------------------------------------

fn settings_tz(c: &Connection) -> AppResult<(String, i64)> {
    Ok(c.query_row("SELECT timezone, week_start FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn resolve_range(c: &Connection, spec: &RangeSpec, now: i64) -> AppResult<ResolvedRange> {
    let (tz_name, week_start) = settings_tz(c)?;
    let tz = parse_tz(&tz_name)?;
    let anchor = match &spec.anchor {
        Some(a) => parse_date(a)?,
        None => local_date(now, tz),
    };
    let (start, end_incl, label) = match spec.kind.as_str() {
        "day" => (anchor, anchor, anchor.format("%a %-d %b %Y").to_string()),
        "week" => {
            let ws = (week_start - 1) as i64; // 0 = Monday
            let wd = anchor.weekday().num_days_from_monday() as i64;
            let start = anchor - Duration::days((wd - ws).rem_euclid(7));
            let end = start + Duration::days(6);
            (start, end, format!("{} – {}", start.format("%-d %b"), end.format("%-d %b %Y")))
        }
        "month" => {
            let start = NaiveDate::from_ymd_opt(anchor.year(), anchor.month(), 1).expect("valid");
            let next = if anchor.month() == 12 {
                NaiveDate::from_ymd_opt(anchor.year() + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(anchor.year(), anchor.month() + 1, 1)
            }
            .expect("valid");
            (start, next - Duration::days(1), start.format("%B %Y").to_string())
        }
        "semester" => {
            let sid = spec.semester_id.as_deref().ok_or_else(|| AppError::invalid("Choose a semester."))?;
            let (label, s, e): (String, Option<String>, Option<String>) = c
                .query_row("SELECT label, start_date, end_date FROM semester WHERE id = ?1", [sid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()?
                .ok_or_else(|| AppError::not_found("Semester"))?;
            let (Some(s), Some(e)) = (s, e) else {
                return Err(AppError::invalid("Set the semester's start and end dates to use it as a range."));
            };
            (parse_date(&s)?, parse_date(&e)?, label)
        }
        "custom" => {
            let s = parse_date(spec.start.as_deref().ok_or_else(|| AppError::invalid("Choose a start date."))?)?;
            let e = parse_date(spec.end.as_deref().ok_or_else(|| AppError::invalid("Choose an end date."))?)?;
            if e < s {
                return Err(AppError::invalid("The range must end after it starts."));
            }
            if (e - s).num_days() > 400 {
                return Err(AppError::invalid("Custom ranges are limited to 400 days."));
            }
            (s, e, format!("{} – {}", s.format("%-d %b %Y"), e.format("%-d %b %Y")))
        }
        _ => return Err(AppError::invalid("Unknown range.")),
    };
    Ok(ResolvedRange {
        kind: spec.kind.clone(),
        start_date: start.to_string(),
        end_date: end_incl.to_string(),
        start_ms: local_day_start_ms(start, tz),
        end_ms: local_day_start_ms(end_incl + Duration::days(1), tz),
        timezone: tz_name,
        label,
    })
}

// ---------------------------------------------------------------------------
// Attribution units
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
struct Attr {
    course_id: Option<String>,
    chapter_id: Option<String>,
    activity: String,
}

struct Unit {
    attr: Attr,
    /// local date → seconds
    days: BTreeMap<NaiveDate, i64>,
}

struct SessionRow {
    id: String,
    attr: Attr,
    planned_block_id: Option<String>,
    active: bool,
}

fn sessions_in(c: &Connection, start: i64, end: i64, include_archived: bool) -> AppResult<Vec<SessionRow>> {
    let mut st = c.prepare(
        "SELECT s.id, s.course_id, s.chapter_id, s.activity, s.planned_block_id, s.state
         FROM study_session s LEFT JOIN course co ON co.id = s.course_id
         WHERE s.state IN ('saved','running','paused','stopped_pending_save')
           AND s.started_at < ?2 AND COALESCE(s.ended_at, ?3) > ?1
           AND (?4 OR co.archived_at IS NULL)
         ORDER BY s.started_at",
    )?;
    let rows = st.query_map(params![start, end, i64::MAX / 4, include_archived], |r| {
        Ok(SessionRow {
            id: r.get(0)?,
            attr: Attr { course_id: r.get(1)?, chapter_id: r.get(2)?, activity: r.get(3)? },
            planned_block_id: r.get(4)?,
            active: r.get::<_, String>(5)? != "saved",
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Split one session's clipped active time into attribution units (counted once).
fn session_units(c: &Connection, s: &SessionRow, window: Interval, tz: Tz, now: i64) -> AppResult<Vec<Unit>> {
    let times = load_times(c, &s.id)?;
    let active = clip(&times.active_intervals(now), window);
    let mut st = c.prepare(
        "SELECT start_at, end_at, allocation_s, course_id, chapter_id, activity FROM session_segment WHERE session_id = ?1 ORDER BY ordinal",
    )?;
    #[allow(clippy::type_complexity)]
    let segs: Vec<(Option<i64>, Option<i64>, i64, Option<String>, Option<String>, Option<String>)> = st
        .query_map([&s.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<Result<_, _>>()?;
    let seg_attr = |course: &Option<String>, chapter: &Option<String>, activity: &Option<String>| Attr {
        course_id: course.clone().or_else(|| s.attr.course_id.clone()),
        chapter_id: chapter.clone(),
        activity: activity.clone().unwrap_or_else(|| s.attr.activity.clone()),
    };
    let mut units = Vec::new();
    let mut ranged = Vec::new();
    for (sa, ea, _, course, chapter, activity) in &segs {
        if let (Some(sa), Some(ea)) = (sa, ea) {
            let iv = Interval::new(*sa, *ea);
            ranged.push(iv);
            units.push(Unit { attr: seg_attr(course, chapter, activity), days: seconds_by_local_day(&clip(&active, iv), tz) });
        }
    }
    let mut remainder: Vec<Interval> = Vec::new();
    for a in &active {
        remainder.extend(subtract(*a, &ranged));
    }
    let rem_days = seconds_by_local_day(&remainder, tz);
    let allocs: Vec<_> = segs.iter().filter(|x| x.0.is_none()).collect();
    if allocs.is_empty() {
        units.push(Unit { attr: s.attr.clone(), days: rem_days });
        return Ok(units);
    }
    // Remainder in the whole session (not just the window) defines the proportions.
    let full_active = times.active_intervals(now);
    let mut full_rem = Vec::new();
    for a in &full_active {
        full_rem.extend(subtract(*a, &ranged));
    }
    let full_rem_s: i64 = crate::domain::timer::total_ms(&full_rem) / 1000;
    let alloc_total: i64 = allocs.iter().map(|x| x.2).sum();
    let mut weights: Vec<i64> = allocs.iter().map(|x| x.2).collect();
    weights.push((full_rem_s - alloc_total).max(0));
    let mut alloc_units: Vec<Unit> = allocs.iter().map(|x| Unit { attr: seg_attr(&x.3, &x.4, &x.5), days: BTreeMap::new() }).collect();
    let mut own = Unit { attr: s.attr.clone(), days: BTreeMap::new() };
    for (d, secs) in rem_days {
        let parts = proportional_split(secs, &weights);
        for (i, u) in alloc_units.iter_mut().enumerate() {
            if parts[i] > 0 {
                u.days.insert(d, parts[i]);
            }
        }
        if let Some(rest) = parts.last() {
            if *rest > 0 {
                own.days.insert(d, *rest);
            }
        }
    }
    units.extend(alloc_units);
    units.push(own);
    Ok(units)
}

fn largest_remainder_percents(values: &[i64]) -> Vec<i64> {
    let total: i64 = values.iter().sum();
    if total <= 0 {
        return vec![0; values.len()];
    }
    proportional_split(100, values)
}

// ---------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------

pub fn time_analytics(db: &Db, clock: &dyn Clock, spec: RangeSpec) -> AppResult<TimeAnalytics> {
    let now = clock.now_ms();
    db.with(|c| {
        let range = resolve_range(c, &spec, now)?;
        let tz = parse_tz(&range.timezone)?;
        let window = Interval::new(range.start_ms, range.end_ms);
        let sessions = sessions_in(c, range.start_ms, range.end_ms, spec.include_archived)?;
        let mut course_s: HashMap<Option<String>, i64> = HashMap::new();
        let mut chapter_s: HashMap<String, i64> = HashMap::new();
        let mut activity_s: HashMap<String, i64> = HashMap::new();
        let mut daily: BTreeMap<NaiveDate, DayPoint> = BTreeMap::new();
        let mut linked = 0i64;
        let mut total = 0i64;
        let examples: std::collections::HashSet<String> = {
            let mut st = c.prepare("SELECT id FROM course WHERE is_example = 1")?;
            let v = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?;
            v
        };
        let keep = |course: &Option<String>| -> bool {
            match (&spec.course_id, course) {
                (Some(f), Some(cid)) => f == cid,
                (Some(_), None) => false,
                (None, Some(cid)) => !examples.contains(cid),
                (None, None) => true,
            }
        };
        let mut includes_active = false;
        let mut counted_sessions = 0i64;
        for s in &sessions {
            let units = session_units(c, s, window, tz, now)?;
            let mut session_total = 0;
            for u in units {
                if !keep(&u.attr.course_id) {
                    continue;
                }
                for (d, secs) in u.days {
                    if secs <= 0 {
                        continue;
                    }
                    session_total += secs;
                    *course_s.entry(u.attr.course_id.clone()).or_default() += secs;
                    if let Some(ch) = &u.attr.chapter_id {
                        *chapter_s.entry(ch.clone()).or_default() += secs;
                    }
                    *activity_s.entry(u.attr.activity.clone()).or_default() += secs;
                    let p = daily.entry(d).or_insert_with(|| DayPoint { date: d.to_string(), total_s: 0, planned_s: 0, by_course: BTreeMap::new() });
                    p.total_s += secs;
                    *p.by_course.entry(u.attr.course_id.clone().unwrap_or_else(|| "uncategorized".into())).or_default() += secs;
                }
            }
            if session_total > 0 {
                counted_sessions += 1;
                includes_active |= s.active;
            }
            total += session_total;
            if s.planned_block_id.is_some() {
                linked += session_total;
            }
        }
        // Planned blocks (from the planner) clipped to the range.
        let mut st = c.prepare(
            "SELECT b.start_at, b.end_at FROM schedule_block b LEFT JOIN course co ON co.id = b.course_id
             WHERE b.state IN ('planned','in_progress','completed','missed','skipped') AND b.start_at < ?2 AND b.end_at > ?1
               AND (CASE WHEN ?3 IS NULL THEN COALESCE(co.is_example, 0) = 0 ELSE b.course_id = ?3 END)",
        )?;
        let blocks: Vec<Interval> =
            st.query_map(params![range.start_ms, range.end_ms, spec.course_id], |r| Ok(Interval::new(r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let mut planned_s = 0;
        for b in &blocks {
            if let Some(iv) = b.intersect(&window) {
                for (d, secs) in seconds_by_local_day(&[iv], tz) {
                    planned_s += secs;
                    daily.entry(d).or_insert_with(|| DayPoint { date: d.to_string(), total_s: 0, planned_s: 0, by_course: BTreeMap::new() }).planned_s += secs;
                }
            }
        }
        // Fill every day of the range so charts have a stable axis.
        let start = parse_date(&range.start_date)?;
        let end = parse_date(&range.end_date)?;
        let mut d = start;
        while d <= end {
            daily.entry(d).or_insert_with(|| DayPoint { date: d.to_string(), total_s: 0, planned_s: 0, by_course: BTreeMap::new() });
            d += Duration::days(1);
        }

        // Labels
        let mut course_meta: HashMap<String, (String, String, String, bool)> = HashMap::new();
        {
            let mut st = c.prepare("SELECT id, code, title, color, archived_at IS NOT NULL FROM course")?;
            for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, bool>(4)?)))? {
                let (id, code, title, color, archived) = row?;
                course_meta.insert(id, (code, title, color, archived));
            }
        }
        let mut cs: Vec<(Option<String>, i64)> = course_s.into_iter().filter(|(_, v)| *v > 0).collect();
        cs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let pc = largest_remainder_percents(&cs.iter().map(|x| x.1).collect::<Vec<_>>());
        let uncategorized_s = cs.iter().find(|x| x.0.is_none()).map(|x| x.1).unwrap_or(0);
        let by_course = cs
            .iter()
            .zip(pc)
            .map(|((id, secs), p)| match id {
                Some(id) => {
                    let m = course_meta.get(id);
                    Bucket {
                        key: id.clone(),
                        label: m.map(|m| m.0.clone()).unwrap_or_else(|| "Deleted course".into()),
                        sublabel: m.map(|m| m.1.clone()),
                        color: m.map(|m| if m.3 { "slate".to_string() } else { m.2.clone() }),
                        seconds: *secs,
                        percent: p,
                    }
                }
                None => Bucket { key: "uncategorized".into(), label: "Uncategorized".into(), sublabel: None, color: None, seconds: *secs, percent: p },
            })
            .collect();
        let mut chs: Vec<(String, i64)> = chapter_s.into_iter().filter(|(_, v)| *v > 0).collect();
        chs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let chp = largest_remainder_percents(&chs.iter().map(|x| x.1).collect::<Vec<_>>());
        let mut by_chapter = Vec::new();
        for ((id, secs), p) in chs.iter().zip(chp) {
            let row: Option<(String, String)> = c.query_row("SELECT name, course_id FROM chapter WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            let (name, course) = row.unwrap_or_else(|| ("Deleted chapter".into(), String::new()));
            let m = course_meta.get(&course);
            by_chapter.push(Bucket {
                key: id.clone(),
                label: name,
                sublabel: m.map(|m| m.0.clone()),
                color: m.map(|m| if m.3 { "slate".to_string() } else { m.2.clone() }),
                seconds: *secs,
                percent: p,
            });
        }
        let mut acts: Vec<(String, i64)> = activity_s.into_iter().filter(|(_, v)| *v > 0).collect();
        acts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let ap = largest_remainder_percents(&acts.iter().map(|x| x.1).collect::<Vec<_>>());
        let by_activity = acts
            .into_iter()
            .zip(ap)
            .map(|((k, secs), p)| Bucket { label: activity_label(&k).into(), key: k, sublabel: None, color: None, seconds: secs, percent: p })
            .collect();
        Ok(TimeAnalytics {
            range,
            total_s: total,
            uncategorized_s,
            session_count: counted_sessions,
            includes_active_session: includes_active,
            by_course,
            by_chapter,
            by_activity,
            daily: daily.into_values().collect(),
            planned_vs_actual: PlannedVsActual {
                has_plan: !blocks.is_empty(),
                block_count: blocks.len() as i64,
                planned_s,
                linked_actual_s: linked,
                unlinked_actual_s: total - linked,
            },
        })
    })
}

pub fn activity_label(k: &str) -> &'static str {
    match k {
        "reading" => "Reading",
        "refresh" => "Refresh",
        "active_recall" => "Active recall",
        "review" => "Review",
        "mock" => "Mock exam",
        "research" => "Research",
        "writing" => "Writing",
        "group_work" => "Group work",
        _ => "Other",
    }
}

pub fn history(db: &Db, clock: &dyn Clock, spec: RangeSpec) -> AppResult<History> {
    let now = clock.now_ms();
    db.with(|c| {
        let range = resolve_range(c, &spec, now)?;
        let tz = parse_tz(&range.timezone)?;
        let window = Interval::new(range.start_ms, range.end_ms);
        let sessions = sessions_in(c, range.start_ms, range.end_ms, true)?;
        let mut days: BTreeMap<NaiveDate, HistoryDay> = BTreeMap::new();
        let mut total = 0;
        for s in &sessions {
            let times = load_times(c, &s.id)?;
            let by_day = seconds_by_local_day(&clip(&times.active_intervals(now), window), tz);
            let dto = load_session(c, &s.id, now)?;
            let start_day = local_date(times.started_at.max(range.start_ms), tz);
            // Sessions with no counted time (e.g. fully paused) still appear on their start day.
            let entries: Vec<(NaiveDate, i64)> = if by_day.is_empty() { vec![(start_day, 0)] } else { by_day.into_iter().collect() };
            for (d, secs) in entries {
                total += secs;
                let day = days.entry(d).or_insert_with(|| HistoryDay { date: d.to_string(), total_s: 0, entries: vec![] });
                day.total_s += secs;
                day.entries.push(HistoryEntry { session: dto.clone(), seconds_in_day: secs });
            }
        }
        let mut out: Vec<HistoryDay> = days.into_values().collect();
        out.reverse();
        for d in &mut out {
            d.entries.sort_by(|a, b| b.session.started_at.cmp(&a.session.started_at));
        }
        Ok(History { range, total_s: total, days: out })
    })
}

// ---------------------------------------------------------------------------
// CSV export
// ---------------------------------------------------------------------------

/// Neutralize spreadsheet formula injection and quote per RFC 4180.
pub fn csv_cell(v: &str) -> String {
    let mut s = v.to_string();
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s.insert(0, '\'');
    }
    if s.contains([',', '"', '\n', '\r']) || s.starts_with('\'') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

pub fn export_csv(db: &Db, clock: &dyn Clock, spec: RangeSpec) -> AppResult<(String, i64)> {
    let h = history(db, clock, spec)?;
    let tz = parse_tz(&h.range.timezone)?;
    let fmt = |ms: i64| {
        use chrono::TimeZone;
        chrono::Utc.timestamp_millis_opt(ms).single().map(|d| d.with_timezone(&tz).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
    };
    let mut out = String::from("date,start,end,minutes_on_date,session_net_minutes,title,course,chapter,topic,activity,origin,edited,split,notes,session_id\n");
    let mut rows = 0;
    let mut days = h.days.clone();
    days.reverse();
    for d in days {
        let mut entries = d.entries.clone();
        entries.reverse();
        for e in entries {
            let s = &e.session;
            let split = s
                .segments
                .iter()
                .map(|g| format!("{}{} {}m", g.course_code.clone().unwrap_or_default(), g.chapter_name.as_ref().map(|n| format!(" / {n}")).unwrap_or_default(), g.allocation_s / 60))
                .collect::<Vec<_>>()
                .join("; ");
            let cells = [
                d.date.clone(),
                fmt(s.started_at),
                s.ended_at.map(fmt).unwrap_or_else(|| "running".into()),
                format!("{:.2}", e.seconds_in_day as f64 / 60.0),
                format!("{:.2}", s.net_s as f64 / 60.0),
                s.title.clone(),
                s.course_code.clone().unwrap_or_default(),
                s.chapter_name.clone().unwrap_or_default(),
                s.topic_title.clone().unwrap_or_default(),
                activity_label(&s.activity).to_string(),
                s.origin.clone(),
                if s.edited { "yes".into() } else { "no".into() },
                split,
                s.notes.clone(),
                s.id.clone(),
            ];
            out.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
            out.push('\n');
            rows += 1;
        }
    }
    Ok((out, rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::domain::time::{local_to_utc_ms, MS_PER_HOUR as H};
    use crate::services::courses::{self, CourseInput};
    use crate::services::timer::{self, Attribution, ManualInput, SegmentInput};

    fn setup(tz: &str) -> (Db, FixedClock) {
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(local_to_utc_ms(parse_date("2026-12-10").unwrap(), 20 * 60, parse_tz(tz).unwrap()));
        crate::services::settings::ensure(&db, &clock, tz).unwrap();
        (db, clock)
    }

    fn course(db: &Db, clock: &FixedClock, code: &str) -> String {
        courses::course_create(
            db,
            clock,
            CourseInput { semester_id: None, code: code.into(), title: code.into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap()
        .id
    }

    fn spec(kind: &str, anchor: &str) -> RangeSpec {
        RangeSpec { kind: kind.into(), anchor: Some(anchor.into()), start: None, end: None, semester_id: None, include_archived: true, course_id: None }
    }

    fn at(date: &str, minute: i64, tz: &str) -> i64 {
        local_to_utc_ms(parse_date(date).unwrap(), minute, parse_tz(tz).unwrap())
    }

    #[test]
    fn split_session_counts_once_and_per_chapter_totals_are_exact() {
        let (db, clock) = setup("UTC");
        let c = course(&db, &clock, "FIN301");
        let ch1 = courses::chapter_create(&db, &clock, &c, "Ch 1").unwrap();
        let ch2 = courses::chapter_create(&db, &clock, &c, "Ch 2").unwrap();
        let s = timer::create_manual(
            &db,
            &clock,
            "m",
            ManualInput { attribution: Attribution { course_id: Some(c.clone()), ..Default::default() }, started_at: at("2026-12-09", 9 * 60, "UTC"), ended_at: at("2026-12-09", 12 * 60, "UTC"), break_s: None },
            "UTC",
        )
        .unwrap();
        let seg = |ch: &str, m: i64| SegmentInput { start_at: None, end_at: None, allocation_s: Some(m * 60), course_id: None, chapter_id: Some(ch.into()), topic_id: None, assignment_id: None, activity: None };
        timer::set_segments(&db, &clock, &s.id, vec![seg(&ch1, 60), seg(&ch2, 120)]).unwrap();
        let a = time_analytics(&db, &clock, spec("week", "2026-12-09")).unwrap();
        assert_eq!(a.total_s, 180 * 60);
        assert_eq!(a.by_course.len(), 1);
        assert_eq!(a.by_course[0].seconds, 180 * 60);
        let ch: HashMap<_, _> = a.by_chapter.iter().map(|b| (b.key.clone(), b.seconds)).collect();
        assert_eq!(ch[&ch1], 60 * 60);
        assert_eq!(ch[&ch2], 120 * 60);
        assert_eq!(a.by_course.iter().map(|b| b.percent).sum::<i64>(), 100);
    }

    #[test]
    fn two_courses_same_chapter_label_do_not_mix() {
        let (db, clock) = setup("UTC");
        let a = course(&db, &clock, "FIN301");
        let b = course(&db, &clock, "LAW210");
        let cha = courses::chapter_create(&db, &clock, &a, "Chapter 12").unwrap();
        let chb = courses::chapter_create(&db, &clock, &b, "Chapter 12").unwrap();
        for (i, (cid, ch)) in [(&a, &cha), (&b, &chb)].into_iter().enumerate() {
            timer::create_manual(
                &db,
                &clock,
                &format!("m{i}"),
                ManualInput {
                    attribution: Attribution { course_id: Some(cid.clone()), chapter_id: Some(ch.clone()), ..Default::default() },
                    started_at: at("2026-12-09", (9 + 2 * i as i64) * 60, "UTC"),
                    ended_at: at("2026-12-09", (10 + 2 * i as i64) * 60, "UTC"),
                    break_s: None,
                },
                "UTC",
            )
            .unwrap();
        }
        let r = time_analytics(&db, &clock, spec("day", "2026-12-09")).unwrap();
        assert_eq!(r.by_chapter.len(), 2);
        assert!(r.by_chapter.iter().all(|x| x.seconds == 3600));
    }

    #[test]
    fn session_across_midnight_and_dst_reports_local_days() {
        let tz = "Europe/Amsterdam";
        let (db, clock) = setup(tz);
        // 2026-10-24 23:00 → 2026-10-25 04:00 local (fall back: 6 real hours, 1 h on the 24th, 5 h on the 25th)
        timer::create_manual(
            &db,
            &clock,
            "m",
            ManualInput { attribution: Attribution::default(), started_at: at("2026-10-24", 23 * 60, tz), ended_at: at("2026-10-25", 4 * 60, tz), break_s: None },
            tz,
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let r = time_analytics(&db, &clock, RangeSpec { kind: "custom".into(), anchor: None, start: Some("2026-10-24".into()), end: Some("2026-10-25".into()), semester_id: None, include_archived: true, course_id: None }).unwrap();
        assert_eq!(r.total_s, 6 * 3600);
        let by: HashMap<_, _> = r.daily.iter().map(|d| (d.date.clone(), d.total_s)).collect();
        assert_eq!(by["2026-10-24"], 3600);
        assert_eq!(by["2026-10-25"], 5 * 3600);
        assert_eq!(r.uncategorized_s, 6 * 3600);
        let day = time_analytics(&db, &clock, spec("day", "2026-10-25")).unwrap();
        assert_eq!(day.total_s, 5 * 3600);
    }

    #[test]
    fn planned_vs_actual_reports_unlinked_separately() {
        let (db, clock) = setup("UTC");
        let c = course(&db, &clock, "FIN301");
        let s0 = at("2026-12-09", 9 * 60, "UTC");
        db.with(|cn| {
            cn.execute(
                "INSERT INTO schedule_block(id, course_id, title, start_at, end_at, state, created_at, updated_at) VALUES ('b1', ?1, 'Read', ?2, ?3, 'completed', 0, 0)",
                params![c, s0, s0 + 2 * H],
            )?;
            Ok(())
        })
        .unwrap();
        timer::create_manual(&db, &clock, "a", ManualInput { attribution: Attribution { planned_block_id: Some("b1".into()), ..Default::default() }, started_at: s0, ended_at: s0 + 90 * 60_000, break_s: None }, "UTC").unwrap();
        timer::create_manual(&db, &clock, "b", ManualInput { attribution: Attribution::default(), started_at: s0 + 3 * H, ended_at: s0 + 4 * H, break_s: None }, "UTC").unwrap();
        let r = time_analytics(&db, &clock, spec("day", "2026-12-09")).unwrap();
        let p = r.planned_vs_actual;
        assert!(p.has_plan);
        assert_eq!(p.planned_s, 7200);
        assert_eq!(p.linked_actual_s, 5400);
        assert_eq!(p.unlinked_actual_s, 3600);
        let empty = time_analytics(&db, &clock, spec("day", "2026-12-01")).unwrap();
        assert!(!empty.planned_vs_actual.has_plan);
        assert_eq!(empty.total_s, 0);
    }

    #[test]
    fn week_respects_week_start_setting() {
        let (db, clock) = setup("UTC");
        db.with(|c| {
            c.execute("UPDATE settings SET week_start = 7", [])?;
            Ok(())
        })
        .unwrap();
        let r = db.with(|c| resolve_range(c, &spec("week", "2026-12-09"), clock.now_ms())).unwrap(); // Wednesday
        assert_eq!(r.start_date, "2026-12-06"); // Sunday
        assert_eq!(r.end_date, "2026-12-12");
    }

    #[test]
    fn csv_escapes_formulas() {
        assert_eq!(csv_cell("=SUM(A1)"), "\"'=SUM(A1)\"");
        assert_eq!(csv_cell("a,b"), "\"a,b\"");
        assert_eq!(csv_cell("plain"), "plain");
        assert_eq!(csv_cell("-1"), "\"'-1\"");
    }
}
