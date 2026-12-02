# Phase 2 — Timer, session log, tray controls, time analytics

**Date:** 2026-12-01 · **Branch:** `worktree-agent-a3960954a6847690f` · **Spec:** §12, §13 (time parts), §18 Phase 2 · **Design:** §6.12, §9.5

## Scope delivered

| Area | Status | Notes |
|---|---|---|
| Timestamp-based state machine (`running ⇄ paused → stopped_pending_save → saved/discarded`) | Implemented + unit-tested + exercised in the built app | One SQLite transaction per transition; display derived from persisted timestamps. |
| Single active timer (T13) | Implemented + tested | `active_slot` UNIQUE; 4-thread race test → exactly one session. |
| Idempotent start/pause/resume/stop/save/discard/manual entry | Implemented + tested | `request_journal`; retried request ids return the original result. |
| Attribution (course/chapter/topic/assignment/task/planned block/activity/notes/goal) | Implemented + tested | Course inferred from the most specific link; cross-course links rejected; only explicit timer edits change attribution. |
| Uncertain time: startup recovery, sleep/suspend detection, backwards clock jump | Implemented + tested; recovery exercised in the built app (simulated crash) | Pending gaps count as excluded; Include/Exclude persists; included clock jumps add credit. |
| Manual/retroactive entries, overlap rejection, future/16 h limits | Implemented + tested | Overlaps return `conflict` with the overlapping sessions listed; the UI shows them. |
| Edits with audit trail and optimistic revision | Implemented + tested | `session_audit`; stale edits → `stale_revision`. |
| Soft delete + undo | Implemented + tested | `discarded` state, hidden from totals, restorable (overlap-checked). |
| Split sessions (allocation or time-ranged segments) | Implemented + tested (T14) | Never double-counted; the UI edits allocation splits and preserves time-ranged ones read-only. |
| Time analytics: day/week (week start)/month/semester/custom, by course/chapter/activity, uncategorized, daily series, planned vs actual | Implemented + tested (incl. midnight/DST T15) | Counting rules documented in `services/time_analytics.rs`. |
| CSV export (formula-injection escaped, UTF-8 BOM) | Implemented + tested (escaping) | Path from the native save dialog; `.csv` only; not inside the data dir. |
| Tray / menu bar controls, close-to-tray, Dock reopen | Implemented; Windows tray built and launched; **macOS menu-bar behaviour not verified (needs a real Mac)** | Template icon on macOS, app icon on Windows. |
| Live TimerPill, Timer page, inspectors, Analytics page, close/quit dialogs | Implemented + visually checked (light/dark, Windows) | Design review #2 applied (see below). |
| ⌘⇧T / Ctrl+Shift+T and macOS menu "Start or Pause Timer" | Implemented; shortcut verified on Windows | |

Not in scope / deferred: learning analytics (Phase 8 slot `src/features/analytics/LearningAnalyticsSlot.tsx`, renders nothing), timer start from planner blocks / question rounds (UI entry points belong to Phases 3/6; the backend accepts `plannedBlockId`/`taskId`).

## Counting rules (documented decisions)

- Pending uncertain time is **excluded** until the user includes it (spec §12: never add sleep automatically).
- Manual entries record "breaks" as one pause at the end of the entry (affects only day-boundary attribution).
- Allocation segments share the session's remaining time proportionally per local day (largest remainder), so per-day parts sum exactly to that day; unallocated remainder keeps the session's own attribution (it is "uncategorized" only if the session has no course).
- Planned vs actual counts schedule blocks in `planned/in_progress/completed/missed/skipped`; sessions linked via `planned_block_id` are "done from the plan"; everything else is reported separately, never subtracted.
- The running session is included in analytics up to "now" and flagged (`includesActiveSession`).

## Commands run (results)

