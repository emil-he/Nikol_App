//! Deterministic greedy study scheduler (docs/SCHEDULING_ENGINE.md, spec §10.3).
//!
//! `plan(&PlanInput)` is pure: no I/O, no clock, no randomness, no hash-map
//! iteration order. Identical input ⇒ identical output. All times are UTC ms,
//! intervals half-open. Weights are tunable defaults, not validated predictions.

use crate::domain::intervals::{self as iv, Iv};
use crate::domain::time::{local_date, local_day_start_ms, local_to_utc_ms, parse_tz, split_at_local_midnight, MS_PER_HOUR};
use chrono::{Duration, NaiveDate};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const INF: i64 = i64::MAX / 4;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SchedPrefs {
    pub max_day_s: i64,
    pub min_block_s: i64,
    pub max_block_s: i64,
    pub break_s: i64,
    pub preferred_start_minute: Option<i64>,
    pub preferred_end_minute: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BusyIn {
    pub id: String,
    pub label: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlockIn {
    pub id: String,
    pub task_id: Option<String>,
    pub course_id: Option<String>,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub locked: bool,
    /// planned | in_progress | completed | skipped | missed | superseded | cancelled
    pub state: String,
    /// scheduler | manual
    pub origin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskIn {
    pub id: String,
    pub course_id: String,
    pub title: String,
    pub remaining_s: i64,
    pub earliest_start: Option<i64>,
    /// Effective deadline: min(task deadline, linked assessment/assignment due).
    pub deadline: Option<i64>,
    pub deadline_label: Option<String>,
    pub splittable: bool,
    pub min_block_s: Option<i64>,
    /// Assessment/assignment weight in percent (W).
    pub weight: Option<f64>,
    /// Knowledge deficit in [0,1] (K).
    pub knowledge: Option<f64>,
    /// Linked revision item due time (R).
    pub revision_due: Option<i64>,
    /// Manual importance in [0,1] (S).
    pub importance: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanInput {
    pub now: i64,
    pub tz: String,
    pub horizon_end: i64,
    pub prefs: SchedPrefs,
    pub windows: Vec<Iv>,
    pub protected: Vec<Iv>,
    pub busy: Vec<BusyIn>,
    pub blocks: Vec<BlockIn>,
    pub tasks: Vec<TaskIn>,
    /// (task_id, prerequisite_id); prerequisites outside `tasks` are considered satisfied.
    pub deps: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedBlock {
    pub task_id: String,
    pub course_id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    /// Existing block id kept unchanged by this plan.
    pub preserved_from: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Shortfall {
    pub deadline_at: i64,
    pub label: String,
    pub required_s: i64,
    pub capacity_s: i64,
    pub shortfall_s: i64,
    pub task_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Unscheduled {
    pub task_id: String,
    pub title: String,
    pub unscheduled_s: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub block_id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub with_label: String,
    pub with_start: i64,
    pub with_end: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DayCapacity {
    pub date: String,
    pub free_s: i64,
    pub cap_s: i64,
    pub allocated_s: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub shortfalls: Vec<Shortfall>,
    pub unscheduled: Vec<Unscheduled>,
    /// Unscheduled deadline-bound work beyond the capacity bound: greedy placement
    /// failed although capacity exists. Not proof of infeasibility.
    pub heuristic_gap_s: i64,
    pub conflicts: Vec<Conflict>,
    pub assumptions: Vec<String>,
    pub capacity_by_day: Vec<DayCapacity>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanResult {
    pub blocks: Vec<PlannedBlock>,
    pub diagnostics: Diagnostics,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlanError {
    Cycle(Vec<String>),
    Invalid(String),
}

// ---------------------------------------------------------------------------

/// Block states that occupy time.
fn occupies(b: &BlockIn) -> bool {
    matches!(b.state.as_str(), "planned" | "in_progress" | "completed")
}

/// Existing blocks the engine may re-plan (future, unlocked, scheduler-made, still planned).
fn replannable(b: &BlockIn, now: i64) -> bool {
    b.state == "planned" && !b.locked && b.origin == "scheduler" && b.start >= now
}

/// Kahn topological order; Err with the ids in a cycle.
pub fn topo_order(ids: &[String], deps: &[(String, String)]) -> Result<Vec<String>, Vec<String>> {
    let set: BTreeSet<&String> = ids.iter().collect();
    let mut indeg: BTreeMap<&String, usize> = ids.iter().map(|i| (i, 0)).collect();
    let mut out_edges: BTreeMap<&String, Vec<&String>> = BTreeMap::new();
    for (t, p) in deps {
        if set.contains(t) && set.contains(p) {
            *indeg.get_mut(t).unwrap() += 1;
            out_edges.entry(p).or_default().push(t);
        }
    }
    let mut ready: BTreeSet<&String> = indeg.iter().filter(|(_, d)| **d == 0).map(|(k, _)| *k).collect();
    let mut order = Vec::new();
    while let Some(n) = ready.pop_first() {
        order.push(n.clone());
        if let Some(outs) = out_edges.get(n) {
            for t in outs {
                let d = indeg.get_mut(t).unwrap();
                *d -= 1;
                if *d == 0 {
                    ready.insert(t);
                }
            }
        }
    }
    if order.len() < ids.len() {
        let done: BTreeSet<String> = order.into_iter().collect();
        return Err(ids.iter().filter(|i| !done.contains(*i)).cloned().collect());
    }
    Ok(order)
}

struct Day {
    date: NaiveDate,
    start: i64,
    end: i64,
    cap: i64,
}

struct Ctx<'a> {
    input: &'a PlanInput,
    tz: Tz,
    days: Vec<Day>,
    /// Normalized free study time after protected, busy and frozen blocks (with break padding).
    free: Vec<Iv>,
    /// Remaining work to allocate per task (after deducting frozen future blocks).
    rem0: BTreeMap<String, i64>,
    dl: BTreeMap<String, i64>,
    release: BTreeMap<String, i64>,
    prereqs: BTreeMap<String, Vec<String>>,
    score_fp: BTreeMap<String, i64>,
    slack: BTreeMap<String, i64>,
    capacity_pts: Vec<Iv>,
    blocked: Vec<Iv>,
    frozen_occ: Vec<Iv>,
    /// Latest end of each task's frozen (locked/manual/in-progress/completed) blocks.
    /// Dependents may not start before it (review H2).
    frozen_end: BTreeMap<String, i64>,
}

impl<'a> Ctx<'a> {
    fn ms(&self, s: i64) -> i64 {
        s * 1000
    }
    fn day_index(&self, t: i64) -> Option<usize> {
        self.days.iter().position(|d| d.start <= t && t < d.end)
    }
    /// Capacity C(t): usable free time in [now, t).
    fn capacity_before(&self, t: i64) -> i64 {
        iv::total(&iv::clip(&self.capacity_pts, self.input.now, t))
    }
}

/// Usable capacity fragments: per day, free fragments ≥ min block, truncated to the daily cap.
fn usable_capacity(free: &[Iv], days: &[Day], min_block: i64) -> Vec<Iv> {
    let mut out = Vec::new();
    for d in days {
        let mut left = d.cap;
        for (s, e) in iv::clip(free, d.start, d.end) {
            if left <= 0 {
                break;
            }
            if e - s < min_block {
                continue;
            }
            let len = (e - s).min(left);
            if len < min_block {
                break;
            }
            out.push((s, s + len));
            left -= len;
        }
    }
    out
}

pub fn plan(input: &PlanInput) -> Result<PlanResult, PlanError> {
    let tz = parse_tz(&input.tz).map_err(|e| PlanError::Invalid(e.message))?;
    let now = input.now;
    let p = &input.prefs;
    if p.min_block_s <= 0 || p.max_block_s < p.min_block_s || p.max_day_s < 0 || p.break_s < 0 {
        return Err(PlanError::Invalid("invalid scheduling preferences".into()));
    }
    let task_ids: Vec<String> = input.tasks.iter().map(|t| t.id.clone()).collect();
    let order = topo_order(&task_ids, &input.deps).map_err(PlanError::Cycle)?;

    // --- frozen blocks ------------------------------------------------------
    let frozen: Vec<&BlockIn> = input.blocks.iter().filter(|b| occupies(b) && !replannable(b, now)).collect();
    let break_ms = p.break_s * 1000;
    let frozen_occ = iv::normalize(frozen.iter().map(|b| (b.start, b.end)).collect());
    let frozen_padded = iv::normalize(frozen.iter().filter(|b| b.end > now).map(|b| (b.start - break_ms, b.end + break_ms)).collect());
    let busy_iv = iv::normalize(input.busy.iter().map(|b| (b.start, b.end)).collect());
    let blocked = iv::union(&iv::union(&iv::normalize(input.protected.clone()), &busy_iv), &frozen_padded);
    let windows = iv::clip(&iv::normalize(input.windows.clone()), now, input.horizon_end);
    let free = iv::subtract(&windows, &blocked);

    // --- days and caps -----------------------------------------------------
    let mut days = Vec::new();
    if input.horizon_end > now {
        let mut d = local_date(now, tz);
        let last = local_date(input.horizon_end - 1, tz);
        while d <= last {
            let start = local_day_start_ms(d, tz);
            let end = local_day_start_ms(d + Duration::days(1), tz);
            days.push(Day { date: d, start, end, cap: p.max_day_s * 1000 });
            d += Duration::days(1);
        }
    }
    for b in &frozen {
        for (date, s, e) in split_at_local_midnight(b.start, b.end, tz) {
            if let Some(day) = days.iter_mut().find(|x| x.date == date) {
                day.cap -= e - s;
            }
        }
    }
    for d in days.iter_mut() {
        d.cap = d.cap.max(0);
    }

    // --- remaining work ----------------------------------------------------
    let mut rem0: BTreeMap<String, i64> = input.tasks.iter().map(|t| (t.id.clone(), t.remaining_s.max(0) * 1000)).collect();
    for b in &frozen {
        if b.end <= now || !matches!(b.state.as_str(), "planned" | "in_progress") {
            continue;
        }
        if let Some(t) = b.task_id.as_ref().and_then(|id| rem0.get_mut(id)) {
            *t = (*t - (b.end - b.start.max(now))).max(0);
        }
    }

    let mut frozen_end: BTreeMap<String, i64> = BTreeMap::new();
    for b in &frozen {
        if let Some(tid) = &b.task_id {
            let e = frozen_end.entry(tid.clone()).or_insert(i64::MIN);
            *e = (*e).max(b.end);
        }
    }

    let mut prereqs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let idset: BTreeSet<&String> = task_ids.iter().collect();
    for (t, pr) in &input.deps {
        if idset.contains(t) && idset.contains(pr) {
            prereqs.entry(t.clone()).or_default().push(pr.clone());
        }
    }
    for v in prereqs.values_mut() {
        v.sort();
        v.dedup();
    }

    // Effective deadlines, propagated backwards through prerequisites.
    let mut dl: BTreeMap<String, i64> = input.tasks.iter().map(|t| (t.id.clone(), t.deadline.unwrap_or(INF))).collect();
    for t in order.iter().rev() {
        let d_t = dl[t];
        if d_t >= INF {
            continue;
        }
        let r_t = rem0[t];
        if let Some(ps) = prereqs.get(t) {
            for pr in ps {
                let cand = d_t - r_t;
                if cand < dl[pr] {
                    dl.insert(pr.clone(), cand);
                }
            }
        }
    }
    let release: BTreeMap<String, i64> = input.tasks.iter().map(|t| (t.id.clone(), t.earliest_start.unwrap_or(now).max(now))).collect();

    let mut ctx = Ctx {
        input,
        tz,
        days,
        free,
        rem0,
        dl,
        release,
        prereqs,
        score_fp: BTreeMap::new(),
        slack: BTreeMap::new(),
        capacity_pts: Vec::new(),
        blocked,
        frozen_occ,
        frozen_end,
    };
    let min_block_ms = ctx.ms(p.min_block_s);
    ctx.capacity_pts = usable_capacity(&ctx.free, &ctx.days, min_block_ms);

    // --- priority ----------------------------------------------------------
    let mut assumptions = Vec::new();
    let max_rem = ctx.rem0.values().copied().max().unwrap_or(0).max(1);
    let (mut neutral_w, mut neutral_k) = (0, 0);
    for t in &input.tasks {
        let rem = ctx.rem0[&t.id];
        let d = ctx.dl[&t.id];
        let cap = if d >= INF { INF } else { ctx.capacity_before(d) };
        let u = if d >= INF { 0.0 } else { (rem as f64 / cap.max(60_000) as f64).clamp(0.0, 1.0) };
        let w = match t.weight {
            Some(w) => (w / 100.0).clamp(0.0, 1.0),
            None => {
                neutral_w += 1;
                0.5
            }
        };
        let k = match t.knowledge {
            Some(k) => k.clamp(0.0, 1.0),
            None => {
                neutral_k += 1;
                0.5
            }
        };
        let l = rem as f64 / max_rem as f64;
        let r = t.revision_due.map(|due| ((now - due).max(0) as f64 / (72.0 * MS_PER_HOUR as f64)).min(1.0)).unwrap_or(0.0);
        let s = t.importance.unwrap_or(0.5).clamp(0.0, 1.0);
        let score = 0.30 * u + 0.20 * w + 0.20 * k + 0.15 * l + 0.10 * r + 0.05 * s;
        ctx.score_fp.insert(t.id.clone(), (score * 1e6).round() as i64);
        ctx.slack.insert(t.id.clone(), if d >= INF { INF } else { cap - rem });
    }
    if neutral_w > 0 {
        assumptions.push(format!("{neutral_w} task(s) have no linked weight; a neutral grade importance of 50% was used."));
    }
    if neutral_k > 0 {
        assumptions.push(format!("{neutral_k} task(s) have no assessed topics; a neutral knowledge deficit was used."));
    }
    assumptions.push("Durations are estimates; actual study time will vary.".into());
    if input.tasks.iter().any(|t| t.deadline.map(|d| d > input.horizon_end).unwrap_or(false)) {
        assumptions.push("Some deadlines fall beyond the planning horizon; only work inside the horizon is scheduled.".into());
    }

    // --- capacity bound (prefix check) ------------------------------------
    let mut deadlines: Vec<i64> = ctx.dl.values().copied().filter(|d| *d < INF && *d <= input.horizon_end).collect();
    deadlines.sort_unstable();
    deadlines.dedup();
    let mut shortfalls = Vec::new();
    for dk in deadlines {
        let mut ids: Vec<String> = ctx.dl.iter().filter(|(_, d)| **d <= dk).map(|(k, _)| k.clone()).collect();
        ids.sort();
        let required: i64 = ids.iter().map(|i| ctx.rem0[i]).sum();
        let capacity = ctx.capacity_before(dk);
        if required > capacity {
            let label = input
                .tasks
                .iter()
                .filter(|t| t.deadline == Some(dk))
                .filter_map(|t| t.deadline_label.clone())
                .next()
                .unwrap_or_else(|| "Prerequisite deadline".into());
            shortfalls.push(Shortfall {
                deadline_at: dk,
                label,
                required_s: required / 1000,
                capacity_s: capacity / 1000,
                shortfall_s: (required - capacity) / 1000,
                task_ids: ids,
            });
        }
    }

    // --- allocation (stable run, then fresh run; keep the better) ----------
    let has_candidates = input.blocks.iter().any(|b| replannable(b, now));
    let stable = allocate(&ctx, true);
    let chosen = if has_candidates {
        let fresh = allocate(&ctx, false);
        if deadline_bound_unscheduled(&ctx, &fresh.rem) < deadline_bound_unscheduled(&ctx, &stable.rem) {
            fresh
        } else {
            stable
        }
    } else {
        stable
    };

    // --- diagnostics -------------------------------------------------------
    let short_ids: BTreeSet<String> = shortfalls.iter().flat_map(|s| s.task_ids.iter().cloned()).collect();
    let mut unscheduled = Vec::new();
    for t in &input.tasks {
        let left = chosen.rem[&t.id];
        if left <= 0 {
            continue;
        }
        let d = ctx.dl[&t.id];
        let reason = if ctx.release[&t.id] >= input.horizon_end {
            "not_released_in_horizon"
        } else if ctx.prereqs.get(&t.id).map(|ps| ps.iter().any(|p| chosen.rem[p] > 0)).unwrap_or(false) {
            "prerequisite_unscheduled"
        } else if short_ids.contains(&t.id) {
            "no_capacity_before_deadline"
        } else if !t.splittable {
            "no_slot_for_unsplittable"
        } else if d >= INF || d > input.horizon_end {
            "beyond_horizon"
        } else {
            "fragments_below_min_block"
        };
        unscheduled.push(Unscheduled { task_id: t.id.clone(), title: t.title.clone(), unscheduled_s: left / 1000, reason: reason.into() });
    }
    let max_short = shortfalls.iter().map(|s| s.shortfall_s).max().unwrap_or(0);
    let heuristic_gap_s = (deadline_bound_unscheduled(&ctx, &chosen.rem) / 1000 - max_short).max(0);

    let mut conflicts = Vec::new();
    let mut against: Vec<(String, Iv)> = input.busy.iter().map(|b| (b.label.clone(), (b.start, b.end))).collect();
    against.extend(iv::normalize(input.protected.clone()).into_iter().map(|x| ("Protected time".to_string(), x)));
    let mut frozen_future: Vec<&&BlockIn> = frozen.iter().filter(|b| b.end > now && matches!(b.state.as_str(), "planned" | "in_progress")).collect();
    frozen_future.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
    for b in &frozen_future {
        for (label, w) in &against {
            if iv::overlaps((b.start, b.end), *w) {
                conflicts.push(Conflict { block_id: b.id.clone(), title: b.title.clone(), start: b.start, end: b.end, with_label: label.clone(), with_start: w.0, with_end: w.1 });
            }
        }
    }
    for (i, a) in frozen_future.iter().enumerate() {
        for b in frozen_future.iter().skip(i + 1) {
            if iv::overlaps((a.start, a.end), (b.start, b.end)) {
                conflicts.push(Conflict { block_id: b.id.clone(), title: b.title.clone(), start: b.start, end: b.end, with_label: a.title.clone(), with_start: a.start, with_end: a.end });
            }
        }
    }

    let capacity_by_day = ctx
        .days
        .iter()
        .map(|d| {
            let allocated: i64 = chosen.blocks.iter().map(|b| iv::total(&iv::clip(&[(b.start, b.end)], d.start, d.end))).sum();
            DayCapacity {
                date: d.date.format("%Y-%m-%d").to_string(),
                free_s: iv::total(&iv::clip(&ctx.free, d.start, d.end)) / 1000,
                cap_s: d.cap / 1000,
                allocated_s: allocated / 1000,
            }
        })
        .collect();

    let mut blocks = chosen.blocks;
    blocks.sort_by(|a, b| (a.start, &a.task_id).cmp(&(b.start, &b.task_id)));
    let result = PlanResult { blocks, diagnostics: Diagnostics { shortfalls, unscheduled, heuristic_gap_s, conflicts, assumptions, capacity_by_day } };
    validate(&ctx, &result).map_err(PlanError::Invalid)?;
    Ok(result)
}

fn deadline_bound_unscheduled(ctx: &Ctx, rem: &BTreeMap<String, i64>) -> i64 {
    rem.iter().filter(|(id, _)| ctx.dl[*id] <= ctx.input.horizon_end).map(|(_, r)| *r).sum()
}

struct Alloc {
    blocks: Vec<PlannedBlock>,
    rem: BTreeMap<String, i64>,
}

fn task_by_id<'a>(input: &'a PlanInput, id: &str) -> &'a TaskIn {
    input.tasks.iter().find(|t| t.id == id).expect("task exists")
}

fn allocate(ctx: &Ctx, preserve: bool) -> Alloc {
    let input = ctx.input;
    let p = &input.prefs;
    let min_g = p.min_block_s * 1000;
    let max_b = p.max_block_s * 1000;
    let brk = p.break_s * 1000;
    let mut free = ctx.free.clone();
    let mut rem = ctx.rem0.clone();
    let mut cap: Vec<i64> = ctx.days.iter().map(|d| d.cap).collect();
    // Seeded from frozen blocks so a prerequisite's locked/manual block gates its dependents (H2).
    let mut last_end: BTreeMap<String, i64> = ctx.frozen_end.clone();
    let mut blocks: Vec<PlannedBlock> = Vec::new();
    let mut last_course: Option<String> = None;

    let carve = |free: &mut Vec<Iv>, s: i64, e: i64| {
        *free = iv::subtract(free, &[(s - brk, e + brk)]);
    };

    if preserve {
        let mut cands: Vec<&BlockIn> = input.blocks.iter().filter(|b| replannable(b, input.now)).collect();
        cands.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
        for b in cands {
            let Some(tid) = b.task_id.as_ref() else { continue };
            let Some(r) = rem.get(tid).copied() else { continue };
            let len = b.end - b.start;
            let no_prereqs = ctx.prereqs.get(tid).map(|v| v.is_empty()).unwrap_or(true);
            let Some(di) = ctx.day_index(b.start) else { continue };
            let same_day = b.end <= ctx.days[di].end;
            if r >= len
                && no_prereqs
                && same_day
                && b.end <= ctx.dl[tid].min(input.horizon_end)
                && b.start >= ctx.release[tid]
                && cap[di] >= len
                && iv::contained((b.start, b.end), &free)
            {
                carve(&mut free, b.start, b.end);
                cap[di] -= len;
                *rem.get_mut(tid).unwrap() -= len;
                let e = last_end.entry(tid.clone()).or_insert(0);
                *e = (*e).max(b.end);
                let t = task_by_id(input, tid);
                blocks.push(PlannedBlock { task_id: tid.clone(), course_id: t.course_id.clone(), title: t.title.clone(), start: b.start, end: b.end, preserved_from: Some(b.id.clone()) });
            }
        }
    }

    for (di, day) in ctx.days.iter().enumerate() {
        // Preferred-hours pieces first (time order), then the rest.
        let day_free = iv::clip(&free, day.start, day.end);
        let pref = match (p.preferred_start_minute, p.preferred_end_minute) {
            (Some(s), Some(e)) if e > s => vec![(local_to_utc_ms(day.date, s, ctx.tz), if e >= 1440 { day.end } else { local_to_utc_ms(day.date, e, ctx.tz) })],
            _ => vec![],
        };
        let mut pieces = iv::intersect(&day_free, &iv::normalize(pref.clone()));
        pieces.extend(iv::subtract(&day_free, &iv::normalize(pref)));
        for piece in pieces {
            let mut cursor = piece.0;
            loop {
                if cap[di] <= 0 {
                    break;
                }
                let subs = iv::intersect(&free, &[piece]);
                let Some(&sub) = subs.iter().find(|s| s.1 > cursor) else { break };
                cursor = cursor.max(sub.0);
                let avail = sub.1 - cursor;
                // Candidate ordering (§5.2).
                let mut cands: Vec<&TaskIn> = input
                    .tasks
                    .iter()
                    .filter(|t| rem[&t.id] > 0 && ctx.release[&t.id] <= cursor)
                    .filter(|t| ctx.prereqs.get(&t.id).map(|ps| ps.iter().all(|pr| rem[pr] <= 0 && last_end.get(pr).copied().unwrap_or(0) <= cursor)).unwrap_or(true))
                    .collect();
                cands.sort_by(|a, b| {
                    let same = |t: &TaskIn| last_course.as_deref() == Some(t.course_id.as_str());
                    (ctx.dl[&a.id], ctx.slack[&a.id], -ctx.score_fp[&a.id], !same(a), &a.id).cmp(&(ctx.dl[&b.id], ctx.slack[&b.id], -ctx.score_fp[&b.id], !same(b), &b.id))
                });
                let mut placed = false;
                for t in cands {
                    let r = rem[&t.id];
                    let min_b = t.min_block_s.map(|m| m * 1000).unwrap_or(min_g).max(1);
                    let limit = avail.min(cap[di]).min(ctx.dl[&t.id] - cursor).min(input.horizon_end - cursor);
                    if limit <= 0 {
                        continue;
                    }
                    let len = if !t.splittable {
                        if limit >= r {
                            r
                        } else {
                            continue;
                        }
                    } else {
                        let mut len = r.min(max_b).min(limit);
                        let left = r - len;
                        if left > 0 && left < min_b && len - (min_b - left) >= min_b {
                            len -= min_b - left; // avoid leaving an unusably small remainder
                        }
                        if !(len >= min_b || (len == r && len > 0)) {
                            continue;
                        }
                        len
                    };
                    let (s, e) = (cursor, cursor + len);
                    carve(&mut free, s, e);
                    cap[di] -= len;
                    *rem.get_mut(&t.id).unwrap() -= len;
                    // Keep the latest end: with preferred hours a task can receive a later
                    // block before an earlier one (review M4).
                    let le = last_end.entry(t.id.clone()).or_insert(e);
                    *le = (*le).max(e);
                    last_course = Some(t.course_id.clone());
                    blocks.push(PlannedBlock { task_id: t.id.clone(), course_id: t.course_id.clone(), title: t.title.clone(), start: s, end: e, preserved_from: None });
                    cursor = e;
                    placed = true;
                    break;
                }
                if !placed {
                    cursor = sub.1;
                }
            }
        }
    }
    Alloc { blocks, rem }
}

/// Hard-constraint validator. A violation is an engine bug: the result is rejected, never persisted.
fn validate(ctx: &Ctx, r: &PlanResult) -> Result<(), String> {
    let input = ctx.input;
    let windows = iv::clip(&iv::normalize(input.windows.clone()), input.now, input.horizon_end);
    let hard = iv::union(&iv::union(&iv::normalize(input.protected.clone()), &iv::normalize(input.busy.iter().map(|b| (b.start, b.end)).collect())), &ctx.frozen_occ);
    let mut sorted = r.blocks.clone();
    sorted.sort_by_key(|b| b.start);
    for w in sorted.windows(2) {
        if w[0].end > w[1].start {
            return Err(format!("overlapping planned blocks at {}", w[1].start));
        }
    }
    let mut per_day: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for b in &r.blocks {
        if b.start < input.now || b.end > input.horizon_end || b.end <= b.start {
            return Err("block outside [now, horizon)".into());
        }
        if !iv::contained((b.start, b.end), &windows) {
            return Err("block outside study windows".into());
        }
        if iv::any_overlap((b.start, b.end), &hard) {
            return Err("block overlaps protected, busy or frozen time".into());
        }
        if b.end > ctx.dl[&b.task_id] {
            return Err("block ends after its deadline".into());
        }
        if let Some(ps) = ctx.prereqs.get(&b.task_id) {
            for pr in ps {
                if r.blocks.iter().any(|x| &x.task_id == pr && x.end > b.start) || ctx.frozen_end.get(pr).map(|e| *e > b.start).unwrap_or(false) {
                    return Err("block scheduled before its prerequisite finished".into());
                }
            }
        }
        for (d, s, e) in split_at_local_midnight(b.start, b.end, ctx.tz) {
            *per_day.entry(d).or_default() += e - s;
        }
    }
    for d in &ctx.days {
        if per_day.get(&d.date).copied().unwrap_or(0) > d.cap {
            return Err(format!("daily cap exceeded on {}", d.date));
        }
    }
    let _ = &ctx.blocked;
    Ok(())
}

// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::time::{parse_date, MS_PER_MIN};

    const H: i64 = MS_PER_HOUR;

    fn day0() -> i64 {
        // Monday 2026-12-07 00:00 UTC
        local_day_start_ms(parse_date("2026-12-07").unwrap(), parse_tz("UTC").unwrap())
    }

    fn prefs() -> SchedPrefs {
        SchedPrefs { max_day_s: 24 * 3600, min_block_s: 30 * 60, max_block_s: 120 * 60, break_s: 0, preferred_start_minute: None, preferred_end_minute: None }
    }

    fn task(id: &str, rem_h: f64, deadline: Option<i64>) -> TaskIn {
        TaskIn {
            id: id.into(),
            course_id: "c1".into(),
            title: format!("Task {id}"),
            remaining_s: (rem_h * 3600.0) as i64,
            earliest_start: None,
            deadline,
            deadline_label: deadline.map(|_| format!("Exam {id}")),
            splittable: true,
            min_block_s: None,
            weight: Some(30.0),
            knowledge: Some(0.6),
            revision_due: None,
            importance: None,
        }
    }

    /// Study windows 09:00–17:00 (8 h) every day for `days` days.
    fn base(days: i64, tasks: Vec<TaskIn>) -> PlanInput {
        let d0 = day0();
        PlanInput {
            now: d0,
            tz: "UTC".into(),
            horizon_end: d0 + days * 24 * H,
            prefs: prefs(),
            windows: (0..days).map(|i| (d0 + i * 24 * H + 9 * H, d0 + i * 24 * H + 17 * H)).collect(),
            protected: vec![],
            busy: vec![],
            blocks: vec![],
            tasks,
            deps: vec![],
        }
    }

    #[test]
    fn t16_capacity_shortfall_24h_vs_32h() {
        // 3 days × 8 h = 24 h before the exam; 32 h of work.
        let exam = day0() + 3 * 24 * H;
        let input = base(5, vec![task("a", 20.0, Some(exam)), task("b", 12.0, Some(exam))]);
        let r = plan(&input).unwrap();
        let s = &r.diagnostics.shortfalls[0];
        assert_eq!(s.shortfall_s, 8 * 3600);
        assert_eq!(s.capacity_s, 24 * 3600);
        let allocated: i64 = r.blocks.iter().map(|b| b.end - b.start).sum();
        assert_eq!(allocated, 24 * H);
        let unsched: i64 = r.diagnostics.unscheduled.iter().map(|u| u.unscheduled_s).sum();
        assert_eq!(unsched, 8 * 3600);
        assert!(r.diagnostics.unscheduled.iter().all(|u| u.reason == "no_capacity_before_deadline"));
    }

    #[test]
    fn t17_early_deadline_flagged_despite_total_capacity() {
        // A due end of day 2 (16 h capacity) needs 20 h; B due day 10 needs 10 h; total capacity 80 h.
        let a_due = day0() + 2 * 24 * H;
        let b_due = day0() + 10 * 24 * H;
        let r = plan(&base(10, vec![task("a", 20.0, Some(a_due)), task("b", 10.0, Some(b_due))])).unwrap();
        assert_eq!(r.diagnostics.shortfalls.len(), 1);
        assert_eq!(r.diagnostics.shortfalls[0].deadline_at, a_due);
        assert_eq!(r.diagnostics.shortfalls[0].shortfall_s, 4 * 3600);
    }

    #[test]
    fn edf_and_blocks_respect_windows_caps_and_deadlines() {
        let mut input = base(4, vec![task("late", 3.0, Some(day0() + 4 * 24 * H)), task("soon", 3.0, Some(day0() + 24 * H))]);
        input.prefs.max_day_s = 4 * 3600;
        input.prefs.break_s = 10 * 60;
        let r = plan(&input).unwrap();
        assert_eq!(r.blocks[0].task_id, "soon");
        for b in &r.blocks {
            assert!(b.end - b.start <= 2 * H);
        }
        // Day 1: soon (2h) + break + soon (1h) = 3h ≤ 4h cap
        let day1: i64 = r.blocks.iter().filter(|b| b.start < day0() + 24 * H).map(|b| b.end - b.start).sum();
        assert!(day1 <= 4 * H);
        assert!(r.diagnostics.unscheduled.is_empty());
        // Breaks between consecutive blocks.
        for w in r.blocks.windows(2) {
            if w[0].end <= w[1].start && w[1].start - w[0].end < 10 * MS_PER_MIN {
                panic!("break not respected");
            }
        }
    }

    #[test]
    fn determinism_identical_input_identical_output() {
        let mk = || {
            let mut i = base(7, vec![task("a", 5.0, Some(day0() + 5 * 24 * H)), task("b", 7.0, None), task("c", 2.5, Some(day0() + 2 * 24 * H))]);
            i.deps = vec![("a".into(), "c".into())];
            i
        };
        let a = plan(&mk()).unwrap();
        let b = plan(&mk()).unwrap();
        assert_eq!(a, b);
        assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap());
    }

    #[test]
    fn t19_cycle_rejected() {
        let mut i = base(3, vec![task("a", 1.0, None), task("b", 1.0, None)]);
        i.deps = vec![("a".into(), "b".into()), ("b".into(), "a".into())];
        match plan(&i) {
            Err(PlanError::Cycle(ids)) => assert_eq!(ids, vec!["a".to_string(), "b".to_string()]),
            other => panic!("expected cycle, got {other:?}"),
        }
    }

    #[test]
    fn prerequisites_finish_before_dependents() {
        let mut i = base(3, vec![task("dep", 2.0, Some(day0() + 3 * 24 * H)), task("pre", 3.0, None)]);
        i.deps = vec![("dep".into(), "pre".into())];
        let r = plan(&i).unwrap();
        let pre_end = r.blocks.iter().filter(|b| b.task_id == "pre").map(|b| b.end).max().unwrap();
        let dep_start = r.blocks.iter().filter(|b| b.task_id == "dep").map(|b| b.start).min().unwrap();
        assert!(pre_end <= dep_start);
    }

    /// Review H2: a prerequisite whose remaining work sits in a frozen (locked) block on
    /// Friday must finish before the dependent starts.
    #[test]
    fn dependent_waits_for_prerequisites_frozen_block() {
        let d0 = day0();
        let fri = d0 + 4 * 24 * H;
        let mut i = base(7, vec![task("dep", 2.0, None), task("pre", 2.0, None)]);
        i.deps = vec![("dep".into(), "pre".into())];
        i.blocks = vec![BlockIn { id: "lk".into(), task_id: Some("pre".into()), course_id: Some("c1".into()), title: "Locked pre".into(), start: fri + 10 * H, end: fri + 12 * H, locked: true, state: "planned".into(), origin: "scheduler".into() }];
        let r = plan(&i).unwrap();
        let dep_start = r.blocks.iter().filter(|b| b.task_id == "dep").map(|b| b.start).min().expect("dep scheduled");
        assert!(dep_start >= fri + 12 * H, "dependent scheduled before its prerequisite's locked block ends");
    }

    /// Review M4: with preferred hours the prerequisite can get a later-in-day block
    /// first; the dependent must still wait for the latest prerequisite block, and the
    /// plan must not fail with an internal validation error.
    #[test]
    fn preferred_hours_ordering_keeps_prerequisite_max_end() {
        let mut i = base(3, vec![task("pre", 4.0, None), task("dep", 2.0, None)]);
        i.deps = vec![("dep".into(), "pre".into())];
        i.prefs.preferred_start_minute = Some(14 * 60);
        i.prefs.preferred_end_minute = Some(17 * 60);
        let r = plan(&i).expect("valid inputs must not produce an internal error");
        let pre_end = r.blocks.iter().filter(|b| b.task_id == "pre").map(|b| b.end).max().unwrap();
        let dep_start = r.blocks.iter().filter(|b| b.task_id == "dep").map(|b| b.start).min().unwrap();
        assert!(pre_end <= dep_start);
    }

    #[test]
    fn e3_meeting_moves_unlocked_block_to_next_valid_slot() {
        let d0 = day0();
        let mut i = base(2, vec![task("a", 1.5, Some(d0 + 2 * 24 * H))]);
        i.windows = vec![(d0 + 9 * H, d0 + 19 * H), (d0 + 24 * H + 9 * H, d0 + 24 * H + 19 * H)];
        i.now = d0 + 16 * H;
        i.blocks = vec![BlockIn { id: "blk".into(), task_id: Some("a".into()), course_id: Some("c1".into()), title: "A".into(), start: d0 + 17 * H, end: d0 + 18 * H + 30 * MS_PER_MIN, locked: false, state: "planned".into(), origin: "scheduler".into() }];
        // Without the meeting, the block is preserved unchanged.
        let r0 = plan(&i).unwrap();
        assert_eq!(r0.blocks.len(), 1);
        assert_eq!(r0.blocks[0].preserved_from.as_deref(), Some("blk"));
        // New meeting 17:00–18:30 → block moves to another valid slot.
        i.busy = vec![BusyIn { id: "m".into(), label: "Meeting".into(), start: d0 + 17 * H, end: d0 + 18 * H + 30 * MS_PER_MIN }];
        let r = plan(&i).unwrap();
        assert!(r.blocks.iter().all(|b| b.preserved_from.is_none()));
        assert!(r.blocks.iter().all(|b| !iv::overlaps((b.start, b.end), (d0 + 17 * H, d0 + 18 * H + 30 * MS_PER_MIN))));
        assert_eq!(r.blocks.iter().map(|b| b.end - b.start).sum::<i64>(), 90 * MS_PER_MIN);
        // No valid slot before the deadline → unscheduled, not forced.
        i.tasks[0].deadline = Some(d0 + 18 * H); // only 16:00–17:00 remains before it
        let r2 = plan(&i).unwrap();
        let placed: i64 = r2.blocks.iter().map(|b| b.end - b.start).sum();
        assert!(placed < 90 * MS_PER_MIN);
        assert!(!r2.diagnostics.unscheduled.is_empty());
    }

    #[test]
    fn t18_locked_block_overlapping_meeting_is_conflict_not_moved() {
        let d0 = day0();
        let mut i = base(2, vec![task("a", 1.5, None)]);
        i.blocks = vec![BlockIn { id: "lk".into(), task_id: Some("a".into()), course_id: Some("c1".into()), title: "Locked A".into(), start: d0 + 10 * H, end: d0 + 11 * H + 30 * MS_PER_MIN, locked: true, state: "planned".into(), origin: "scheduler".into() }];
        i.busy = vec![BusyIn { id: "m".into(), label: "Meeting".into(), start: d0 + 10 * H, end: d0 + 11 * H }];
        let r = plan(&i).unwrap();
        assert_eq!(r.diagnostics.conflicts.len(), 1);
        assert_eq!(r.diagnostics.conflicts[0].block_id, "lk");
        // The locked block's minutes count toward the task: nothing new is planned for it.
        assert!(r.blocks.is_empty());
    }

    #[test]
    fn e5_completed_block_frozen_and_counts_against_daily_cap() {
        let d0 = day0();
        let mut i = base(1, vec![task("a", 5.0, None)]);
        i.prefs.max_day_s = 4 * 3600;
        i.now = d0 + 14 * H;
        i.blocks = vec![BlockIn { id: "done".into(), task_id: Some("a".into()), course_id: Some("c1".into()), title: "A".into(), start: d0 + 11 * H + 30 * MS_PER_MIN, end: d0 + 13 * H, locked: false, state: "completed".into(), origin: "scheduler".into() }];
        let r = plan(&i).unwrap();
        // 1.5 h completed today → only 2.5 h of cap left, and only 3 h of window left anyway.
        let allocated: i64 = r.blocks.iter().map(|b| b.end - b.start).sum();
        assert_eq!(allocated, 150 * MS_PER_MIN);
        assert!(r.blocks.iter().all(|b| b.start >= i.now));
    }

    #[test]
    fn unsplittable_task_needs_single_slot() {
        let d0 = day0();
        let mut t = task("u", 3.0, None);
        t.splittable = false;
        let mut i = base(1, vec![t]);
        i.windows = vec![(d0 + 9 * H, d0 + 11 * H), (d0 + 12 * H, d0 + 14 * H)];
        let r = plan(&i).unwrap();
        assert!(r.blocks.is_empty());
        assert_eq!(r.diagnostics.unscheduled[0].reason, "no_slot_for_unsplittable");
    }

    #[test]
    fn dst_week_never_places_blocks_at_nonexistent_times() {
        let tz = parse_tz("Europe/Amsterdam").unwrap();
        let d = parse_date("2026-03-29").unwrap();
        let start = local_day_start_ms(d, tz);
        let windows = vec![(local_to_utc_ms(d, 60, tz), local_to_utc_ms(d, 5 * 60, tz))];
        let mut i = base(1, vec![task("a", 5.0, None)]);
        i.tz = "Europe/Amsterdam".into();
        i.now = start;
        i.horizon_end = local_day_start_ms(d + Duration::days(1), tz);
        i.windows = windows;
        let r = plan(&i).unwrap();
        let allocated: i64 = r.blocks.iter().map(|b| b.end - b.start).sum();
        assert_eq!(allocated, 3 * H); // 01:00–05:00 local is 3 real hours on spring-forward day
    }

    #[test]
    fn heuristic_gap_distinguished_from_capacity_bound() {
        // 4 × 20-min fragments: 80 min capacity, but 30-min minimum blocks ⇒ nothing fits.
        let d0 = day0();
        let mut i = base(1, vec![task("a", 1.0, Some(d0 + 20 * H))]);
        i.windows = (0..4).map(|k| (d0 + (9 + k) * H, d0 + (9 + k) * H + 20 * MS_PER_MIN)).collect();
        let r = plan(&i).unwrap();
        // Capacity bound counts only usable fragments (≥ min block) → shortfall of 1 h.
        assert_eq!(r.diagnostics.shortfalls[0].shortfall_s, 3600);
        assert_eq!(r.diagnostics.heuristic_gap_s, 0);
    }
}
