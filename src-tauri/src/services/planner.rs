//! Planner service: assembles scheduler inputs from the database, persists plan
//! versions (preview → apply / discard / undo), computes diffs, and handles
//! manual block operations (SCHEDULING_ENGINE §8–9).
//!
//! Invariants: completed sessions and historical blocks are never rewritten;
//! previews computed from an older planning revision cannot be applied; applying
//! the same preview twice returns the same result.

use crate::domain::availability::{self, ExceptionIn, LabeledIv, RuleIn};
use crate::domain::clock::{new_id, Clock};
use crate::domain::intervals::{self as iv, Iv};
use crate::domain::scheduler::{self, BlockIn, BusyIn, Diagnostics, PlanError, PlanInput, SchedPrefs, TaskIn};
use crate::domain::time::{local_date, local_day_start_ms, parse_date, parse_tz, split_at_local_midnight, MS_PER_DAY};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::services::planning_revision;
use crate::services::settings::Preferences;
use chrono::Duration;
use chrono_tz::Tz;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposedBlock {
    pub task_id: String,
    pub course_id: String,
    pub course_code: String,
    pub course_color: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub preserved_from: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffEntry {
    /// added | removed | moved | unchanged
    pub kind: String,
    pub task_id: Option<String>,
    pub title: String,
    pub course_code: String,
    pub course_color: String,
    pub old_start: Option<i64>,
    pub old_end: Option<i64>,
    pub new_start: Option<i64>,
    pub new_end: Option<i64>,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDiff {
    pub entries: Vec<DiffEntry>,
    pub preserved_s: i64,
    pub added_s: i64,
    pub removed_s: i64,
    pub added: i64,
    pub removed: i64,
    pub moved: i64,
    pub unchanged: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanPreview {
    pub plan_id: String,
    pub status: String,
    pub trigger: String,
    pub input_revision: i64,
    pub current_revision: i64,
    pub stale: bool,
    pub generated_at: i64,
    pub horizon_start: i64,
    pub horizon_end: i64,
    pub proposal: Vec<ProposedBlock>,
    pub diff: PlanDiff,
    pub diagnostics: Diagnostics,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerStatus {
    pub current_revision: i64,
    pub applied_plan_id: Option<String>,
    pub applied_revision: Option<i64>,
    pub applied_at: Option<i64>,
    pub out_of_date: bool,
    pub reason: Option<String>,
    pub pending_preview_id: Option<String>,
    pub auto_replan: bool,
    pub eligible_tasks: i64,
    pub missed_blocks: i64,
    /// Open revision items not yet turned into review tasks (they are added on the next preview).
    pub pending_revision_items: i64,
    /// Upcoming-assessment study tasks suggested and awaiting the user's review.
    pub suggestion_count: i64,
    /// Diagnostics from the applied plan (shortfalls/unscheduled stay visible after apply).
    pub applied_diagnostics: Option<Diagnostics>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockView {
    pub id: String,
    pub task_id: Option<String>,
    pub course_id: Option<String>,
    pub course_code: Option<String>,
    pub course_color: Option<String>,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub locked: bool,
    pub state: String,
    pub origin: String,
    pub conflict: bool,
    pub conflict_with: Option<String>,
    pub completion_criteria: Option<String>,
    pub task_estimate_s: Option<i64>,
    pub task_remaining_s: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusyView {
    pub id: String,
    pub label: String,
    pub calendar: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeadlineView {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub course_code: String,
    pub course_color: String,
    pub due_at: i64,
    pub date_only: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerView {
    pub timezone: String,
    pub blocks: Vec<BlockView>,
    pub busy: Vec<BusyView>,
    pub deadlines: Vec<DeadlineView>,
    pub windows: Vec<Iv>,
    pub protected: Vec<LabeledIv>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockSnapshot {
    id: String,
    task_id: Option<String>,
    course_id: Option<String>,
    title: String,
    start: i64,
    end: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplyRecord {
    prior: Vec<BlockSnapshot>,
    inserted: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoReport {
    pub restored: i64,
    pub not_restored: Vec<DiffEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewItem {
    pub block_id: String,
    pub task_id: Option<String>,
    pub title: String,
    pub course_code: Option<String>,
    pub start: i64,
    pub end: i64,
    pub state: String,
    pub task_remaining_s: Option<i64>,
}

// ---------------------------------------------------------------------------
// Input assembly
// ---------------------------------------------------------------------------

struct Loaded {
    input: PlanInput,
    course_meta: BTreeMap<String, (String, String)>,
}

fn prefs(c: &Connection) -> AppResult<(String, Preferences)> {
    let (tz, json): (String, String) = c.query_row("SELECT timezone, preferences_json FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok((tz, serde_json::from_str(&json).unwrap_or_default()))
}

fn mastery_value(status: &str) -> f64 {
    match status {
        "relearn" => 1.0,
        "redo" => 0.75,
        "mastered_revisit" => 0.35,
        "mastered" => 0.1,
        _ => 0.6,
    }
}

fn mean_k(c: &Connection, sql: &str, p: &[&dyn rusqlite::ToSql]) -> AppResult<Option<f64>> {
    let mut st = c.prepare(sql)?;
    let v: Vec<String> = st.query_map(p, |r| r.get(0))?.collect::<Result<_, _>>()?;
    if v.is_empty() {
        return Ok(None);
    }
    Ok(Some(v.iter().map(|s| mastery_value(s)).sum::<f64>() / v.len() as f64))
}

const TOPIC_STATUS: &str = "SELECT COALESCE(m.status, 'not_tested') FROM topic t LEFT JOIN mastery_record m ON m.subject_kind='topic' AND m.subject_id=t.id
     WHERE t.archived_at IS NULL AND t.inventory_status='confirmed' AND t.scope='in_scope'";

// Busy normalization lives in `domain::busy` (shared with calendar sync).
pub use crate::domain::busy::{busy_from_events, EventRow};

pub(crate) fn load_events(c: &Connection, from: i64, to: i64, default_tz: Tz) -> AppResult<Vec<(BusyIn, String, bool)>> {
    let mut st = c.prepare(
        "SELECT e.event_id, COALESCE(e.summary,''), cal.summary, e.start_at, e.end_at, e.all_day, e.start_date, e.end_date, e.status, e.transparency,
                e.self_response, cal.tentative_busy, cal.all_day_busy, cal.privacy_generic, COALESCE(e.timezone, cal.timezone)
         FROM calendar_event e JOIN calendar cal ON cal.id = e.calendar_id JOIN calendar_account acc ON acc.id = cal.account_id
         WHERE cal.selected = 1 AND cal.is_app_owned = 0 AND acc.status <> 'disconnected'
           AND ((e.all_day = 0 AND e.end_at > ?1 AND e.start_at < ?2) OR e.all_day = 1)
         ORDER BY e.start_at, e.event_id",
    )?;
    let rows: Vec<EventRow> = st
        .query_map(params![from, to], |r| {
            Ok(EventRow {
                event_id: r.get(0)?,
                summary: r.get(1)?,
                calendar: r.get(2)?,
                start_at: r.get(3)?,
                end_at: r.get(4)?,
                all_day: r.get::<_, i64>(5)? != 0,
                start_date: r.get(6)?,
                end_date: r.get(7)?,
                status: r.get(8)?,
                transparency: r.get(9)?,
                self_response: r.get(10)?,
                tentative_busy: r.get::<_, i64>(11)? != 0,
                all_day_busy: r.get::<_, i64>(12)? != 0,
                privacy_generic: r.get::<_, i64>(13)? != 0,
                timezone: r.get(14)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(busy_from_events(&rows, default_tz).into_iter().filter(|(b, _, _)| b.end > from && b.start < to).collect())
}

pub(crate) fn load_rules(c: &Connection) -> AppResult<(Vec<RuleIn>, Vec<ExceptionIn>)> {
    let mut st = c.prepare(
        "SELECT kind, label, weekdays, start_minute, end_minute, timezone, valid_from, valid_until FROM availability_rule WHERE archived_at IS NULL ORDER BY id",
    )?;
    let rules = st
        .query_map([], |r| {
            Ok(RuleIn {
                kind: r.get(0)?,
                label: r.get(1)?,
                weekdays: r.get(2)?,
                start_minute: r.get(3)?,
                end_minute: r.get(4)?,
                timezone: r.get(5)?,
                valid_from: r.get(6)?,
                valid_until: r.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut st = c.prepare("SELECT date, kind, start_minute, end_minute, timezone FROM availability_exception ORDER BY date, id")?;
    let ex = st
        .query_map([], |r| Ok(ExceptionIn { date: r.get(0)?, kind: r.get(1)?, start_minute: r.get(2)?, end_minute: r.get(3)?, timezone: r.get(4)? }))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok((rules, ex))
}

fn load_input(c: &Connection, now: i64) -> AppResult<Loaded> {
    let (tz_name, prefs) = prefs(c)?;
    let tz = parse_tz(&tz_name)?;
    let s = &prefs.schedule;
    let horizon_end = now + s.horizon_days * MS_PER_DAY;
    let today_start = local_day_start_ms(local_date(now, tz), tz);

    let (rules, exceptions) = load_rules(c)?;
    let ex = availability::expand(&rules, &exceptions, tz, today_start - MS_PER_DAY, horizon_end + MS_PER_DAY);

    let busy: Vec<BusyIn> = load_events(c, today_start, horizon_end, tz)?.into_iter().map(|(b, _, _)| b).collect();

    let mut course_meta = BTreeMap::new();
    {
        let mut st = c.prepare("SELECT id, code, color FROM course")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
            let (id, code, color) = row?;
            course_meta.insert(id, (code, color));
        }
    }

    let mut st = c.prepare(
        "SELECT id, task_id, course_id, title, start_at, end_at, locked, state, origin FROM schedule_block
         WHERE state IN ('planned','in_progress','completed') AND end_at > ?1 AND start_at < ?2 ORDER BY start_at, id",
    )?;
    let blocks: Vec<BlockIn> = st
        .query_map(params![today_start, horizon_end], |r| {
            Ok(BlockIn {
                id: r.get(0)?,
                task_id: r.get(1)?,
                course_id: r.get(2)?,
                title: r.get(3)?,
                start: r.get(4)?,
                end: r.get(5)?,
                locked: r.get::<_, i64>(6)? != 0,
                state: r.get(7)?,
                origin: r.get(8)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    let mut st = c.prepare(
        "SELECT t.id, t.course_id, t.title, t.remaining_s, t.earliest_start_at, t.deadline_at, t.splittable, t.min_block_s, t.importance,
                t.topic_id, t.chapter_id, t.assessment_id, t.revision_item_id,
                a.due_at, a.title, a.weight, g.due_at, g.title, g.weight, co.code
         FROM study_task t JOIN course co ON co.id = t.course_id
         LEFT JOIN assessment a ON a.id = t.assessment_id AND a.archived_at IS NULL AND a.status = 'upcoming'
         LEFT JOIN assignment g ON g.id = t.assignment_id AND g.archived_at IS NULL
         WHERE t.archived_at IS NULL AND co.archived_at IS NULL AND t.remaining_s > 0
           AND t.status IN ('backlog','ready','scheduled','partial','in_progress')
         ORDER BY t.id",
    )?;
    struct Raw {
        t: TaskIn,
        topic: Option<String>,
        chapter: Option<String>,
        assessment: Option<String>,
        revision: Option<String>,
    }
    let raws: Vec<Raw> = st
        .query_map([], |r| {
            let own: Option<i64> = r.get(5)?;
            let a_due: Option<i64> = r.get(13)?;
            let a_title: Option<String> = r.get(14)?;
            let a_w: Option<f64> = r.get(15)?;
            let g_due: Option<i64> = r.get(16)?;
            let g_title: Option<String> = r.get(17)?;
            let g_w: Option<f64> = r.get(18)?;
            let code: String = r.get(19)?;
            let title: String = r.get(2)?;
            let mut cands: Vec<(i64, String)> = Vec::new();
            if let Some(d) = own {
                cands.push((d, format!("{code} · {title}")));
            }
            if let (Some(d), Some(t)) = (a_due, &a_title) {
                cands.push((d, format!("{code} {t}")));
            }
            if let (Some(d), Some(t)) = (g_due, &g_title) {
                cands.push((d, format!("{code} {t}")));
            }
            cands.sort();
            let (deadline, label) = cands.into_iter().next().map(|(d, l)| (Some(d), Some(l))).unwrap_or((None, None));
            Ok(Raw {
                t: TaskIn {
                    id: r.get(0)?,
                    course_id: r.get(1)?,
                    title,
                    remaining_s: r.get(3)?,
                    earliest_start: r.get(4)?,
                    deadline,
                    deadline_label: label,
                    splittable: r.get::<_, i64>(6)? != 0,
                    min_block_s: r.get(7)?,
                    weight: a_w.or(g_w),
                    knowledge: None,
                    revision_due: None,
                    importance: r.get(8)?,
                },
                topic: r.get(9)?,
                chapter: r.get(10)?,
                assessment: r.get(11)?,
                revision: r.get(12)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut tasks = Vec::with_capacity(raws.len());
    for mut raw in raws {
        raw.t.knowledge = if let Some(tp) = &raw.topic {
            mean_k(c, &format!("{TOPIC_STATUS} AND t.id = ?1"), &[tp])?
        } else if let Some(ch) = &raw.chapter {
            mean_k(c, &format!("{TOPIC_STATUS} AND t.chapter_id = ?1"), &[ch])?
        } else if let Some(a) = &raw.assessment {
            let scope_all: i64 = c.query_row("SELECT scope_all FROM assessment WHERE id = ?1", [a], |r| r.get(0)).unwrap_or(1);
            if scope_all != 0 {
                mean_k(c, &format!("{TOPIC_STATUS} AND t.course_id = ?1"), &[&raw.t.course_id])?
            } else {
                mean_k(
                    c,
                    &format!(
                        "{TOPIC_STATUS} AND (t.id IN (SELECT topic_id FROM assessment_topic WHERE assessment_id = ?1)
                                         OR t.chapter_id IN (SELECT chapter_id FROM assessment_chapter WHERE assessment_id = ?1))"
                    ),
                    &[a],
                )?
            }
        } else {
            None
        };
        if let Some(rid) = &raw.revision {
            raw.t.revision_due = c.query_row("SELECT due_at FROM revision_item WHERE id = ?1", [rid], |r| r.get(0)).optional()?.flatten();
        }
        tasks.push(raw.t);
    }
    let ids: std::collections::BTreeSet<String> = tasks.iter().map(|t| t.id.clone()).collect();
    let mut st = c.prepare("SELECT task_id, prerequisite_id FROM task_dependency ORDER BY task_id, prerequisite_id")?;
    let deps: Vec<(String, String)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .filter_map(Result::ok)
        .filter(|(a, b): &(String, String)| ids.contains(a) && ids.contains(b))
        .collect();

    let input = PlanInput {
        now,
        tz: tz_name,
        horizon_end,
        prefs: SchedPrefs {
            max_day_s: s.max_study_minutes_per_day * 60,
            min_block_s: s.min_block_minutes * 60,
            max_block_s: s.max_block_minutes * 60,
            break_s: s.break_minutes * 60,
            preferred_start_minute: s.preferred_start_minute,
            preferred_end_minute: s.preferred_end_minute,
        },
        windows: ex.windows.clone(),
        protected: ex.protected.clone(),
        busy,
        blocks,
        tasks,
        deps,
    };
    Ok(Loaded { input, course_meta })
}

fn input_hash(input: &PlanInput) -> AppResult<String> {
    let json = serde_json::to_vec(input)?;
    Ok(Sha256::digest(&json).iter().map(|b| format!("{b:02x}")).collect())
}

fn map_plan_err(e: PlanError) -> AppError {
    match e {
        PlanError::Cycle(ids) => AppError::invalid("Some tasks depend on each other in a circle. Fix the prerequisites before planning.")
            .with_details(serde_json::json!({ "cycle": ids })),
        PlanError::Invalid(m) => AppError::internal(format!("The scheduler produced an invalid plan and it was discarded ({m}).")),
    }
}

// ---------------------------------------------------------------------------
// Diff
// ---------------------------------------------------------------------------

fn current_replannable(c: &Connection, now: i64) -> AppResult<Vec<BlockSnapshot>> {
    let mut st = c.prepare(
        "SELECT id, task_id, course_id, title, start_at, end_at FROM schedule_block
         WHERE state = 'planned' AND locked = 0 AND origin = 'scheduler' AND start_at >= ?1 ORDER BY start_at, id",
    )?;
    let rows = st.query_map([now], |r| Ok(BlockSnapshot { id: r.get(0)?, task_id: r.get(1)?, course_id: r.get(2)?, title: r.get(3)?, start: r.get(4)?, end: r.get(5)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn compute_diff(old: &[BlockSnapshot], new: &[ProposedBlock], loaded: &Loaded) -> PlanDiff {
    let meta = |cid: &Option<String>| cid.as_ref().and_then(|c| loaded.course_meta.get(c)).cloned().unwrap_or_default();
    let busy_all = iv::union(&iv::normalize(loaded.input.protected.clone()), &iv::normalize(loaded.input.busy.iter().map(|b| (b.start, b.end)).collect()));
    let eligible: std::collections::BTreeSet<&String> = loaded.input.tasks.iter().map(|t| &t.id).collect();
    let mut d = PlanDiff::default();
    let preserved: std::collections::BTreeSet<&String> = new.iter().filter_map(|b| b.preserved_from.as_ref()).collect();
    // Per task: old non-preserved blocks vs new non-preserved blocks, paired in time order as moves.
    let mut olds: BTreeMap<String, Vec<&BlockSnapshot>> = BTreeMap::new();
    for b in old.iter().filter(|b| !preserved.contains(&b.id)) {
        olds.entry(b.task_id.clone().unwrap_or_default()).or_default().push(b);
    }
    let mut news: BTreeMap<String, Vec<&ProposedBlock>> = BTreeMap::new();
    for b in new {
        if b.preserved_from.is_some() {
            d.unchanged += 1;
            d.preserved_s += (b.end - b.start) / 1000;
            continue;
        }
        news.entry(b.task_id.clone()).or_default().push(b);
    }
    let removal_reason = |b: &BlockSnapshot| -> String {
        if iv::any_overlap((b.start, b.end), &busy_all) {
            "Its time slot is now busy".into()
        } else if b.task_id.as_ref().map(|t| !eligible.contains(t)).unwrap_or(true) {
            "Task finished, removed or has no remaining time".into()
        } else {
            "Rebalanced to meet deadlines".into()
        }
    };
    let mut keys: Vec<String> = olds.keys().chain(news.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        let o = olds.get(&k).cloned().unwrap_or_default();
        let n = news.get(&k).cloned().unwrap_or_default();
        let pairs = o.len().min(n.len());
        for i in 0..pairs {
            let (ob, nb) = (o[i], n[i]);
            let (code, color) = meta(&Some(nb.course_id.clone()));
            d.moved += 1;
            d.entries.push(DiffEntry {
                kind: "moved".into(),
                task_id: Some(k.clone()),
                title: nb.title.clone(),
                course_code: code,
                course_color: color,
                old_start: Some(ob.start),
                old_end: Some(ob.end),
                new_start: Some(nb.start),
                new_end: Some(nb.end),
                reason: removal_reason(ob),
            });
        }
        for ob in o.iter().skip(pairs) {
            let (code, color) = meta(&ob.course_id);
            d.removed += 1;
            d.removed_s += (ob.end - ob.start) / 1000;
            d.entries.push(DiffEntry {
                kind: "removed".into(),
                task_id: ob.task_id.clone(),
                title: ob.title.clone(),
                course_code: code,
                course_color: color,
                old_start: Some(ob.start),
                old_end: Some(ob.end),
                new_start: None,
                new_end: None,
                reason: removal_reason(ob),
            });
        }
        for nb in n.iter().skip(pairs) {
            let (code, color) = meta(&Some(nb.course_id.clone()));
            d.added += 1;
            d.added_s += (nb.end - nb.start) / 1000;
            d.entries.push(DiffEntry {
                kind: "added".into(),
                task_id: Some(k.clone()),
                title: nb.title.clone(),
                course_code: code,
                course_color: color,
                old_start: None,
                old_end: None,
                new_start: Some(nb.start),
                new_end: Some(nb.end),
                reason: if o.is_empty() { "Scheduled remaining work".into() } else { "Additional time for this task".into() },
            });
        }
    }
    d.entries.sort_by(|a, b| (a.new_start.or(a.old_start), &a.title).cmp(&(b.new_start.or(b.old_start), &b.title)));
    d
}

// ---------------------------------------------------------------------------
// Plan lifecycle
// ---------------------------------------------------------------------------

fn latest_applied(c: &Connection) -> AppResult<Option<(String, i64, i64, String)>> {
    Ok(c.query_row(
        "SELECT id, input_revision, COALESCE(applied_at, generated_at), diagnostics_json FROM plan_version WHERE status = 'applied'
         ORDER BY applied_at DESC, generated_at DESC LIMIT 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )
    .optional()?)
}

/// Generate a preview from the current inputs. Marks past planned blocks as missed.
pub fn preview(db: &Db, clock: &dyn Clock, trigger: &str) -> AppResult<PlanPreview> {
    let now = clock.now_ms();
    let id = new_id();
    db.tx(|tx| {
        tx.execute("UPDATE schedule_block SET state = 'missed', updated_at = ?1 WHERE state = 'planned' AND end_at <= ?1", [now])?;
        tx.execute("UPDATE plan_version SET status = 'discarded' WHERE status = 'preview'", [])?;
        // Phase 8: open revision items become review tasks before inputs are read.
        crate::services::revision_tasks::sync(tx, now)?;
        let loaded = load_input(tx, now)?;
        let result = scheduler::plan(&loaded.input).map_err(map_plan_err)?;
        let old = current_replannable(tx, now)?;
        // A re-created block identical to an existing one (same task and times) is the same
        // block: keep it, so the diff shows no fake "move" and apply keeps its row.
        let mut claimed: std::collections::BTreeSet<String> =
            result.blocks.iter().filter_map(|b| b.preserved_from.clone()).collect();
        let proposal: Vec<ProposedBlock> = result
            .blocks
            .iter()
            .map(|b| {
                let (code, color) = loaded.course_meta.get(&b.course_id).cloned().unwrap_or_default();
                let preserved_from = b.preserved_from.clone().or_else(|| {
                    let same = old.iter().find(|o| {
                        !claimed.contains(&o.id) && o.task_id.as_deref() == Some(b.task_id.as_str()) && o.start == b.start && o.end == b.end
                    })?;
                    claimed.insert(same.id.clone());
                    Some(same.id.clone())
                });
                ProposedBlock {
                    task_id: b.task_id.clone(),
                    course_id: b.course_id.clone(),
                    course_code: code,
                    course_color: color,
                    title: b.title.clone(),
                    start: b.start,
                    end: b.end,
                    preserved_from,
                }
            })
            .collect();
        let diff = compute_diff(&old, &proposal, &loaded);
        let revision = planning_revision::current(tx)?;
        let parent = latest_applied(tx)?.map(|p| p.0);
        tx.execute(
            "INSERT INTO plan_version(id, parent_id, input_revision, input_hash, generated_at, horizon_start, horizon_end, status, trigger_reason,
                                      proposal_json, diff_json, diagnostics_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,'preview',?8,?9,?10,?11)",
            params![
                id,
                parent,
                revision,
                input_hash(&loaded.input)?,
                now,
                now,
                loaded.input.horizon_end,
                trigger,
                serde_json::to_string(&proposal)?,
                serde_json::to_string(&diff)?,
                serde_json::to_string(&result.diagnostics)?
            ],
        )?;
        Ok(())
    })?;
    get_plan(db, &id)
}

pub fn get_plan(db: &Db, id: &str) -> AppResult<PlanPreview> {
    db.with(|c| {
        let row = c
            .query_row(
                "SELECT status, trigger_reason, input_revision, generated_at, horizon_start, horizon_end, proposal_json, diff_json, diagnostics_json
                 FROM plan_version WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| AppError::not_found("Plan"))?;
        let current = planning_revision::current(c)?;
        Ok(PlanPreview {
            plan_id: id.to_string(),
            stale: row.0 == "preview" && current != row.2,
            status: row.0,
            trigger: row.1,
            input_revision: row.2,
            current_revision: current,
            generated_at: row.3,
            horizon_start: row.4,
            horizon_end: row.5,
            proposal: serde_json::from_str(&row.6)?,
            diff: serde_json::from_str(&row.7)?,
            diagnostics: serde_json::from_str(&row.8)?,
        })
    })
}

/// Apply a preview. Stale previews are rejected; applying twice returns the same plan.
pub fn apply(db: &Db, clock: &dyn Clock, plan_id: &str) -> AppResult<PlanPreview> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let (status, rev, proposal_json): (String, i64, String) = tx
            .query_row("SELECT status, input_revision, proposal_json FROM plan_version WHERE id = ?1", [plan_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?
            .ok_or_else(|| AppError::not_found("Plan"))?;
        if status == "applied" {
            return Ok(()); // idempotent (T20)
        }
        if status != "preview" {
            return Err(AppError::conflict("This plan preview is no longer available. Generate a new one."));
        }
        let current = planning_revision::current(tx)?;
        let proposal: Vec<ProposedBlock> = serde_json::from_str(&proposal_json)?;
        if current != rev || proposal.iter().any(|b| b.start < now && b.preserved_from.is_none()) {
            return Err(AppError::new(ErrorCode::StaleRevision, "Your plans changed since this preview was made. Review the updated preview.")
                .retryable(false)
                .with_details(serde_json::json!({ "previewRevision": rev, "currentRevision": current })));
        }
        // Every block the preview meant to keep must still be planned (review M5): an undo
        // or manual edit since the preview could have changed it.
        for pid in proposal.iter().filter_map(|b| b.preserved_from.as_ref()) {
            let st: Option<String> = tx.query_row("SELECT state FROM schedule_block WHERE id = ?1", [pid], |r| r.get(0)).optional()?;
            if st.as_deref() != Some("planned") {
                return Err(AppError::new(ErrorCode::StaleRevision, "Your plan changed since this preview was made. Review the updated preview.")
                    .retryable(false)
                    .with_details(serde_json::json!({ "previewRevision": rev, "currentRevision": current })));
            }
        }
        let prior = current_replannable(tx, now)?;
        let keep: std::collections::BTreeSet<&String> = proposal.iter().filter_map(|b| b.preserved_from.as_ref()).collect();
        for b in prior.iter().filter(|b| !keep.contains(&b.id)) {
            tx.execute("UPDATE schedule_block SET state = 'superseded', updated_at = ?2 WHERE id = ?1", params![b.id, now])?;
        }
        let mut inserted = Vec::new();
        for b in proposal.iter().filter(|b| b.preserved_from.is_none()) {
            let bid = new_id();
            tx.execute(
                "INSERT INTO schedule_block(id, plan_id, task_id, course_id, title, start_at, end_at, locked, state, origin, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,0,'planned','scheduler',?8,?8)",
                params![bid, plan_id, b.task_id, b.course_id, b.title, b.start, b.end, now],
            )?;
            inserted.push(bid);
        }
        let mut task_ids: Vec<&String> = proposal.iter().map(|b| &b.task_id).collect();
        task_ids.sort();
        task_ids.dedup();
        for t in task_ids {
            tx.execute("UPDATE study_task SET status = 'scheduled', updated_at = ?2 WHERE id = ?1 AND status IN ('backlog','ready')", params![t, now])?;
        }
        let record = ApplyRecord { prior: prior.into_iter().filter(|b| !keep.contains(&b.id)).collect(), inserted };
        tx.execute("UPDATE plan_version SET status = 'superseded' WHERE status = 'applied'", [])?;
        // The schedule changed: other previews become stale (M5). The applied plan reflects
        // the new revision, so it is not reported as out of date.
        let new_rev = planning_revision::bump(tx, "a plan was applied")?;
        tx.execute(
            "UPDATE plan_version SET status = 'applied', applied_at = ?2, prior_blocks_json = ?3, input_revision = ?4 WHERE id = ?1",
            params![plan_id, now, serde_json::to_string(&record)?, new_rev],
        )?;
        Ok(())
    })?;
    get_plan(db, plan_id)
}

pub fn discard(db: &Db, plan_id: &str) -> AppResult<()> {
    db.with(|c| {
        let n = c.execute("UPDATE plan_version SET status = 'discarded' WHERE id = ?1 AND status = 'preview'", [plan_id])?;
        if n == 0 {
            return Err(AppError::not_found("Plan preview"));
        }
        Ok(())
    })
}

/// Undo the latest applied plan: restore prior future blocks that are still valid.
pub fn undo(db: &Db, clock: &dyn Clock, plan_id: &str) -> AppResult<UndoReport> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let latest = latest_applied(tx)?.ok_or_else(|| AppError::not_found("Applied plan"))?;
        if latest.0 != plan_id {
            return Err(AppError::conflict("Only the most recently applied plan can be undone."));
        }
        let (record_json, parent): (Option<String>, Option<String>) =
            tx.query_row("SELECT prior_blocks_json, parent_id FROM plan_version WHERE id = ?1", [plan_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let record: ApplyRecord = record_json.map(|j| serde_json::from_str(&j)).transpose()?.unwrap_or_default();
        for bid in &record.inserted {
            tx.execute("UPDATE schedule_block SET state = 'superseded', updated_at = ?2 WHERE id = ?1 AND state = 'planned' AND start_at >= ?2", params![bid, now])?;
        }
        let loaded = load_input(tx, now)?;
        let hard = iv::union(&iv::normalize(loaded.input.protected.clone()), &iv::normalize(loaded.input.busy.iter().map(|b| (b.start, b.end)).collect()));
        let mut occupied = iv::normalize(
            loaded.input.blocks.iter().filter(|b| matches!(b.state.as_str(), "planned" | "in_progress" | "completed") && b.end > now).map(|b| (b.start, b.end)).collect(),
        );
        let windows = iv::normalize(loaded.input.windows.clone());
        let tz = parse_tz(&loaded.input.tz)?;
        let cap_ms = loaded.input.prefs.max_day_s * 1000;
        let deadlines: BTreeMap<&str, Option<i64>> = loaded.input.tasks.iter().map(|t| (t.id.as_str(), t.deadline)).collect();
        // Task blocks that currently hold time (for prerequisite ordering), plus per-day use.
        let mut task_blocks: Vec<(String, i64, i64)> = loaded
            .input
            .blocks
            .iter()
            .filter(|b| matches!(b.state.as_str(), "planned" | "in_progress" | "completed"))
            .filter_map(|b| b.task_id.clone().map(|t| (t, b.start, b.end)))
            .collect();
        let mut day_used: BTreeMap<chrono::NaiveDate, i64> = BTreeMap::new();
        for b in loaded.input.blocks.iter().filter(|b| matches!(b.state.as_str(), "planned" | "in_progress" | "completed")) {
            for (d, s0, e0) in split_at_local_midnight(b.start, b.end, tz) {
                *day_used.entry(d).or_default() += e0 - s0;
            }
        }
        let mut restored = 0;
        let mut not_restored = Vec::new();
        for b in &record.prior {
            let span = (b.start, b.end);
            let pieces = split_at_local_midnight(b.start, b.end, tz);
            let deadline = b.task_id.as_deref().map(|t| deadlines.get(t).copied());
            let before_prereq = b.task_id.as_deref().map_or(false, |tid| {
                loaded
                    .input
                    .deps
                    .iter()
                    .filter(|(t, _)| t == tid)
                    .any(|(_, pr)| task_blocks.iter().any(|(bt, _, be)| bt == pr && *be > b.start))
            });
            let reason = if b.start < now {
                Some("Already in the past")
            } else if iv::any_overlap(span, &hard) {
                Some("Its time slot is now busy")
            } else if iv::any_overlap(span, &occupied) {
                Some("Overlaps another block")
            } else if !iv::contained(span, &windows) {
                Some("Outside your current study windows")
            } else if matches!(deadline, Some(None)) {
                Some("Its task no longer needs scheduled time")
            } else if matches!(deadline, Some(Some(Some(dl))) if b.end > dl) {
                Some("Would end after its task's deadline")
            } else if before_prereq {
                Some("Would start before its prerequisite is finished")
            } else if pieces.iter().any(|(d, s0, e0)| day_used.get(d).copied().unwrap_or(0) + (e0 - s0) > cap_ms) {
                Some("Would exceed your daily study limit")
            } else {
                None
            };
            match reason {
                None => {
                    tx.execute("UPDATE schedule_block SET state = 'planned', updated_at = ?2 WHERE id = ?1", params![b.id, now])?;
                    occupied = iv::union(&occupied, &[span]);
                    for (d, s0, e0) in &pieces {
                        *day_used.entry(*d).or_default() += e0 - s0;
                    }
                    if let Some(t) = &b.task_id {
                        task_blocks.push((t.clone(), b.start, b.end));
                    }
                    restored += 1;
                }
                Some(r) => {
                    let (code, color) = b.course_id.as_ref().and_then(|c| loaded.course_meta.get(c)).cloned().unwrap_or_default();
                    not_restored.push(DiffEntry {
                        kind: "removed".into(),
                        task_id: b.task_id.clone(),
                        title: b.title.clone(),
                        course_code: code,
                        course_color: color,
                        old_start: Some(b.start),
                        old_end: Some(b.end),
                        new_start: None,
                        new_end: None,
                        reason: r.into(),
                    });
                }
            }
        }
        tx.execute("UPDATE plan_version SET status = 'undone' WHERE id = ?1", [plan_id])?;
        // The schedule changed: any preview made before the undo is now stale (M5).
        let new_rev = planning_revision::bump(tx, "a plan was undone")?;
        if let Some(p) = parent {
            tx.execute("UPDATE plan_version SET status = 'applied' WHERE id = ?1 AND status = 'superseded'", [&p])?;
            // Only a fully restored plan is current; otherwise the planner shows it out of date.
            if not_restored.is_empty() {
                tx.execute("UPDATE plan_version SET input_revision = ?2 WHERE id = ?1", params![p, new_rev])?;
            }
        }
        Ok(UndoReport { restored, not_restored })
    })
}

pub fn status(db: &Db, now: i64) -> AppResult<PlannerStatus> {
    db.with(|c| {
        let current = planning_revision::current(c)?;
        let applied = latest_applied(c)?;
        let pending: Option<String> = c.query_row("SELECT id FROM plan_version WHERE status = 'preview' ORDER BY generated_at DESC LIMIT 1", [], |r| r.get(0)).optional()?;
        let (_, prefs) = prefs(c)?;
        let eligible: i64 = c.query_row(
            "SELECT count(*) FROM study_task t JOIN course co ON co.id = t.course_id WHERE t.archived_at IS NULL AND co.archived_at IS NULL
               AND t.remaining_s > 0 AND t.status IN ('backlog','ready','scheduled','partial','in_progress')",
            [],
            |r| r.get(0),
        )?;
        let missed: i64 = c.query_row("SELECT count(*) FROM schedule_block WHERE state = 'planned' AND end_at <= ?1", [now], |r| r.get(0))?;
        let out_of_date = match &applied {
            Some((_, rev, _, _)) => current > *rev || missed > 0,
            None => eligible > 0,
        };
        let pending_revision_items = crate::services::revision_tasks::pending_count(c, now)?;
        let suggestion_count = crate::services::study_suggestions::count_all(c, now)?;
        let out_of_date = out_of_date || (applied.is_some() && pending_revision_items > 0);
        let reason = if !out_of_date {
            None
        } else if applied.is_none() {
            Some("No plan yet".to_string())
        } else if missed > 0 && applied.as_ref().map(|a| current == a.1).unwrap_or(false) {
            Some("Some planned sessions were missed".to_string())
        } else if applied.as_ref().map(|a| current == a.1).unwrap_or(false) && pending_revision_items > 0 {
            Some(format!("{pending_revision_items} revision item{} came due", if pending_revision_items == 1 { "" } else { "s" }))
        } else {
            planning_revision::last_reason(c)?
        };
        Ok(PlannerStatus {
            current_revision: current,
            applied_plan_id: applied.as_ref().map(|a| a.0.clone()),
            applied_revision: applied.as_ref().map(|a| a.1),
            applied_at: applied.as_ref().map(|a| a.2),
            out_of_date,
            reason,
            pending_preview_id: pending,
            auto_replan: prefs.schedule.auto_replan,
            eligible_tasks: eligible,
            missed_blocks: missed,
            pending_revision_items,
            suggestion_count,
            applied_diagnostics: applied.and_then(|a| serde_json::from_str(&a.3).ok()),
        })
    })
}

/// With `autoReplan` on: preview + apply when out of date (future unlocked internal blocks only).
pub fn auto_replan(db: &Db, clock: &dyn Clock) -> AppResult<Option<PlanPreview>> {
    let st = status(db, clock.now_ms())?;
    if !st.auto_replan || !st.out_of_date || st.applied_plan_id.is_none() {
        return Ok(None);
    }
    let p = preview(db, clock, "automatic")?;
    Ok(Some(apply(db, clock, &p.plan_id)?))
}

// ---------------------------------------------------------------------------
// Calendar view
// ---------------------------------------------------------------------------

pub fn view(db: &Db, from: i64, to: i64, now: i64) -> AppResult<PlannerView> {
    if to <= from || to - from > 62 * MS_PER_DAY {
        return Err(AppError::invalid("Choose a range of at most two months."));
    }
    db.with(|c| {
        let (tz_name, _) = prefs(c)?;
        let tz = parse_tz(&tz_name)?;
        let (rules, exceptions) = load_rules(c)?;
        let ex = availability::expand(&rules, &exceptions, tz, from, to);
        let busy_rows = load_events(c, from, to, tz)?;
        let busy_ivs: Vec<(String, Iv)> = busy_rows.iter().map(|(b, _, _)| (b.label.clone(), (b.start, b.end))).collect();
        let protected_ivs: Vec<(String, Iv)> = ex.protected_labeled.iter().map(|l| (if l.label.is_empty() { l.kind.replace('_', " ") } else { l.label.clone() }, (l.start, l.end))).collect();
        let mut st = c.prepare(
            "SELECT b.id, b.task_id, b.course_id, co.code, co.color, b.title, b.start_at, b.end_at, b.locked, b.state, b.origin,
                    t.completion_criteria, t.estimate_s, t.remaining_s
             FROM schedule_block b LEFT JOIN course co ON co.id = b.course_id LEFT JOIN study_task t ON t.id = b.task_id
             WHERE b.state IN ('planned','in_progress','completed','skipped','missed') AND b.end_at > ?1 AND b.start_at < ?2
             ORDER BY b.start_at, b.id",
        )?;
        let blocks: Vec<BlockView> = st
            .query_map(params![from, to], |r| {
                Ok(BlockView {
                    id: r.get(0)?,
                    task_id: r.get(1)?,
                    course_id: r.get(2)?,
                    course_code: r.get(3)?,
                    course_color: r.get(4)?,
                    title: r.get(5)?,
                    start: r.get(6)?,
                    end: r.get(7)?,
                    locked: r.get::<_, i64>(8)? != 0,
                    state: r.get(9)?,
                    origin: r.get(10)?,
                    conflict: false,
                    conflict_with: None,
                    completion_criteria: r.get(11)?,
                    task_estimate_s: r.get(12)?,
                    task_remaining_s: r.get(13)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut blocks = blocks;
        for b in blocks.iter_mut() {
            if !matches!(b.state.as_str(), "planned" | "in_progress") || b.end <= now {
                continue;
            }
            if let Some((label, _)) = busy_ivs.iter().chain(protected_ivs.iter()).find(|(_, w)| iv::overlaps((b.start, b.end), *w)) {
                b.conflict = true;
                b.conflict_with = Some(label.clone());
            }
        }
        let busy = busy_rows
            .into_iter()
            .map(|(b, cal, all_day)| BusyView { id: b.id, label: b.label, calendar: cal, start: b.start, end: b.end, all_day })
            .collect();
        let mut deadlines = Vec::new();
        let mut st = c.prepare(
            "SELECT 'assessment', a.id, a.title, co.code, co.color, a.due_at, a.date_only FROM assessment a JOIN course co ON co.id = a.course_id
             WHERE a.archived_at IS NULL AND co.archived_at IS NULL AND a.status = 'upcoming' AND a.due_at >= ?1 AND a.due_at < ?2
             UNION ALL
             SELECT 'assignment', g.id, g.title, co.code, co.color, g.due_at, g.date_only FROM assignment g JOIN course co ON co.id = g.course_id
             WHERE g.archived_at IS NULL AND co.archived_at IS NULL AND g.status NOT IN ('completed','skipped','cancelled') AND g.due_at >= ?1 AND g.due_at < ?2
             ORDER BY 6, 2",
        )?;
        for row in st.query_map(params![from, to], |r| {
            Ok(DeadlineView { kind: r.get(0)?, id: r.get(1)?, title: r.get(2)?, course_code: r.get(3)?, course_color: r.get(4)?, due_at: r.get(5)?, date_only: r.get::<_, i64>(6)? != 0 })
        })? {
            deadlines.push(row?);
        }
        Ok(PlannerView { timezone: tz_name, blocks, busy, deadlines, windows: ex.windows, protected: ex.protected_labeled })
    })
}

// ---------------------------------------------------------------------------
// Manual block operations (always validated; conflicts are reported, never forced)
// ---------------------------------------------------------------------------

fn check_slot(c: &Connection, now: i64, start: i64, end: i64, exclude: Option<&str>) -> AppResult<()> {
    if end <= start {
        return Err(AppError::invalid("A block must end after it starts."));
    }
    if end - start > 12 * 3_600_000 {
        return Err(AppError::invalid("A block can be at most 12 hours long."));
    }
    if start < now {
        return Err(AppError::invalid("Blocks can't be placed in the past."));
    }
    let (tz_name, _) = prefs(c)?;
    let tz = parse_tz(&tz_name)?;
    let (rules, exceptions) = load_rules(c)?;
    let ex = availability::expand(&rules, &exceptions, tz, start - MS_PER_DAY, end + MS_PER_DAY);
    // Name each overlap with its local time so identical titles stay unambiguous.
    let when = |s: i64, e: i64| -> String {
        let f = |ms: i64| chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&tz);
        format!("{} {}–{}", f(s).format("%a"), f(s).format("%H:%M"), f(e).format("%H:%M"))
    };
    let mut hits: Vec<String> = Vec::new();
    for l in &ex.protected_labeled {
        if iv::overlaps((start, end), (l.start, l.end)) {
            let name = if l.label.is_empty() { l.kind.replace('_', " ") } else { l.label.clone() };
            hits.push(format!("{name} ({})", when(l.start, l.end)));
        }
    }
    for (b, _, _) in load_events(c, start - MS_PER_DAY, end + MS_PER_DAY, tz)? {
        if iv::overlaps((start, end), (b.start, b.end)) {
            hits.push(format!("{} ({})", b.label, when(b.start, b.end)));
        }
    }
    let mut st = c.prepare(
        "SELECT title, start_at, end_at FROM schedule_block WHERE state IN ('planned','in_progress','completed') AND end_at > ?1 AND start_at < ?2 AND (?3 IS NULL OR id <> ?3)",
    )?;
    for row in st.query_map(params![start, end, exclude], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))? {
        let (t, s, e) = row?;
        hits.push(format!("another block “{t}” ({})", when(s, e)));
    }
    if !hits.is_empty() {
        hits.sort();
        hits.dedup();
        return Err(AppError::conflict(format!("That time overlaps {}.", hits.join(", "))).with_details(serde_json::json!({ "overlaps": hits })));
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockCreate {
    pub task_id: Option<String>,
    pub title: Option<String>,
    pub start: i64,
    pub end: i64,
    #[serde(default)]
    pub locked: bool,
}

pub fn block_create(db: &Db, clock: &dyn Clock, i: BlockCreate) -> AppResult<String> {
    let now = clock.now_ms();
    let id = new_id();
    db.tx(|tx| {
        check_slot(tx, now, i.start, i.end, None)?;
        let (course_id, title): (Option<String>, String) = match &i.task_id {
            Some(t) => tx
                .query_row("SELECT course_id, title FROM study_task WHERE id = ?1 AND archived_at IS NULL", [t], |r| Ok((Some(r.get(0)?), r.get(1)?)))
                .optional()?
                .ok_or_else(|| AppError::not_found("Task"))?,
            None => {
                let t = i.title.clone().unwrap_or_default();
                if t.trim().is_empty() {
                    return Err(AppError::invalid("Give the block a title or choose a task."));
                }
                (None, t.trim().to_string())
            }
        };
        tx.execute(
            "INSERT INTO schedule_block(id, task_id, course_id, title, start_at, end_at, locked, state, origin, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,'planned','manual',?8,?8)",
            params![id, i.task_id, course_id, title, i.start, i.end, i.locked, now],
        )?;
        planning_revision::bump(tx, "a study block was added by hand")?;
        Ok(())
    })?;
    Ok(id)
}

fn block_state(c: &Connection, id: &str) -> AppResult<(String, i64, i64, Option<String>)> {
    c.query_row("SELECT state, start_at, end_at, task_id FROM schedule_block WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?
        .ok_or_else(|| AppError::not_found("Block"))
}

/// Move/resize a future planned block. It becomes a manual (frozen) block.
pub fn block_move(db: &Db, clock: &dyn Clock, id: &str, start: i64, end: i64) -> AppResult<()> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let (state, s0, _, _) = block_state(tx, id)?;
        if state != "planned" || s0 < now {
            return Err(AppError::invalid("Only upcoming planned blocks can be moved."));
        }
        check_slot(tx, now, start, end, Some(id))?;
        tx.execute("UPDATE schedule_block SET start_at = ?2, end_at = ?3, origin = 'manual', updated_at = ?4 WHERE id = ?1", params![id, start, end, now])?;
        planning_revision::bump(tx, "a study block was moved by hand")?;
        Ok(())
    })
}

pub fn block_set_locked(db: &Db, clock: &dyn Clock, id: &str, locked: bool) -> AppResult<()> {
    db.tx(|tx| {
        let (state, _, _, _) = block_state(tx, id)?;
        if !matches!(state.as_str(), "planned" | "in_progress") {
            return Err(AppError::invalid("Only planned blocks can be locked."));
        }
        tx.execute("UPDATE schedule_block SET locked = ?2, updated_at = ?3 WHERE id = ?1", params![id, locked, clock.now_ms()])?;
        planning_revision::bump(tx, if locked { "a block was locked" } else { "a block was unlocked" })?;
        Ok(())
    })
}

pub fn block_skip(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    db.tx(|tx| {
        let (state, _, _, _) = block_state(tx, id)?;
        if !matches!(state.as_str(), "planned" | "missed") {
            return Err(AppError::invalid("Only planned or missed blocks can be skipped."));
        }
        tx.execute("UPDATE schedule_block SET state = 'skipped', locked = 0, updated_at = ?2 WHERE id = ?1", params![id, clock.now_ms()])?;
        planning_revision::bump(tx, "a planned session was skipped")?;
        Ok(())
    })
}

/// Mark a block done: the user asserts the work happened. Reduces the task's
/// remaining estimate by the block length; never completes the task itself.
pub fn block_complete(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let (state, s, e, task) = block_state(tx, id)?;
        if !matches!(state.as_str(), "planned" | "in_progress" | "missed") {
            return Err(AppError::invalid("This block can't be marked done."));
        }
        if s > now {
            return Err(AppError::invalid("A block can only be marked done once it has started."));
        }
        tx.execute("UPDATE schedule_block SET state = 'completed', updated_at = ?2 WHERE id = ?1", params![id, now])?;
        if let Some(t) = task {
            tx.execute(
                "UPDATE study_task SET remaining_s = max(0, remaining_s - ?2), status = CASE WHEN status IN ('backlog','ready','scheduled') THEN 'partial' ELSE status END,
                        updated_at = ?3 WHERE id = ?1",
                params![t, (e.min(now) - s).max(0) / 1000, now],
            )?;
        }
        planning_revision::bump(tx, "a planned session was completed")?;
        Ok(())
    })
}

pub fn block_delete(db: &Db, clock: &dyn Clock, id: &str) -> AppResult<()> {
    let now = clock.now_ms();
    db.tx(|tx| {
        let (state, s, _, _) = block_state(tx, id)?;
        if state != "planned" || s < now {
            return Err(AppError::invalid("Only upcoming planned blocks can be removed."));
        }
        tx.execute("UPDATE schedule_block SET state = 'cancelled', updated_at = ?2 WHERE id = ?1", params![id, now])?;
        planning_revision::bump(tx, "a study block was removed")?;
        Ok(())
    })
}

/// End-of-day review: missed/skipped blocks of a local date with their task's remaining work.
pub fn review(db: &Db, clock: &dyn Clock, date: &str) -> AppResult<Vec<ReviewItem>> {
    let now = clock.now_ms();
    db.tx(|tx| {
        tx.execute("UPDATE schedule_block SET state = 'missed', updated_at = ?1 WHERE state = 'planned' AND end_at <= ?1", [now])?;
        let (tz_name, _) = prefs(tx)?;
        let tz = parse_tz(&tz_name)?;
        let d = parse_date(date)?;
        let (from, to) = (local_day_start_ms(d, tz), local_day_start_ms(d + Duration::days(1), tz));
        let mut st = tx.prepare(
            "SELECT b.id, b.task_id, b.title, co.code, b.start_at, b.end_at, b.state, t.remaining_s
             FROM schedule_block b LEFT JOIN course co ON co.id = b.course_id LEFT JOIN study_task t ON t.id = b.task_id
             WHERE b.state IN ('missed','skipped') AND b.start_at >= ?1 AND b.start_at < ?2 ORDER BY b.start_at",
        )?;
        let rows = st.query_map(params![from, to], |r| {
            Ok(ReviewItem { block_id: r.get(0)?, task_id: r.get(1)?, title: r.get(2)?, course_code: r.get(3)?, start: r.get(4)?, end: r.get(5)?, state: r.get(6)?, task_remaining_s: r.get(7)? })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}

/// Confirm the end-of-day review: carry forward (keep remaining work, replan) or drop tasks.
pub fn carry_forward(db: &Db, clock: &dyn Clock, carry_task_ids: &[String], drop_task_ids: &[String]) -> AppResult<()> {
    let now = clock.now_ms();
    db.tx(|tx| {
        for t in carry_task_ids {
            tx.execute("UPDATE study_task SET status = 'ready', updated_at = ?2 WHERE id = ?1 AND status IN ('scheduled','partial','backlog')", params![t, now])?;
        }
        for t in drop_task_ids {
            tx.execute("UPDATE study_task SET status = 'skipped', updated_at = ?2 WHERE id = ?1 AND status NOT IN ('completed','cancelled')", params![t, now])?;
            tx.execute("UPDATE schedule_block SET state = 'cancelled', updated_at = ?2 WHERE task_id = ?1 AND state = 'planned' AND start_at >= ?2", params![t, now])?;
        }
        planning_revision::bump(tx, "unfinished work was carried forward")?;
        Ok(())
    })
}

// ---------------------------------------------------------------------------
// ICS export (planned/locked future blocks)
// ---------------------------------------------------------------------------

fn ics_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n").replace('\r', "")
}

fn ics_time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string()
}

pub fn export_ics(db: &Db, clock: &dyn Clock, from: i64, to: i64) -> AppResult<String> {
    let now = clock.now_ms();
    let v = view(db, from, to, now)?;
    let mut out = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//StudySpace//Planner//EN\r\nCALSCALE:GREGORIAN\r\n");
    for b in v.blocks.iter().filter(|b| matches!(b.state.as_str(), "planned" | "in_progress" | "completed")) {
        let summary = match &b.course_code {
            Some(c) => format!("{c} — {}", b.title),
            None => b.title.clone(),
        };
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!("UID:{}@studyspace.local\r\n", b.id));
        out.push_str(&format!("DTSTAMP:{}\r\n", ics_time(now)));
        out.push_str(&format!("DTSTART:{}\r\n", ics_time(b.start)));
        out.push_str(&format!("DTEND:{}\r\n", ics_time(b.end)));
        out.push_str(&format!("SUMMARY:{}\r\n", ics_escape(&summary)));
        if let Some(cc) = b.completion_criteria.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(&format!("DESCRIPTION:{}\r\n", ics_escape(cc)));
        }
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    Ok(out)
}

pub fn write_ics(path: &str, contents: &str) -> AppResult<()> {
    let p = std::path::Path::new(path);
    if !p.is_absolute() || p.extension().and_then(|e| e.to_str()).map(|e| !e.eq_ignore_ascii_case("ics")).unwrap_or(true) {
        return Err(AppError::invalid("Choose a location ending in .ics."));
    }
    std::fs::write(p, contents)?;
    Ok(())
}

// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::domain::time::MS_PER_HOUR;
    use crate::services::assessments::tests::setup;
    use crate::services::availability::{create_rule, AvailabilityRuleInput};
    use crate::services::tasks::{self, tests::input as task_input};

    const H: i64 = MS_PER_HOUR;

    /// Settings in UTC, study window 09:00–17:00 daily, clock at Monday 2026-12-07 08:00 UTC.
    fn env() -> (Db, FixedClock, String) {
        let (db, clock, course) = setup();
        db.with(|c| {
            c.execute("UPDATE settings SET timezone = 'UTC'", [])?;
            Ok(())
        })
        .unwrap();
        let d0 = local_day_start_ms(parse_date("2026-12-07").unwrap(), parse_tz("UTC").unwrap());
        clock.set(d0 + 8 * H);
        create_rule(
            &db,
            &clock,
            AvailabilityRuleInput { kind: "study_window".into(), label: None, weekdays: 127, start_minute: 9 * 60, end_minute: 17 * 60, timezone: "UTC".into(), valid_from: None, valid_until: None },
        )
        .unwrap();
        (db, clock, course)
    }

    fn d0() -> i64 {
        local_day_start_ms(parse_date("2026-12-07").unwrap(), parse_tz("UTC").unwrap())
    }

    #[test]
    fn preview_apply_is_idempotent_and_stale_previews_are_rejected() {
        let (db, clock, course) = env();
        let mut t = task_input("Ch 12 Round 3 — recall rules", vec![]);
        t.estimate_s = 3 * 3600;
        t.deadline_at = Some(d0() + 3 * 24 * H);
        tasks::save(&db, &clock, None, &course, t).unwrap();
        let p = preview(&db, &clock, "manual").unwrap();
        assert!(!p.stale);
        assert_eq!(p.diff.added_s, 3 * 3600);
        // A change after the preview makes it stale (T20).
        tasks::save(&db, &clock, None, &course, task_input("Read chapter 13", vec![])).unwrap();
        let err = apply(&db, &clock, &p.plan_id).unwrap_err();
        assert_eq!(err.code, ErrorCode::StaleRevision);
        // Fresh preview applies; applying twice returns the same result.
        let p2 = preview(&db, &clock, "manual").unwrap();
        let a1 = apply(&db, &clock, &p2.plan_id).unwrap();
        let a2 = apply(&db, &clock, &p2.plan_id).unwrap();
        assert_eq!(a1.status, "applied");
        assert_eq!(a2.status, "applied");
        let n: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM schedule_block WHERE state='planned'", [], |r| r.get(0))?)).unwrap();
        assert_eq!(n as usize, a1.proposal.len());
        assert!(!status(&db, clock.now_ms()).unwrap().out_of_date);
        // Re-preview with nothing changed preserves every block.
        let p3 = preview(&db, &clock, "manual").unwrap();
        assert_eq!(p3.diff.unchanged as usize, a1.proposal.len());
        assert_eq!(p3.diff.added + p3.diff.removed + p3.diff.moved, 0);
    }

    /// Review M5: apply A, preview B (preserving A's blocks), undo A, apply B. The undo
    /// changed the schedule, so B must be rejected as stale instead of silently losing
    /// the blocks it meant to keep.
    #[test]
    fn preview_made_before_an_undo_is_stale() {
        let (db, clock, course) = env();
        let mut t = task_input("Ch 12 Round 3 — recall rules", vec![]);
        t.estimate_s = 3 * 3600;
        t.deadline_at = Some(d0() + 3 * 24 * H);
        tasks::save(&db, &clock, None, &course, t).unwrap();
        let a = preview(&db, &clock, "manual").unwrap();
        apply(&db, &clock, &a.plan_id).unwrap();
        assert!(!status(&db, clock.now_ms()).unwrap().out_of_date, "applying must not mark its own plan out of date");
        let b = preview(&db, &clock, "manual").unwrap();
        assert!(b.diff.unchanged > 0);
        undo(&db, &clock, &a.plan_id).unwrap();
        let err = apply(&db, &clock, &b.plan_id).unwrap_err();
        assert_eq!(err.code, ErrorCode::StaleRevision);
    }

    /// Applies A (task on Monday 09–12), then a commitment forces A2 to move it.
    fn applied_twice(db: &Db, clock: &FixedClock, course: &str) -> (String, String, String) {
        let mut t = task_input("Essay research", vec![]);
        t.estimate_s = 3 * 3600;
        t.deadline_at = Some(d0() + 3 * 24 * H);
        let task = tasks::save(db, clock, None, course, t).unwrap();
        let a = preview(db, clock, "manual").unwrap();
        apply(db, clock, &a.plan_id).unwrap();
        let first: i64 = db.with(|c| Ok(c.query_row("SELECT min(start_at) FROM schedule_block WHERE state = 'planned'", [], |r| r.get(0))?)).unwrap();
        assert_eq!(first, d0() + 9 * H);
        let rule = create_rule(
            db,
            clock,
            AvailabilityRuleInput { kind: "other_busy".into(), label: None, weekdays: 1, start_minute: 9 * 60, end_minute: 12 * 60, timezone: "UTC".into(), valid_from: None, valid_until: None },
        )
        .unwrap();
        let a2 = preview(db, clock, "manual").unwrap();
        apply(db, clock, &a2.plan_id).unwrap();
        crate::services::availability::delete_rule(db, clock, &rule).unwrap();
        (task.id, a2.plan_id, rule)
    }

    /// Review L2: undo must not restore a block that now ends after its task's deadline.
    #[test]
    fn undo_does_not_restore_blocks_past_a_new_deadline() {
        let (db, clock, course) = env();
        let (task_id, a2, _) = applied_twice(&db, &clock, &course);
        let mut t = task_input("Essay research", vec![]);
        t.estimate_s = 3 * 3600;
        t.deadline_at = Some(d0() + 10 * H + 30 * 60_000); // Monday 10:30, before the old 09–12 block ends
        tasks::save(&db, &clock, Some(&task_id), &course, t).unwrap();
        let rep = undo(&db, &clock, &a2).unwrap();
        assert_eq!(rep.restored, 0);
        assert!(rep.not_restored.iter().any(|e| e.reason.contains("deadline")), "{:?}", rep.not_restored);
        let at_nine: i64 = db
            .with(|c| Ok(c.query_row("SELECT count(*) FROM schedule_block WHERE state = 'planned' AND start_at = ?1", [d0() + 9 * H], |r| r.get(0))?))
            .unwrap();
        assert_eq!(at_nine, 0);
    }

    /// Review L2: undo must not restore a block that would exceed the daily study limit.
    #[test]
    fn undo_respects_the_daily_study_limit() {
        let (db, clock, course) = env();
        let (_, a2, _) = applied_twice(&db, &clock, &course);
        let mut prefs = crate::services::settings::get(&db).unwrap().preferences;
        prefs.schedule.max_study_minutes_per_day = 60;
        crate::services::settings::update(
            &db,
            &clock,
            crate::services::settings::SettingsPatch { profile_name: None, timezone: None, theme: None, week_start: None, landing_page: None, preferences: Some(prefs) },
        )
        .unwrap();
        let rep = undo(&db, &clock, &a2).unwrap();
        assert!(rep.not_restored.iter().any(|e| e.reason.contains("daily")), "{:?}", rep.not_restored);
    }

    #[test]
    fn identical_reallocation_of_dependent_tasks_is_not_reported_as_moved() {
        let (db, clock, course) = env();
        let mut a = task_input("Research three cases", vec![]);
        a.estimate_s = 2 * 3600;
        let a = tasks::save(&db, &clock, None, &course, a).unwrap();
        let mut b = task_input("First draft", vec![a.id.clone()]);
        b.estimate_s = 3 * 3600;
        tasks::save(&db, &clock, None, &course, b).unwrap();
        let p = preview(&db, &clock, "manual").unwrap();
        apply(&db, &clock, &p.plan_id).unwrap();
        let p2 = preview(&db, &clock, "manual").unwrap();
        assert_eq!(p2.diff.added + p2.diff.removed + p2.diff.moved, 0, "{:?}", p2.diff.entries);
        let a2 = apply(&db, &clock, &p2.plan_id).unwrap();
        let superseded: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM schedule_block WHERE state='superseded'", [], |r| r.get(0))?)).unwrap();
        assert_eq!(superseded, 0);
        assert_eq!(a2.diff.unchanged as usize, a2.proposal.len());
    }

    #[test]
    fn meeting_moves_block_and_locked_block_becomes_conflict() {
        let (db, clock, course) = env();
        let mut t = task_input("Essay outline", vec![]);
        t.estimate_s = 90 * 60;
        let task = tasks::save(&db, &clock, None, &course, t).unwrap();
        let p = preview(&db, &clock, "manual").unwrap();
        apply(&db, &clock, &p.plan_id).unwrap();
        let (bs, be): (i64, i64) = db.with(|c| Ok(c.query_row("SELECT start_at, end_at FROM schedule_block WHERE state='planned'", [], |r| Ok((r.get(0)?, r.get(1)?)))?)).unwrap();
        // Simulate a synced Google meeting over the block.
        db.with(|c| {
            c.execute("INSERT INTO calendar_account(id, provider, vault_ref, connected_at, updated_at) VALUES ('acc','google','v',0,0)", [])?;
            c.execute("INSERT INTO calendar(id, account_id, remote_id, summary, selected, updated_at) VALUES ('cal','acc','primary','Work',1,0)", [])?;
            c.execute(
                "INSERT INTO calendar_event(account_id, calendar_id, event_id, status, transparency, start_at, end_at, summary) VALUES ('acc','cal','ev1','confirmed','opaque',?1,?2,'Meeting')",
                params![bs, be],
            )?;
            Ok(())
        })
        .unwrap();
        let p2 = preview(&db, &clock, "calendar").unwrap();
        assert_eq!(p2.diff.moved, 1);
        assert!(p2.proposal.iter().all(|b| !iv::overlaps((b.start, b.end), (bs, be))));
        let v = view(&db, d0(), d0() + 2 * 24 * H, clock.now_ms()).unwrap();
        assert!(v.blocks.iter().any(|b| b.conflict));
        assert_eq!(v.busy[0].label, "Meeting");
        // Locked block: no movement, explicit conflict.
        let bid: String = db.with(|c| Ok(c.query_row("SELECT id FROM schedule_block WHERE state='planned'", [], |r| r.get(0))?)).unwrap();
        block_set_locked(&db, &clock, &bid, true).unwrap();
        let p3 = preview(&db, &clock, "calendar").unwrap();
        assert!(p3.proposal.is_empty());
        assert_eq!(p3.diagnostics.conflicts.len(), 1);
        let _ = task;
    }

    #[test]
    fn completed_blocks_are_never_rewritten_and_undo_restores_valid_blocks() {
        let (db, clock, course) = env();
        let mut t = task_input("Practice problems", vec![]);
        t.estimate_s = 6 * 3600;
        tasks::save(&db, &clock, None, &course, t).unwrap();
        let p = preview(&db, &clock, "manual").unwrap();
        apply(&db, &clock, &p.plan_id).unwrap();
        // First block (09:00–11:00) is done at 11:30.
        clock.set(d0() + 11 * H + 30 * 60_000);
        let first: String = db.with(|c| Ok(c.query_row("SELECT id FROM schedule_block WHERE state='planned' ORDER BY start_at LIMIT 1", [], |r| r.get(0))?)).unwrap();
        block_complete(&db, &clock, &first).unwrap();
        let p2 = preview(&db, &clock, "manual").unwrap();
        let a2 = apply(&db, &clock, &p2.plan_id).unwrap();
        let state: String = db.with(|c| Ok(c.query_row("SELECT state FROM schedule_block WHERE id = ?1", [&first], |r| r.get(0))?)).unwrap();
        assert_eq!(state, "completed");
        assert!(a2.proposal.iter().all(|b| b.start >= clock.now_ms()));
        // Undo the second plan: completed block still untouched.
        let rep = undo(&db, &clock, &a2.plan_id).unwrap();
        assert!(rep.not_restored.iter().all(|e| !e.reason.is_empty()));
        let state: String = db.with(|c| Ok(c.query_row("SELECT state FROM schedule_block WHERE id = ?1", [&first], |r| r.get(0))?)).unwrap();
        assert_eq!(state, "completed");
    }

    #[test]
    fn manual_move_into_busy_time_is_a_conflict() {
        let (db, clock, course) = env();
        create_rule(
            &db,
            &clock,
            AvailabilityRuleInput { kind: "class".into(), label: Some("Lecture".into()), weekdays: 127, start_minute: 13 * 60, end_minute: 14 * 60, timezone: "UTC".into(), valid_from: None, valid_until: None },
        )
        .unwrap();
        let t = tasks::save(&db, &clock, None, &course, task_input("Flashcards", vec![])).unwrap();
        let id = block_create(&db, &clock, BlockCreate { task_id: Some(t.id), title: None, start: d0() + 9 * H, end: d0() + 10 * H, locked: false }).unwrap();
        let err = block_move(&db, &clock, &id, d0() + 13 * H, d0() + 14 * H).unwrap_err();
        assert_eq!(err.code, ErrorCode::Conflict);
        assert!(err.message.contains("Lecture"));
        // Can't create blocks in the past.
        assert!(block_create(&db, &clock, BlockCreate { task_id: None, title: Some("x".into()), start: d0(), end: d0() + H, locked: false }).is_err());
    }

    #[test]
    fn calendar_event_normalization() {
        let tz = parse_tz("UTC").unwrap();
        let base = |id: &str| EventRow {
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
        };
        let mut transparent = base("t");
        transparent.transparency = "transparent".into();
        let mut declined = base("d");
        declined.self_response = Some("declined".into());
        let mut cancelled = base("c");
        cancelled.status = "cancelled".into();
        let mut tentative = base("tn");
        tentative.status = "tentative".into();
        tentative.tentative_busy = false;
        let mut allday = base("ad");
        allday.all_day = true;
        allday.start_date = Some("2026-12-07".into());
        allday.end_date = Some("2026-12-08".into());
        let mut allday_busy = allday.clone();
        allday_busy.event_id = "adb".into();
        allday_busy.all_day_busy = true;
        let mut private = base("p");
        private.privacy_generic = true;
        let out = busy_from_events(&[base("ok"), transparent, declined, cancelled, tentative, allday, allday_busy, private], tz);
        let ids: Vec<&str> = out.iter().map(|(b, _, _)| b.id.as_str()).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids.contains(&"ok") && ids.contains(&"adb") && ids.contains(&"p"));
        let adb = out.iter().find(|(b, _, _)| b.id == "adb").unwrap();
        assert_eq!(adb.0.end - adb.0.start, 24 * H); // exclusive end date
        assert_eq!(out.iter().find(|(b, _, _)| b.id == "p").unwrap().0.label, "Busy");
    }

    #[test]
    fn ics_export_escapes_text() {
        let (db, clock, course) = env();
        let t = tasks::save(&db, &clock, None, &course, task_input("Cases; offers, and acceptance", vec![])).unwrap();
        block_create(&db, &clock, BlockCreate { task_id: Some(t.id), title: None, start: d0() + 9 * H, end: d0() + 10 * H, locked: true }).unwrap();
        let ics = export_ics(&db, &clock, d0(), d0() + 24 * H).unwrap();
        assert!(ics.contains("SUMMARY:FIN301 — Cases\\; offers\\, and acceptance"));
        assert!(ics.contains("DTSTART:20261207T090000Z"));
        assert!(write_ics("relative.ics", &ics).is_err());
    }
}
