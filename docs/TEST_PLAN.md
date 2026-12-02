# StudySpace — Test Plan

## 1. Strategy

| Level | Scope | Tools | Runs |
|---|---|---|---|
| Domain unit | Pure engines: time/DST, intervals, scheduler, mastery, grading arithmetic, analytics aggregation, timer math | `cargo test`, `FixedClock`, fixed inputs | Every PR (CI: Windows + macOS) |
| Service integration | Services against an **in-memory / temp-file SQLite** with real migrations; failure injection (rollback, constraint violations) | `cargo test`, `Db::open_in_memory`, `tempfile` | Every PR |
| Provider adapters | OAuth/SSE parsing, request shaping, error mapping with **mocked HTTP** (local loopback servers, canned SSE) | `cargo test`, `tokio::test` | Every PR |
| Frontend unit/component | Formatting, IPC client error normalization, components (status chips, meters, forms), accessibility roles | Vitest, React Testing Library, jsdom | Every PR (CI: Ubuntu) |
| Browser UI | Key flows against a mocked IPC layer | Playwright — **deferred pending owner approval of the browser download** | — |
| Native smoke | Launch, onboarding, course CRUD, timer, restart persistence | Manual on Windows (screenshots via `scripts/screenshot-window.ps1`) and **real Mac** | Each phase / release |
| Build | `tauri build` Windows (NSIS) + macOS universal | GitHub Actions | Every push to `main` |
| Live integrations | Real ChatGPT sign-in/inference, real Google sync | Opt-in examples (`cargo run --example siwc_poc`), owner credentials only, never in PR jobs | Manually, with owner consent |

Principles: deterministic clocks and seeds; synthetic fixtures only (`fixtures/`); temp databases; never fabricate results — the ledger records what was actually run.

## 2. Existing automated tests (2026-12-01, all passing — `cargo test`: 25 passed)

| Module | Test |
|---|---|
| `domain::time` | `date_only_end_of_day_is_next_midnight`, `dst_day_has_23_hours`, `fall_back_overlap_uses_earlier_instant`, `split_across_midnight_preserves_total`, `spring_forward_gap_moves_to_first_valid_instant` |
| `persistence::db` | `failed_transaction_rolls_back`, `migrates_fresh_database_to_latest`, `refuses_newer_schema`, `reopening_is_idempotent_and_backs_up_only_when_migrating`, `single_active_session_enforced_by_schema` |
| `platform::files` | `rejects_traversal` |
| `providers::chatgpt::api` | `request_body_honours_preview_constraints`, `sse_stream_requires_completed_event`, `usage_limit_maps_to_quota_without_retry` |
| `providers::chatgpt::oauth` | `first_sign_in_uses_dynamic_registration_parameters`, `loopback_rejects_state_mismatch_and_accepts_valid_callback`, `pkce_challenge_is_s256_of_verifier`, `token_debug_never_prints_secrets` |
| `services::availability` | `rule_validation_and_revision_bump` |
| `services::courses` | `archive_and_restore_preserve_records`, `coverage_counts_only_confirmed_in_scope_topics`, `permanent_delete_requires_code_and_keeps_sessions_uncategorized`, `same_chapter_label_in_two_courses_stays_distinct` |
| `services::settings` | `ensure_creates_row_with_valid_timezone_and_defaults`, `update_validates_preferences` |

Frontend: `npm run typecheck` and `vite build` pass; **no Vitest tests exist yet**.

Live: SIWC proof of concept run once, 2026-12-01 — verified (see [AI_INTEGRATION.md](AI_INTEGRATION.md)).

## 3. Acceptance matrix (spec §19)

| ID | Scenario | Planned test (location · type) | Status |
|---|---|---|---|
| T01 | Two courses both "Chapter 12" | `services::courses` (ids/scoping) ✔; retrieval + analytics isolation in `services::documents`, `services::analytics` · integration | Partial (course/chapter isolation passing) |
| T02 | Duplicate PDF / new version | `services::documents` · integration with fixture PDFs | Planned |
| T03 | Scan, corrupted, malicious upload | `services::documents` + PDF.js extraction tests · integration | Planned |
| T04 | Strict slides vs contradictory notes | `services::ai_context` + MockProvider · integration | Planned |
| T05 | Invalid AI score / fabricated chunk id | `domain::grading` validators · unit | Planned |
| T06 | AI quota, expired login, offline | `providers::chatgpt` error mapping ✔ (unit); app status + no fallback · integration | Partial |
| T07 | Hint then correct answer ⇒ assisted | `services::practice` · integration | Planned |
| T08 | 3/5 then independent 5/5 | `domain::mastery` · unit | Planned |
| T09 | Bookmark mastered question | `services::revision` (partial unique index) · integration | Planned |
| T10 | Double-click add cheat entry | `services::cheatsheets` (`request_id` unique) · integration | Planned |
| T11 | Close mid-round ⇒ resume exact question + draft | `services::practice` (`question_state`, round cursor) · integration | Planned |
| T12 | Timer pause/restart/clock jump/sleep | `domain::timer`, `services::timer` with `FixedClock` · unit/integration | Planned (schema ready) |
| T13 | Two windows start timer | Schema `UNIQUE(active_slot)` ✔; service-level double start · integration | Partial |
| T14 | Split 180 min → 60/120 | `services::timer` segments + `domain::analytics` · unit | Planned |
| T15 | Study across midnight/DST | `domain::time::split_at_local_midnight` ✔ + analytics aggregation | Partial |
| T16 | 24 h capacity vs 32 h work ⇒ ≥ 8 h shortfall | `domain::scheduler` (E1) · unit | Planned |
| T17 | Early deadline overloaded | `domain::scheduler` (E2) · unit | Planned |
| T18 | Locked block vs new meeting | `domain::scheduler` (E4) · unit | Planned |
| T19 | Dependency cycle | `domain::scheduler` (E6) · unit | Planned |
| T20 | Stale / double apply | `services::planner` (E7) · integration | Planned |
| T21 | Google recurrence exception/deletion/transparent | `services::calendar_sync` busy normalization · unit with fixtures | Planned |
| T22 | Paginated sync failure / 410 | `services::calendar_sync` with mocked HTTP · integration | Planned |
| T23 | Disconnect Google | `services::calendar_sync` · integration | Planned |
| T24 | Backup → restore on another machine | `services::backup` temp dirs · integration | Planned |
| T25 | Windows + macOS builds | CI `build` job | Workflow added, **not yet run** |
| T26 | Keyboard + screen reader | Component tests (roles/labels) + manual VoiceOver/Narrator pass | Planned |
| T27 | Prompt injection in document | `services::ai_context` + validators with injected fixture | Planned |
| T28 | Termination during migration/write | `persistence::db` rollback ✔ (`failed_transaction_rolls_back`); kill-during-migration fixture | Partial |

