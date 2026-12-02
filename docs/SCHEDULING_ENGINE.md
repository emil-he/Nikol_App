# StudySpace — Scheduling Engine

**Status:** implemented (Phase 3, 2026-12-01) in `domain/intervals.rs`, `domain/availability.rs`, `domain/scheduler.rs` and `services/planner.rs`; unit-tested (see TEST_PLAN.md). §11 lists where the implementation refines or corrects the original design below.

The engine is a **deterministic greedy scheduler** (spec §10.3). The AI may *propose tasks*; it never produces timestamps. All weights below are **tunable defaults, not validated educational predictions**, and estimated workload is inherently uncertain — the UI says so.

## 1. Module layout

| Piece | Module | Pure? |
|---|---|---|
| Interval algebra | `domain/intervals.rs` | yes |
| Availability expansion | `domain/availability.rs` (uses `domain/time.rs`) | yes |
| Priority + ordering + allocation + validation | `domain/scheduler.rs` | yes |
| Load inputs, persist plans, diff, apply/undo | `services/planner.rs` | no (DB) |

`domain::scheduler::plan(input: &PlanInput) -> PlanResult` is a pure function: identical input ⇒ byte-identical output (T-determinism). No `HashMap` iteration order, no randomness, no wall clock (time comes from `input.now`). Collections are `Vec`s sorted by explicit keys or `BTreeMap`s.

## 2. Inputs (`PlanInput`)

| Field | Source |
|---|---|
| `now` (UTC ms), `tz` | clock, `settings.timezone` |
| `horizon_end` | `now + horizon_days` (default 28) |
| `prefs` | `SchedulePrefs`: `max_study_minutes_per_day` (360), `min_block_minutes` (30), `max_block_minutes` (120), `break_minutes` (10), `preferred_start/end_minute` (optional), `date_only_cutoff_minute` |
| `rules`, `exceptions` | `availability_rule`, `availability_exception` |
| `calendar_busy` | `calendar_event` normalized to busy intervals (see §3.4); app-owned calendar excluded |
| `blocks` | live `schedule_block`s with state and `locked` |
| `tasks` | eligible `study_task`s (status ∈ backlog, ready, scheduled, partial, in_progress; `remaining_s > 0`; course not archived) + synthetic final-review tasks (§5.3) |
| `dependencies` | `task_dependency` |
| `assessments` | weights, `due_at`, `final_review_minutes`, scope |
| `mastery` | topic statuses for K |
| `revision` | revision items linked to tasks for R |

`input_hash` = SHA-256 of the canonical JSON of `PlanInput` (sorted keys and arrays) — stored on `plan_version`.

## 3. Time model

### 3.1 Intervals
All intervals are half-open `[start, end)` in UTC ms. Operations: `normalize` (sort + merge touching/overlapping), `union`, `intersect`, `subtract`, `clip(range)`, `total_len`. Subtracting a union computed once avoids double-subtracting overlaps.

### 3.2 Expanding local rules
For each local date `d` from `local_date(now) − 1` to `local_date(horizon_end) + 1`:
- A rule applies if bit `weekday_index(d)` is set in `weekdays` and `d` is within `[valid_from, valid_until]`.
- `start = local_to_utc_ms(d, start_minute, tz_rule)`; if `end_minute > start_minute`: `end = local_to_utc_ms(d, end_minute)`; else (crosses midnight) `end = local_to_utc_ms(d+1, end_minute)`. `end_minute = 1440` ⇒ start of `d+1`.
- DST: nonexistent local times move to the first valid instant after the gap; ambiguous times use the earlier occurrence (`domain/time.rs`, tested). A DST day therefore has 23 or 25 hours of wall time; capacity uses real elapsed ms.
- Exceptions on `d`: `day_off` removes all study windows that day; `busy` adds a busy interval; `available` adds a study window.

### 3.3 Free study time

```
windows   = ∪ study_window intervals ∩ [max(now, horizon_start), horizon_end)
protected = ∪ (sleep, commute, work, class, gym, break, other_busy rules)
          ∪ busy exceptions ∪ calendar_busy ∪ frozen blocks
free      = windows − protected
```

