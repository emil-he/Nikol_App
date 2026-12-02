# Phase 3 — Assessments, assignments, tasks, scheduling engine, planner

**Date:** 2026-12-01 · **Branch:** `worktree-agent-a8759ee92fa054c5c` (not merged) · **Platform tested:** Windows 11 (WebView2). macOS rendering not verified.

## Scope delivered

| Area | Status | Where |
|---|---|---|
| Interval algebra, availability expansion (DST-safe) | Implemented + unit-tested | `src-tauri/src/domain/{intervals,availability}.rs` |
| Deterministic scheduler (EDF, capacity bound, prerequisites, caps, breaks, block sizes, preferred hours, stability, validator, diagnostics) | Implemented + unit-tested | `domain/scheduler.rs` |
| Assessments (date-only cutoff, time zone, scope chapters/topics, weight/score/status, final-review task) | Implemented + tested | `services/assessments.rs` |
| Assignments + milestones | Implemented + tested | `services/assignments.rs`, migration `0003_planning.sql` |
| Study tasks + prerequisites (cycle + cross-course rejection) | Implemented + tested | `services/tasks.rs` |
| Planner: preview/diff/apply/discard/undo, stale rejection, idempotent apply, missed blocks, end-of-day review/carry-forward, manual block ops with conflict reporting, auto-replan (opt-in), ICS export | Implemented + tested (integration, in-memory SQLite) | `services/planner.rs` |
| Google busy normalization | Implemented + tested against the cache tables. **Mocked**: no live Google data until Phase 4 fills `calendar_event`. | `planner::busy_from_events` |
| Planner UI: week/day/month/agenda, drag/resize/keyboard moves, inspector, banners, preview strip, deadline strip | Implemented; visually verified on Windows (light + dark) | `src/features/planner/*` |
| Assignments page, course assessments editor, course study-tasks card | Implemented; visually verified | same |
| "Propose tasks" (AI) | **Not implemented** — empty slot `ProposeTasksSlot.tsx` for the AI phases | |
| Start timer from a block | Calls `timer_start` by name; hides itself if the command is missing. **Not verified** (Phase 2 owns the command) | `PlannerInspector.tsx` |

## Commands run (results)

- `cargo test` (src-tauri): **58 passed**, 0 failed.
- `npx vitest run`: **6 passed**.
- `npx tsc --noEmit`: clean. `npx vite build`: OK.
- `npx tauri build --debug --no-bundle`: OK. The app was run with `STUDYSPACE_DATA_DIR=<scratch>` and synthetic fixtures (seed_demo.py + a Phase 3 fixture script).

## Visual review

- Round 1 sent to the design agent: 4 P1, 11 P2, 7 P3 items.
- **Fixed:**
  - P1: settings-zone-first due text with the source zone in tertiary; "Weight 25%" labels; sticky deadline strip; toasts offset by `--inspector-w` and move errors shown inline in the inspector.
  - P2:
    - course-coloured dashed proposals, a preview strip and dimmed committed blocks
    - separate moved/removed ghosts, and diff rows that jump the grid to their block
    - container-query chip density, height-based title clamping and collapsed empty days while the inspector is open
    - deadline type icons (`Flag` / `ClipboardList`), a shared short date format in the planner, and named prerequisites
    - `shortcutLabel` for the move hint; busy chips non-interactive with Tooltip; selection styled apart from focus
    - token date picker instead of native date inputs; agenda shows today and durations
  - P3: redundant type hidden; toolbar tooltips and wording ("Generate plan" before the first plan); `Hourglass` for in-progress; `overscroll-contain`; deadline-line padding; month aria labels.
  - macOS: `select-none` and `-webkit-user-drag:none` during drags; ⌘←/⌘→, ⌘T and ⌘Z on the planner.
- **Not done:**
  - ⌃⌘1–4 view shortcuts: the global ⌘1–8 matcher doesn't distinguish Ctrl, so they would collide.
  - Hover outline linking a proposed block to its ghost.
  - App-wide date-format unification outside the planner: Timer and Analytics belong to other phases.
- **Screenshots** (scratchpad, Windows):
  - Round 1, light: `p3-planner-empty.png`, `p3-preview.png`, `p3-week-applied.png`, `p3-drag-conflict.png`, `p3-month.png`, `p3-agenda.png`, `p3-assignments.png`, `p3-assessments.png`, `p3-assessment-form.png`
  - After fixes, light: `p3b-week.png`, `p3b-preview.png`
  - After fixes, dark: `p3b-dark-preview.png`, `p3b-dark-week.png`, `p3b-dark-conflict.png`, `p3b-dark-month.png`

## Bugs found during visual testing (fixed, with tests)

- `zonedToUtc` oscillated in DST gaps; it now mirrors Rust ("first valid instant after the gap").
- Diff reported identical re-allocations of dependent tasks as "moved". The preview now treats a block identical to an existing one as preserved (test `identical_reallocation_of_dependent_tasks_is_not_reported_as_moved`).
- Conflict messages were ambiguous for identical titles; they now include the local day and time of each overlap.

## Known issues / follow-ups

- Migration numbering: this branch adds `0003_planning.sql` registered as version 3 while version 2 belongs to Phase 2. Merge both before any real user data exists. A database already at v3 would skip a later-registered v2.
- `timer_start` argument shape (`{ input: { title, courseId, taskId, plannedBlockId, activity } }`) must match Phase 2.
- Toast offset and inspector width changes touch shared `components/ui/{toast,overlay}.tsx`.
- `freezePrototype` set to `false` in `tauri.conf.json` per coordinator (embedded builds rendered blank with `true`).
- Drag-and-drop has no automated interaction tests (Playwright deferred pending approval).
- Undo restores only future blocks that are still valid; the rest are reported in a toast count. A detailed list UI isn't built yet.
- Real-Mac verification is still required: traffic lights, WebKit date/time inputs, `formatRange` availability on macOS 12, container queries (Safari 16+ — **risk on macOS 12**: older WebKit would ignore `@container` and keep the course code hidden; the layout degrades but stays readable).