Additional spec acceptance checks: assessment scope 4 of 12 chapters (§4); editing a due date triggers a plan preview (§4); timer 11:30–13:45 with 15 min pause = 120 min, repeated stop/save ⇒ one record, pause survives restart (§12); planner determinism (§10.5, E8).

## 4. Phase acceptance (spec §18)

| Phase | Exit criteria |
|---|---|
| 0 | Real proof or explicit blocker per integration; app shell builds on both runners; no unauthorized costs |
| 1 | Two courses survive restart; migrations and archive tested |
| 2 | Timer pause/restart/recovery and exact totals tested |
| 3 | Deterministic conflict-free scheduling and shortfall tests pass |
| 4 | Real consent/sync if credentials available; new meeting ⇒ correct preview; offline and 410 tested |
| 5 | Strict-source Q/A references validated; live inference proven or blocked |
| 6 | Resume exact cursor; original vs assisted/independent grades distinct |
| 7 | Every question supports flag + cheat-sheet; manual flags survive mastery; dedupe/export tested |
| 8 | Weak topics create revision workload; completion frees time; plan history preserved |
| 9 | Windows installer + macOS artifact; real-Mac smoke test; signing status documented |

## 5. Definition of done (per feature)

UI (all states: empty, loading, error, offline) · persistence · server-side validation · tests (unit + relevant acceptance) · docs updated · builds actually run where available · live vs mock status recorded · known failures disclosed · design-review checklist (DESIGN_SYSTEM §10) passed in light and dark.

## 6. Phase 2 tests (timer, sessions, time analytics)

| Spec item | Test | Location |
|---|---|---|
| 11:30–13:45 with 15 min pause = 120 min | `spec_example_1130_to_1345_with_15_min_pause_is_120_min`, `full_cycle_with_pause_matches_spec_example` | `domain/timer.rs`, `services/timer.rs` |
| 180 min split 60/120 stays 180 globally; per-chapter totals exact (T14) | `split_180_into_60_and_120_keeps_global_180`, `split_session_counts_once_and_per_chapter_totals_are_exact` | `services/timer.rs`, `services/time_analytics.rs` |
| Crash recovery prompts about uncertain gap (T12) | `crash_recovery_records_pending_gap_and_excludes_it`, `suspend_and_backward_clock_jump_detection`, `pending_and_excluded_gaps_are_not_counted_included_are` | `services/timer.rs`, `domain/timer.rs` |
| Pause persists after restart | `pause_survives_reopening_the_database` | `services/timer.rs` |
| Repeated stop/save → one record | `repeated_stop_and_save_yield_one_record` | `services/timer.rs` |
| Two starts → one active timer (T13) | `concurrent_starts_produce_one_active_session` (4 threads) | `services/timer.rs` |
| Midnight / DST reporting (T15) | `midnight_split_sums_to_total`, `dst_night_session_counts_real_elapsed_time`, `session_across_midnight_and_dst_reports_local_days` | `domain/timer.rs`, `services/time_analytics.rs` |
| No cross-course contamination (T01, time part) | `two_courses_same_chapter_label_do_not_mix`, `attribution_switching_requires_explicit_edit_and_validates_course` | `services/time_analytics.rs`, `services/timer.rs` |
| Overlap / future / audit rules | `manual_entries_reject_overlap_and_future_times`, `edits_are_audited_and_revision_checked`, `validation_rejects_bad_shapes` | `services/timer.rs`, `domain/timer.rs` |
| Planned vs actual, week start, CSV injection | `planned_vs_actual_reports_unlinked_separately`, `week_respects_week_start_setting`, `csv_escapes_formulas` | `services/time_analytics.rs` |
| Frontend derivation | `src/lib/zoned.test.ts` (zone round-trip incl. DST gap/overlap, live seconds only while running, formatting, percent rounding, anchor shifting) | Vitest |

Not automated: tray/menu-bar behaviour, close-to-tray dialog, sleep/wake on real hardware (manual checks; macOS menu bar requires a real Mac).