**Frozen blocks** (never moved or modified by the engine): `completed`, `in_progress`, `skipped`, `missed`, `locked`, any block with `start_at < now`, and `origin = manual` blocks. Historical rows are never rewritten.

### 3.4 Calendar busy normalization
Timed events block if `status = confirmed` (or `tentative` and the calendar's `tentative_busy`), `transparency = opaque`, and `self_response ≠ declined`. Cancelled events and cancelled recurrence instances don't block. All-day events block the local days `[start_date, end_date)` only when the calendar's `all_day_busy` is on (default off).

### 3.5 Daily cap
For local day `d`: `cap(d) = max_study_minutes_per_day·60 − Σ duration of frozen study blocks on d` (split at local midnight). Allocation never exceeds `cap(d)`.

## 4. Capacity analysis (feasibility, before allocation)

**Usable fragments:** free intervals per local day, each truncated so the day's total ≤ `cap(d)`, keeping only fragments ≥ the global `min_block`. Capacity `C(t) = Σ usable fragment length within [now, t)`.

**Effective deadlines:** `dl(task) = min(task.deadline_at, linked assessment/assignment due_at)`; tasks without deadline use `+∞` (scheduled after deadline-bound work, within horizon). Propagate backwards in reverse topological order: `dl(p) = min(dl(p), dl(t) − remaining(t))` for each prerequisite `p` of `t`.

**Prefix check:** sort distinct finite deadlines `d1 ≤ d2 ≤ …`. For each `dk`:
```
required(dk) = Σ remaining(t) for dl(t) ≤ dk   (+ final-review reservations due ≤ dk)
shortfall(dk) = max(0, required(dk) − C(dk))
```
Every positive shortfall is reported with the affected deadline(s) — even when total capacity over the horizon is sufficient (spec §10.5 early-deadline case). This is a **capacity bound**: if `shortfall > 0`, no schedule can fit; if `0`, a placement may still fail because of block-size/prerequisite/release constraints (reported separately as *heuristic placement failure*, §7).

## 5. Priority

### 5.1 Components (each in [0, 1])

| Symbol | Meaning | Formula | Unknown input ⇒ |
|---|---|---|---|
| U | Urgency | `clamp01(remaining_t / max(C(dl_t), 60 s))` (= 1 − slack ratio); `dl = ∞` ⇒ 0 | 0 (no deadline) |
| W | Grade importance | linked assessment/assignment `weight / 100` | 0.5 |
| K | Knowledge deficit | mean over linked topics (task topic, else chapter's confirmed in-scope topics, else assessment scope) of: relearn 1.0, redo 0.75, not_tested 0.6, mastered_revisit 0.35, mastered 0.1 | 0.5 |
| L | Workload pressure | `remaining_t / max(remaining over eligible tasks)` | — |
| R | Revision overdue | revision-linked task: `min(1, max(0, now − due_at) / 72 h)`; otherwise 0 | 0 |
| S | Manual importance | `study_task.importance` | 0.5 |

```
score = 0.30·U + 0.20·W + 0.20·K + 0.15·L + 0.10·R + 0.05·S
```
Manual urgency affects only S/soft ordering — never hard constraints.

### 5.2 Ordering key (total, deterministic)
`(dl asc, slack asc, score desc, same_course_as_previous_block desc, task.id asc)` where `slack_t = C(dl_t) − remaining_t`. Comparisons on floats use fixed-point (score × 10⁶ rounded to i64).

### 5.3 Final-review reservation
For each upcoming assessment with `final_review_minutes > 0`, add a synthetic task `Final review — <assessment>` with `remaining = final_review_minutes·60`, `earliest_start = due_at − 72 h`, `dl = due_at`, splittable, K/W from the assessment. If it cannot be placed it is reported like any other unscheduled work ("final review buffer doesn't fit").

## 6. Allocation (slot-major EDF)

Earliest-deadline-first over chronological slots is optimal for preemptive single-resource scheduling with release times; we add block-size and daily-cap constraints on top, so the result is a heuristic.

```
for day d in horizon (chronological):
    fragments(d) = usable free fragments; ordered: inside preferred hours first (time order), then the rest (time order)
    for fragment f in fragments(d):
        cursor = f.start
        while cursor < f.end and cap_left(d) ≥ min_block:
            candidates = tasks with remaining > 0, earliest_start ≤ cursor,
                         all prerequisites fully allocated with last block end ≤ cursor
            pick first candidate by ordering key (§5.2) that fits:
                len = min(remaining, max_block, f.end − cursor, cap_left(d))
                fits if len ≥ max(task.min_block_s or global min_block, …)
                        OR len == remaining (finishing a small remainder)
                non-splittable task fits only if len == remaining
                block end must be ≤ dl(task)
            if none fits: break
            place [cursor, cursor+len); remaining −= len; cap_left(d) −= len
            cursor += len + break_minutes·60      // break buffer between consecutive blocks
```

**Stability:** existing future, unlocked scheduler blocks from the current plan are kept if still valid (task eligible, slot still free, deadline and prerequisites satisfied) and their minutes are deducted before allocating the rest. If the stable run leaves deadline-bound work unscheduled, the engine reruns without preservation and keeps whichever result has **fewer unscheduled deadline-bound minutes** (tie ⇒ stable result). Same-course adjacency is a tie-breaker only (§5.2).

Nothing is ever placed in the past, outside study windows, over protected/busy time, after its deadline, before its prerequisites or beyond the horizon. Sleep is never reduced to fit work.

## 7. Validation and diagnostics

`validate(plan, input)` (run on every result, and on apply) checks: no overlaps among new blocks, frozen blocks and busy time; each block ⊂ study windows; `start ≥ now`; `end ≤ dl(task)`; prerequisite blocks end before dependents start; daily caps; min/max block sizes. A violation is a bug ⇒ result rejected, never persisted.

`PlanResult.diagnostics`:

| Field | Meaning |
|---|---|
| `shortfalls[]` | `{deadline_at, label, required_s, capacity_s, shortfall_s, task_ids}` from §4 (capacity bound) |
| `unscheduled[]` | `{task_id, minutes, reason}` — `no_capacity_before_deadline`, `prerequisite_unscheduled`, `not_released_in_horizon`, `no_slot_for_unsplittable`, `fragments_below_min_block`, `beyond_horizon` |
| `heuristic_gap_s` | `Σ unscheduled deadline-bound − Σ shortfalls` when positive: "capacity exists but greedy placement failed" — explicitly **not** proof of infeasibility |
| `conflicts[]` | locked/manual blocks overlapping busy time (e.g. new meeting) — surfaced, never moved |
| `assumptions[]` | e.g. neutral defaults used for unknown weights/mastery; estimates are uncertain |
| `capacity_by_day[]` | free vs allocated vs cap |

If capacity is insufficient the UI suggests user-approved scope reduction or priority changes — never forced sleep reduction.

## 8. Plan lifecycle

| Operation | Behaviour |
|---|---|
| **Preview** | `services::planner::preview(trigger)` loads inputs, runs `plan`, computes the diff vs the live future plan, stores `plan_version(status = preview, input_revision = planning_revision, input_hash, proposal_json, diff_json, diagnostics_json)` |
| **Diff** | Per task: `added`, `removed`, `moved` (old → new times), `unchanged`; plus preserved minutes, unresolved conflicts and shortfall; each with a reason |
| **Apply** | In one transaction: if `planning_revision ≠ preview.input_revision` ⇒ `stale_revision` (recompute). If the preview is already `applied` ⇒ return the same result (idempotent). Else: snapshot future unlocked scheduler blocks into `prior_blocks_json`, mark them `superseded`, insert proposed blocks, mark preview `applied`, parent `superseded`, set task statuses to `scheduled` where applicable. Completed sessions and history untouched. |
| **Discard** | `status = discarded` |
| **Undo** | Restores `prior_blocks_json` for the **future** part only after re-validating against current constraints; blocks that would now overlap are not restored and are reported — never silently restored into a conflict. Status `undone`. |
| **Missed blocks** | On preview, `planned` blocks with `end_at < now` become `missed`; their task keeps its remaining work (timer time can *propose* progress but never marks completion). |
| **End-of-day review** | Unfinished tasks are carried forward only after user confirmation. |

## 9. Replanning triggers

Any transaction that changes planning inputs calls `planning_revision::bump(reason)`: task create/edit/complete, estimates, dependencies, deadlines/assessments/assignments, availability rules/exceptions, preference changes, course archive/restore/delete, calendar sync with a **meaningful** busy-time change, revision workload/mastery changes, missed sessions. The renderer polls/listens for the revision, **debounces 2 s**, then shows "Plan out of date — Review changes" with the preview. Default is manual approval; with `autoReplan` on, only future unlocked internal blocks are applied automatically, still recorded as a plan version.

## 10. Worked examples (acceptance, spec §10.5 / T16–T20)

| # | Setup | Expected |
|---|---|---|
| E1 | Exam in 3 days; usable capacity before it = 24 h; tasks for that exam total 32 h | `shortfall = 8 h` reported against the exam (T16); 24 h allocated; 8 h listed as unscheduled `no_capacity_before_deadline` |
| E2 | Deadline A in 2 days needs 15 h, capacity before A = 10 h; deadline B in 14 days, total capacity 40 h, total work 30 h | Prefix check flags **5 h shortfall at A** although total capacity suffices (T17) |
| E3 | Study block 17:00–18:30 (unlocked) and a new Google meeting 17:00–18:30 | Block's slot becomes busy ⇒ block not preserved; task reallocated to the next valid slot before its deadline, shown as `moved`; if none, `unscheduled` with reason |
| E4 | Same as E3 but the block is **locked** | Block untouched; `conflicts[]` entry; UI shows conflict hatch; nothing moved silently (T18) |
| E5 | A session/block completed 11:30–13:00 today; replan at 14:00 | Completed block frozen, not in diff; no history rewritten |
| E6 | Task A requires B, B requires A | Validation error (cycle) before planning; no plan persisted (T19) |
| E7 | Apply preview computed at revision 41 when revision is now 42; apply the same preview twice | First ⇒ `stale_revision`; re-preview, apply twice ⇒ second returns the same applied result (T20) |
| E8 | Run `plan` twice on identical input | Identical blocks, diagnostics and `input_hash` |
| E9 | Study window 08:00–12:00 on the DST spring-forward day in Europe/Amsterdam | Capacity counts real elapsed time; no block starts at a nonexistent local time |

## 11. Implementation notes and corrections (Phase 3)

These refine the design above; where they conflict, this section is authoritative.

| Topic | Implemented behaviour | Why |
|---|---|---|
| Final review (§5.3) | Not synthesized per plan. The assessment service maintains one real `study_task` per assessment (`task_type = final_review`, `origin = system`, release `due − 72 h`, deadline `due`), updated when the assessment changes; set to `cancelled` when the buffer is 0 or the assessment is done/removed. | `schedule_block.task_id` is a foreign key, so planned review time needs a real task; progress made on it survives edits (remaining shrinks by the estimate delta). |
| Frozen vs re-plannable blocks | Re-plannable = `planned`, unlocked, `origin = scheduler`, `start ≥ now`. Everything else that occupies time (`planned`/`in_progress`/`completed`) is frozen. Future frozen `planned`/`in_progress` blocks are **deducted from their task's remaining work**. `skipped`, `missed`, `superseded`, `cancelled` occupy nothing. | Locked/manual blocks are a commitment of time to that task, so the engine must not plan it twice. |
| Break buffers | Applied by padding frozen future blocks and every placed block by `break_minutes` on both sides before carving free time. | Single mechanism; no double subtraction (interval union). |
| Daily cap | `cap(d) = max/day − Σ frozen block time on d` (including today's completed blocks, split at local midnight). | Matches §3.5. |
| Capacity bound (§4) | `C(t)` sums **usable** fragments only: per-day free fragments `≥ min_block`, truncated to the day's cap in chronological order. Deadlines beyond the horizon are excluded from the prefix check and reported as an assumption. | Fragments shorter than a block can never hold work; counting them overstated capacity. |
| `heuristic_gap_s` (§7) | `Σ unscheduled deadline-bound − max_k shortfall(d_k)` (not the sum of shortfalls). | Prefix shortfalls are cumulative; summing them double counts. |
| Fit rule (§6) | Splittable: `len = min(remaining, max_block, fragment, cap_left, dl − cursor)`; if that would leave `0 < rest < min_block`, `len` is shortened so the rest is usable. Non-splittable tasks need one slot ≥ remaining and **may exceed `max_block`** (one sitting is the user's explicit constraint). When nothing fits at the cursor, the engine skips to the next free sub-fragment instead of abandoning the piece. | Avoids unusable remainders; non-splittable work longer than max block would otherwise be impossible by construction. |
| Preferred hours | Within each day, free time inside `[preferred_start, preferred_end)` is filled first, then the rest; prerequisite timing is still checked against real time. | §6. |
| Stability | A current block is preserved only if its task is eligible with enough remaining, it has **no eligible prerequisites**, it lies inside one local day, inside current free time, before the effective deadline, after release, and within the cap. Then a fresh run is compared (fewer unscheduled deadline-bound minutes wins; tie → stable). | Prerequisite ordering for preserved blocks would need re-validation across runs; re-allocating dependent work is simpler and still deterministic. |
| Missed blocks | `planned` blocks with `end ≤ now` become `missed` at preview time and when the end-of-day review is opened. This doesn't bump the planning revision. `status.out_of_date` is also true while unprocessed missed blocks exist. | A preview must not invalidate itself. |
| Apply | Doesn't bump the revision (blocks are outputs, not inputs). A preview with any new block that starts before `now` at apply time is rejected as `stale_revision`. Applying records `{prior, inserted}` in `prior_blocks_json` for undo. Tasks with new blocks move `backlog/ready → scheduled`. | T20, undo. |
| Manual operations | Create/move/resize require `start ≥ now`, ≤ 12 h, and no overlap with protected rules, calendar busy time or other occupying blocks; a violation returns `conflict` with the overlapping labels (the UI opens the inspector; nothing moves). Moving a scheduler block changes `origin` to `manual` (frozen). Lock/skip/complete/move bump the revision. *Mark done* reduces the task's remaining estimate by the elapsed block length and never completes the task. | Spec §10.4, §10.2. |
| Calendar busy (§3.4) | Implemented in `services::planner::busy_from_events`: skip cancelled, transparent, declined; tentative only if `tentative_busy`; all-day only if `all_day_busy` (local days `[start_date, end_date)` in the event/calendar zone); `privacy_generic` shows "Busy". Only `selected`, non-app-owned calendars of non-disconnected accounts. | Phase 4 fills `calendar_event`. |
| Validator | Runs on every result; any violation (overlap, outside windows, past, after deadline, before a prerequisite, cap exceeded) rejects the plan with an internal error. Never persisted. | §7. |
| Debounce | Renderer-side: planner status polls every 15 s; automatic replans (only with `autoReplan`) wait 2 s after the last revision change. | §9. |
| DST in the UI | `src/features/planner/zoned.ts` mirrors `domain/time.rs`: nonexistent local times resolve to the first valid instant after the gap; ambiguous ones to the earlier instant (tested). | Same answers in Rust and TypeScript. |

## 12. Adaptive inputs (Phase 8, 2026-12-02)

The feedback loop of spec §1 (graded attempts → revision queue → feasible schedule → timed work → progress → revised schedule) is closed with three mechanisms. All of them are deterministic for a given database state and `now`.

### 12.1 Revision workload → review tasks (`services/revision_tasks.rs`)

**Decision.** Open revision items become system-managed `study_task` rows (`task_type = 'review'`, `origin = 'revision'`), not virtual scheduler inputs. This means blocks always have a real `task_id`, the timer can attribute time to them, and completing them frees time exactly like any other task.

| Rule | Detail |
|---|---|
| Eligibility | `state = 'open'`, or `snoozed` with `snoozed_until <= now`; course not archived; `due_at <= horizon_end` or undated (manual flags). |
| Grouping | One task per (course, *bucket*). The bucket is the local due day of `max(due_at, now)` (overdue items join today), or `undated`. |
| Estimate | `revision::MINUTES_PER_ITEM` (10 min) × items; splittable. |
| Earliest start | Start of the due day when it is in the future (spacing is respected), else none. |
| Deadline | Due day + 3 days (`REVIEW_WINDOW_DAYS`), clamped to the course's next upcoming assessment if that falls earlier (spec §8 "clamp to assessment date"). |
| Coverage | `revision_task_item(task_id, revision_item_id, item_due_at, bucket)` (migration 0006). An item occurrence counts as covered while any non-cancelled task maps it at the same `due_at`. A completed task keeps covering it, so the item is re-tasked only after its due time changes (a retest reschedules it). |
| Shrinking | Items that are resolved, snoozed into the future, rescheduled, or whose course was archived are removed from tasks that have **not started** (`backlog/ready/scheduled` and `remaining = estimate`). An emptied task is `cancelled`. Started, partial or completed tasks are never edited. |
| When | `revision_tasks::sync` runs inside the `planner::preview` transaction, before inputs are read. `planner_status.pendingRevisionItems` counts uncovered eligible items. When a plan is applied and items come due, status reports "N revision items came due" as the out-of-date reason. |
| Never | Doing review work never resolves revision items or changes mastery. Mastery still comes only from demonstrated answers (spec §8). |

Priority inputs use the existing mapping (§5). R comes from the linked `revision_item_id`, which is the earliest item in the group. K comes from topic mastery when the group shares one topic, otherwise from the chapter, otherwise neutral.

### 12.2 Suggested study tasks for assessments (`services/study_suggestions.rs`)

These close the gap where assessments existed but nothing was schedulable. Suggestions are computed on demand and never stored. The user reviews, edits and confirms them before any `study_task` is created (spec §4, §10.2).

| Source | Suggestion | Default estimate (tunable constants) |
|---|---|---|
| In-scope chapter not marked read | `Ch N Name — read` (`reading`) | 45 min unread, 20 min in progress |
| In-scope chapter with confirmed in-scope topics that are `not_tested` / `relearn` / `redo` | `Ch N Name — active recall (k topics)`, or the next incomplete round's title if one exists (`active_recall`); depends on the same chapter's reading task when both are added | Per topic: `expected_minutes`, else 15 (not tested) / 20 (relearn) / 12 (redo); × difficulty factor 0.8 / 0.9 / 1.0 / 1.2 / 1.4 (difficulty 1…5); rounded up to 5 min |
| Final review | Not suggested: `assessments.rs` already maintains one system `final_review` task | — |
| Revision items | Not suggested: §12.1 handles them automatically | — |

- **Titles.** Specific (chapter number, name, activity or round). The course code isn't repeated in the title, because every surface already shows it as a chip or code column.
- **Scope.** `scope_all` means every chapter and confirmed topic of the course. Otherwise scope is `assessment_chapter` ∪ the chapters of `assessment_topic`.
- **Idempotency.** A suggestion is skipped while a non-cancelled task with the same course, chapter and type exists for that assessment, or with no assessment link. Confirm is atomic, checks course integrity for every link, re-checks duplicates, and is keyed by request id (`request_journal`), so a double click creates nothing twice.
- **Origin.** Confirmed suggestions use `origin = 'system'`, so archiving the assessment cancels their unfinished work. AI proposals for assignments (`provider.propose_tasks`, validated by `validate_tasks`, Demo-labelled under the mock provider) use `origin = 'ai'`.

These estimates are starting points, not predictions. The UI says so, and the user edits them before adding.

### 12.3 Mastery → K

`planner::mean_k` maps topic status to knowledge deficit: relearn 1.0, redo 0.75, not tested 0.6, mastered-revisit 0.35, mastered 0.1. It averages over the task's topic, else its chapter, else the assessment scope; with none of these, K is neutral (0.5, disclosed in assumptions). Phase 8 verified this is wired and needs no change. A mastery change bumps the planning revision ("mastery changed").

### 12.4 Completion frees time; history is preserved

- Completing a block subtracts its elapsed duration from the task's `remaining_s`. Tasks with `remaining_s = 0` are not eligible.
- A completed review task keeps covering its revision occurrence (§12.1), so it is not re-created.
- The timer can only *propose* remaining-estimate updates on stop (Phase 2). It never completes tasks.
- Completed blocks and all `plan_version` rows are retained across replans.

The integration test `services::adaptive_loop_tests::weak_topic_creates_review_work_that_is_planned_and_freed_on_completion` covers the whole loop end to end.