| Command | Result |
|---|---|
| `cargo test` (src-tauri) | 53 passed, 0 failed (28 new Phase 2 tests) |
| `npx tsc --noEmit` | pass |
| `npx vitest run` | 8 passed (`src/lib/zoned.test.ts`) |
| `npx vite build` | pass |
| `npx tauri build --debug --no-bundle` | pass (Windows) |

## Bug found and fixed (affects all branches)

Production/embedded builds rendered a **blank window**: `app.security.freezePrototype: true` made a bundled dependency throw `TypeError: Cannot assign to read only property 'valueOf' of object '#<Object>'` at load. Only `tauri dev` had been exercised before. Fixed by setting `freezePrototype: false` (documented in `docs/SECURITY.md`) and adding `src/boot-error.ts`, which renders a readable startup error instead of a blank window.

## Screenshots (Windows 11, synthetic data)

`scratchpad/p2-timer-idle.png`, `p2-timer-running.png`, `p2-timer-paused.png`, `p2-timer-save.png`, `p2-recovery.png`, `p2-included.png`, `p2-edit-panel.png`, `p2-manual-panel.png`, `p2-pill-popover.png`, `p2-analytics.png`, `p2-analytics-dark.png`, `p2-timer-dark.png`, `p2-boot.png` (boot-error screen that exposed the freezePrototype bug), after fixes: `p2v2-timer-dark.png`, `p2v2-analytics-dark.png`, `p2v2-history.png`, `p2-kb-*.png`.

## Design review #2 outcome

Applied: all P1 (unallocated split remainder shown in history and edit panel; daily-chart legend incl. planned outline; window `setTheme` so native chrome follows the app theme — verified: Windows title bar turns dark; "< 1 min" for sub-minute durations, exact seconds in the edit panel), P2 1–5 and 7 (status chips for running/paused/unsaved; pill warning icon + "Timer needs review" label while a gap is pending; banner "Edit…" option; two-line history rows when narrow; split summary replaces the chapter field; "Add manually" defaults end before the running session; one hatch pattern for Uncategorized everywhere), P3 1–3, 5–7, 9, and the macOS notes (menu-bar title is H:MM and only re-rendered on change; paused state swaps to a paused template icon instead of an emoji; closing the window on macOS hides it; Cmd-Q / tray Quit with an active timer asks Cancel / Pause & Quit / Quit via `RunEvent::ExitRequested`; Windows keeps the keep-in-tray-or-quit dialog; tray status line "Running · 1:05 · FIN 301 — Ch 12").

Not applied: P2-6 (segmented react-aria date/time fields) — `react-aria` is not on the approved dependency list; native `datetime-local` kept with the zone shown. P3-4 (already uses warning colour), P3-8 (tooltip describing the edit needs audit data in the DTO — deferred). Gap banner on Overview deferred to Phase 8 (the pill warning covers off-page visibility now).

Keyboard pass (owed since review #1): Tab order sidebar → toolbar title → pill → help → banner actions → timer card; the pill popover opens with Enter, Esc closes it and focus returns to the pill (screenshots `p2-kb-1.png`, `p2-kb-esc.png`).

## Known issues / follow-ups

- macOS-only code paths (menu-bar title/icon swap, hide-on-close, Cmd-Q interception) are compiled only on macOS: **first compile check will be the macOS CI job**, and behaviour needs a real-Mac smoke test.
- The quit/close dialogs live in the app shell; if a timer is somehow active during onboarding, Cmd-Q would be intercepted without a dialog (timer start is not offered during onboarding; tray start is).
- Sleep/wake detection is verified with an injected clock and a simulated crash, not with a real laptop sleep.
- Time-ranged segments can be created via IPC but the split editor only creates allocation splits (ranged ones display read-only).
- Shared-file edits to merge: `src-tauri/src/lib.rs` (tray setup, menu routing, window events, timer commands, and `.build().run(...)` instead of `.run(...)`), `src-tauri/tauri.conf.json` (`freezePrototype`), `src/main.tsx` (boot-error import), `src/app/routes.tsx` (Timer/Analytics routes), `*/mod.rs`.
