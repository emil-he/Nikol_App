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
| T10 | Double-click add cheat entry | `services::cheatsheets::double_click_save_is_idempotent_and_duplicates_are_reported` + frontend form keeps one request id | ✔ Automated |
| T11 | Close mid-round ⇒ resume exact question + draft | `services::practice` (`question_state`, round cursor) · integration | Planned |
| T12 | Timer pause/restart/clock jump/sleep | `domain::timer`, `services::timer` with `FixedClock` · unit/integration (see §6) | Implemented (simulated clock); real laptop sleep in MAC_SMOKE_TEST 4.9 |
| T13 | Two windows start timer | Schema `UNIQUE(active_slot)` ✔; service-level double start · integration | Partial |
| T14 | Split 180 min → 60/120 | `services::timer` segments + `domain::analytics` · unit | Planned |
| T15 | Study across midnight/DST | `domain::time::split_at_local_midnight` ✔ + analytics aggregation | Partial |
| T16 | 24 h capacity vs 32 h work ⇒ ≥ 8 h shortfall | `domain::scheduler::tests::t16_capacity_shortfall_24h_vs_32h` · unit | **Passing** (Phase 3) |
| T17 | Early deadline overloaded | `domain::scheduler::tests::t17_early_deadline_flagged_despite_total_capacity` · unit | **Passing** (Phase 3) |
| T18 | Locked block vs new meeting | `domain::scheduler::tests::t18_*`, `services::planner::tests::meeting_moves_block_and_locked_block_becomes_conflict` | **Passing** (Phase 3) |
| T19 | Dependency cycle | `domain::scheduler::tests::t19_cycle_rejected`, `services::tasks::tests::t19_dependency_cycle_rejected_without_corruption` | **Passing** (Phase 3) |
| T20 | Stale / double apply | `services::planner::tests::preview_apply_is_idempotent_and_stale_previews_are_rejected` · integration (in-memory SQLite) | **Passing** (Phase 3) |
| T21 | Google recurrence exception/deletion/transparent | `calendar_sync::tests::recurring_exceptions_and_cancellations_are_reflected`, `busy_policy_transparent_declined_tentative_and_all_day`, `domain::busy` tests | Passing (fake server) |
| T22 | Paginated sync failure / 410 | `calendar_sync::tests::failed_page_two_keeps_old_cache`, `gone_triggers_staged_full_resync` | Passing (fake server) |
| T23 | Disconnect Google | `calendar_sync::tests::disconnect_stops_polling_revokes_and_purges_by_choice` | Passing (fake server) |
| T24 | Backup → restore on another machine | `services::backup` temp dirs · integration | Planned |
| T21 | Google recurrence exception/deletion/transparent | `services::calendar_sync` busy normalization · unit with fixtures | Planned |
| T22 | Paginated sync failure / 410 | `services::calendar_sync` with mocked HTTP · integration | Planned |
| T23 | Disconnect Google | `services::calendar_sync` · integration | Planned |
| T24 | Backup → restore on another machine | `services::backup::backup_restores_into_fresh_workspace_without_secrets` (fresh data dir; no secrets in archive bytes) | ✔ Automated |
| T25 | Windows + macOS builds | CI `build` job | Workflow added, **not yet run** |
| T26 | Keyboard + screen reader | Component tests (roles/labels/names, §13) + static audit + manual VoiceOver/Narrator pass | Partial — automated checks pass; VoiceOver/Narrator pending (MAC_SMOKE_TEST 9.3) |
| T27 | Prompt injection in document | `services::ai_context` + validators with injected fixture | Planned |
| T28 | Termination during migration/write | `persistence::db` rollback; `tests/phase9_safety.rs` real child-process `abort()` mid-write and mid-migration; restore rollback (§11) | Implemented (tested) |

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
## 7. Phase 3 tests (planning) — 2026-12-01

`cargo test` (Phase 3 worktree branch, Windows): **57 passed**. `npx vitest run`: **6 passed**.

| Area | Tests | What they prove |
|---|---|---|
| Interval algebra | `domain::intervals::tests::*` (3) | normalize/subtract/intersect correctness incl. touching and multi-cut cases |
| Availability expansion | `domain::availability::tests::*` (3) | weekday filters, sleep across midnight, day-off/busy/available exceptions, DST spring-forward window = 3 real hours |
| Scheduler | `domain::scheduler::tests::*` (12) | T16, T17, T18, T19; EDF + caps + breaks; determinism (byte-identical JSON); prerequisite ordering; E3: a meeting moves an unlocked block only when a valid slot exists, otherwise it's unscheduled; E5: a completed block is frozen and counted in the daily cap; unsplittable work; DST day; capacity bound vs heuristic gap |
| Assessments | `services::assessments::tests::*` (3) | date-only cutoff stored and resolved in the settings zone; scope of 4 of 12 chapters; editing the due date bumps the revision and syncs the final-review task; cross-course scope rejected |
| Assignments / tasks | `services::assignments::tests::*`, `services::tasks::tests::*` (4) | milestones; T19 at write time without corrupting existing edges; cross-course prerequisite rejected; remaining ≤ estimate; completing a task cancels its future planned blocks |
| Planner service | `services::planner::tests::*` (6) | T20 stale/idempotent apply; re-preview preserves every block; Google-busy normalization (transparent/declined/cancelled/tentative/all-day/privacy); meeting → moved, locked → conflict; completed block never rewritten; undo; manual move into a class → `conflict` with label; ICS escaping and path validation |
| Frontend | `src/features/planner/geometry.test.ts` (6) | zoned wall-time round trips, DST parity with Rust, week start, day clipping, deterministic lanes, visible hours and pixel mapping |

Not automated yet: drag-and-drop interaction tests (need Playwright, deferred pending owner approval) and real-Mac rendering.
## 8. Phase 5 tests (documents, retrieval, AI) — 2026-12-02

`cargo test --lib`: **72 passed** on the Phase 5 branch (25 pre-existing + 47 new). `npx vitest run`: 8 passed (`features/tutor/markdown.test.ts` — sanitizing, no links, focusable citations; `features/documents/pdf.test.ts` — PDF text reconstruction).

| Spec ID | Covered by | Status |
|---|---|---|
| T01 no cross-course retrieval | `services::ai_context::tests::t01_two_courses_with_same_chapter_never_share_context`, `services::documents::tests::search_never_crosses_courses_and_respects_exam_scope` | Passing |
| T02 duplicate PDF / new version | `services::documents::tests::text_import_indexes_and_duplicate_is_detected`, `new_version_keeps_old_citations_resolvable` | Passing |
| T03 scan / corrupted / malicious upload | `rejects_unsafe_and_mislabelled_files`, `pdf_flow_detects_scans_and_accepts_manual_text`, `domain::chunking::tests::quality_detects_scans_and_garbage`; corrupted/password PDFs fail visibly via `describePdfError` | Passing (renderer path manually verified with a synthetic scan fixture) |
| T04 strict slides vs contradictory notes | `services::ai_context::tests::t04_exam_scope_uses_slides_and_puts_examinable_first`, `domain::ai_contracts::tests::supporting_notes_cannot_set_exam_scope` | Passing |
| T05 invalid score / fabricated chunk | `domain::ai_contracts::tests::{fabricated_chunk_and_bad_points_are_rejected, evaluation_awards_are_bounded_and_score_is_backend_computed}`, `providers::ai::mock::tests::injected_invalid_output_is_caught_by_validators` | Passing (validators; persistence path lands with Phase 6 grading) |
| T06 quota / expired login / offline | `services::tutor::tests::t06_failures_leave_a_marked_draft_and_app_state_intact`, `providers::ai::chatgpt::tests::{usage_limit_marks_connection_and_is_not_retried, terminal_refresh_error_requires_reauth}`, `providers::ai::tests::retries_only_retryable_errors` | Passing (fake server / mock) |
| T27 prompt injection in a document | `services::ai_context::tests::t27_injected_instructions_stay_inside_neutralized_data`, `services::tutor::tests::t27_prompt_injection_in_material_changes_nothing`, `providers::ai::prompts::tests::templates_are_embedded_and_warn_about_untrusted_data` | Passing |

Other new suites: chunking bounds/overlap/page labels (5), FTS injection safety (2), strict JSON schemas (2), structured-output fallback + refresh rotation against a local fake HTTP server (5), demo provider (4), tutor citations/idempotency/abstention (3), inventory proposals (1), connection status/disconnect (1), purge → "Source unavailable" (1).

**Manual (Windows 11 debug build, synthetic fixtures from `scripts/dev/make_fixture_pdf.py`):** PDF import → PDF.js extraction (5 pages; printed labels i, ii, 1, 2, 3 stored exactly) → Ready; scanned PDF → "Scan — needs text" with manual-text workaround; source viewer renders pages under the production CSP; demo topic suggestions arrive as proposed + Demo; demo tutor answer streams with validated citations; a citation chip opens the exact page.

**Not yet verified:** live ChatGPT in-app sign-in, a live tutor answer, json_schema support with plan tokens, revocation — pending a session with the owner. macOS (WKWebView) behaviour of the PDF.js legacy build — pending a real-Mac smoke test.


## 9. Phase 4 tests (Google Calendar) — 2026-12-01

All run against `providers::google::fake` (a scripted local HTTP server); no live Google calls.

| Test | Covers |
|---|---|
| `full_sync_over_multiple_pages_stages_then_applies` | Pagination, staging, token persistence, default primary-only selection, revision bump |
| `incremental_sync_applies_updates_and_deletes_and_unchanged_sync_does_not_replan` | syncToken requests without time bounds, upsert/delete, no bump when busy time is unchanged |
| `recurring_exceptions_and_cancellations_are_reflected` | T21 moved exception, cancelled instance, cancelled series |
| `busy_policy_transparent_declined_tentative_and_all_day` | T21 availability normalization, policy changes bump revision, privacy clears titles |
| `failed_page_two_keeps_old_cache` | T22 |
| `gone_triggers_staged_full_resync` | T22 (410, failing resync keeps cache) |
| `disconnect_stops_polling_revokes_and_purges_by_choice` | T23 |
| `new_meeting_bumps_revision_and_preview_moves_conflicting_block` | Spec §18 Phase 4 exit with the real planner |
| `expired_token_refreshes_then_terminal_failure_needs_reauth` | Refresh, kept refresh token, `needs_reauth`, Testing-mode 7-day message, no polling of needs-reauth accounts |
| `unauthorized_refreshes_once_and_rate_limit_backs_off` | 401 → one refresh; 429 / 403 rate limit backoff |
| `connect_uses_loopback_pkce_and_requires_both_scopes` | 127.0.0.1 redirect, S256 challenge ↔ verifier, account reuse on reconnect, partial grant rejected + revoked |
| `map_event_minimal_fields_and_timezones`, `client_config_round_trip_and_validation`, `oauth::tests::*`, `platform::oauth_loopback::tests::*`, `domain::busy::tests::*` | Mapping, privacy, floating-time zones, client-ID validation, redaction, loopback cancel |

Pending live: real consent flow, real event payloads, Testing-mode expiry after 7 days, keychain on macOS.
## 10. Phase 6 tests (practice, grading, mastery, revision) — 2026-12-02

| Area | Tests | Location |
|---|---|---|
| Mastery rules matrix | thresholds, different-day + ≥24 h rule, assisted never promotes (T07), demotion, streak break, multi-topic ambiguity | `domain::mastery::tests` |
| Attempt classification | first / retest / delayed / mixed / hinted / correction / I don't know | `domain::mastery::tests` |
| Revision intervals | next-day / 2 d / 6 d, exam clamping, never in the past; queue dedupe + supersede (history kept); workload; CSV formula escaping | `domain::mastery::tests`, `services::revision::tests` |
| T05 | fabricated chunk rejected at generation; grader awards above rubric rejected, no grade written, retry grades once (idempotent) | `services::practice_tests` |
| T07 | hint then correct answer → `hinted`, not independent, topic stays not tested, guided review queued | `services::practice_tests` |
| T08 | partial first answer, immediate correction, independent retest, delayed retest → all kept; mastered only on another day | `services::practice_tests` |
| T09 | manual flag survives mastery; I don't know = graded zero with answer shown | `services::practice_tests` |
| T11 | reopen DB mid-round → same question, draft restored, `resumed` | `services::practice_tests` |
| Answer secrecy | serialized session before submission contains no rubric text / correct choices / rationale | `services::practice_tests` |
| Generation | idempotent per request id, no duplicate records, sourced questions, exact duplicates dropped | `services::practice_tests` |
| MCQ | deterministic recorded shuffle, local grading | `services::practice_tests` |
| Disputes / follow-ups | override keeps original, mastery uses corrected score, invalid corrections rejected; follow-ups are immediate corrections | `services::practice_tests` |
| Frontend helpers | submit gating, corrected score, progress strip, inline-math split, MCQ keys | `src/features/practice/practiceState.test.ts` |

Not automated: the practice UI flows (Playwright is pending approval). They were verified manually with screenshots (see `docs/progress/phase-6.md`).
## 11. Phase 7 tests (cheat sheets, backup/restore) — 2026-12-02

| Area | Tests | Covers |
|---|---|---|
| Sanitizer (`domain::rich_text`) | `strips_script_and_event_handlers`, `neutralizes_dangerous_urls`, `drops_svg_iframe_style_with_content`, `attribute_breakout_is_escaped`, `unclosed_and_misnested_tags_are_balanced`, `keeps_allowed_structure_and_math` | XSS vectors, structure kept |
| Markdown / text | `plain_text_and_markdown`, `markdown_escapes_syntax_in_text`, `markdown_math_and_code`, `markdown_to_html_is_safe`, `normalized_key_ignores_case_and_punctuation` | export escaping, AI text → safe HTML, duplicate keys |
| Cheat sheets (`services::cheatsheets`) | `double_click_save_is_idempotent_and_duplicates_are_reported` (T10), `merge_appends_and_is_idempotent`, `stored_html_is_sanitized`, `placeholder_never_contains_the_answer_and_answer_requires_submission`, `revealing_allows_the_answer_and_edited_placeholders_keep_text`, `derived_views_filter_without_changing_entries`, `cross_course_sources_and_sheets_rejected`, `markdown_export_escapes_and_lists_sources`, `only_empty_chapter_sheets_can_be_archived`, `draft_source_deserializes_from_camel_case_ipc` | spec §9 rules |
| Backup (`services::backup`) | `backup_restores_into_fresh_workspace_without_secrets` (T24), `zip_slip_and_unexpected_entries_rejected`, `tampered_file_fails_integrity_check`, `newer_schema_backup_refused`, `failure_mid_restore_leaves_original_intact` (T28: failure after DB swap and after files swap), `restore_refused_while_timer_runs_and_token_validated` | spec §14 |
| Frontend (Vitest) | `richHtml.test.ts` (DOMPurify allowlist, KaTeX render, no `\href` injection), `AddToCheatSheet.test.tsx` (placeholder default never requests the answer; reveal warns and calls `onRevealRequest` first) | design §6.10 item 4 |

Not automated: TipTap editing interactions (Playwright still deferred), restore on a real second machine (T24 is simulated with a fresh data dir), macOS file dialogs.

## 12. Phase 8 tests (integration, adaptive loop, dashboard) — 2026-12-02

| Test | What it proves |
|---|---|
| `services::adaptive_loop_tests::weak_topic_creates_review_work_that_is_planned_and_freed_on_completion` | **Integrated loop** with the real practice, mastery, revision and planner services and the demo provider: a weak independent answer leads to `relearn`, then an automatic revision item, then a review task, which appears in the plan preview. Applying, completing the block and replanning shows no re-created or re-scheduled review work; the completed block is unchanged; both plan versions are retained; mastery is untouched by doing planned work. |
| `revision_tasks::tests::groups_due_items_into_one_review_task_per_course_and_day_idempotently` | Grouping, estimates, titles; second sync is a no-op. |
| `revision_tasks::tests::resolved_items_shrink_or_cancel_unstarted_tasks_but_never_started_ones` | Unstarted tasks shrink; partial tasks are never edited. |
| `revision_tasks::tests::completed_review_covers_the_occurrence_until_the_item_is_rescheduled` | Completion frees time; a retest (new `due_at`) creates new review work; history kept. |
| `revision_tasks::tests::deadline_clamps_to_next_assessment_and_archived_courses_are_ignored` | Clamp to the assessment; archived courses withdraw unstarted review work. |
| `study_suggestions::tests::suggests_reading_and_recall_within_scope_with_specific_titles` | Scope (4-of-N chapters), specific titles, difficulty-scaled estimates, reading → recall prerequisite, notes. |
| `study_suggestions::tests::confirm_creates_tasks_once_and_they_are_never_resuggested` | Idempotent confirm (same request id), no duplicates across requests, dependency created, assessment archive cancels the tasks. |
| `study_suggestions::tests::confirm_rejects_cross_course_links` | Course integrity on every link. |
| `learning_analytics::tests::weighted_first_vs_latest_independent_with_overrides_and_exclusions` | T08 numbers (3/5 then 5/5 kept), hinted attempt excluded, dispute override used, example course excluded globally. |
| `example_course::tests::example_course_is_complete_idempotent_and_removable` | Synthetic course with chapters, 8 confirmed topics, an indexed document and a date-only assessment; idempotent; removal purges it. |
| `src/lib/dates.test.ts` (Vitest, 5) | One locale-aware format everywhere; legacy helpers are aliases; zone/DST-aware times; ranges; period labels. |
| `src/features/dashboard/derive.test.ts` (Vitest, 4) | Dashboard "due now" matches the Revision page and sidebar; overdue count; one-click review course; honest headline without study windows. |

**Manual integrated run** (Windows debug build, demo provider, synthetic data): see `docs/progress/phase-8.md`.

## 13. Phase 9 tests (stabilization) — 2026-12-02

### Added tests

| Area | Tests | Location |
|---|---|---|
| Design tokens | 64 cases: WCAG contrast pairs recomputed from `tokens.css` for light and dark (text, accent, borders, focus, status and semantic chips, 10 course colours); explicit dark block identical to the system-dark fallback; reduced-motion rules present | `src/styles/tokens.test.ts` |
| Practice screen | No rubric/answer/correct-choice text in the DOM before submission; Mark for revision + Add to cheat sheet visible in presenting, draft, evaluated and failed-grading states; failed grading shows the answer read-only (`role=textbox`, `aria-readonly`) with Retry and never a zero | `src/features/practice/PracticeScreen.test.tsx` |
| Timer | Live-seconds derivation from backend snapshot (running vs paused); `H:MM:SS`; "< 1 min"; pill accessible names for idle / running (elapsed + course) / paused / needs review | `src/features/timer/TimerPill.test.tsx` |
| Course card | N/A meters (no `aria-valuenow`, explained) instead of 0%; values with denominators; one link + separate overflow button | `src/features/courses/CourseCard.test.tsx` |
| Planner | Block accessible names for every block type; narrow-column title display | `src/features/planner/blockLabels.test.ts` |
| Settings validation | Inline error with saved value in a polite live region, `aria-invalid`, description wiring, Escape recovery, single commit, cross-field rule re-checked when the partner changes | `src/features/settings/NumberField.test.tsx` |
| Time input | Parser accepts 13 formats and rejects 7 invalid ones; locale formatting; invalid → `aria-invalid` without commit; Escape restores; end-of-day 1440; clearing an optional field commits null | `src/components/ui/time-input.test.tsx` |
| Unsaved changes | Router guard asks before leaving with unsaved edits; Keep editing / Discard / Save and leave; names the entry; explains why it can't be saved; stays when saving fails; inert outside the data router | `src/components/UnsavedChangesGuard.test.tsx` |
| Version | package.json = tauri.conf.json = Cargo.toml; macOS 12 baseline | `src/test/version.test.ts` |
| Secrets in IPC (spec §16) | `ai_status` / `calendar_status` serialized with secrets present: no token-like keys or values; client ID only as a hint | `src-tauri/tests/phase9_safety.rs` |
| Partial writes / crashes (T28) | Multi-service transaction failing part-way leaves nothing; child process `abort()` mid-write and mid-migration → reopen is consistent, migration completes once, `integrity_check` ok | `src-tauri/tests/phase9_safety.rs` |

### Performance (spec §17) — measured 2026-12-02

`cargo test --release --test perf -- --ignored --nocapture perf` on the development machine (Windows 11, release profile, temp-file SQLite DB with WAL). Dataset: 10 courses, 100 chapters, 400 topics, 1,000 questions, 10,000 graded attempts, 5,000 saved sessions over 150 days, 5,000 chunks with FTS, 100 revision items, 100 study tasks. Single run, cold cache per query (first call); numbers will vary by machine.

| Operation | Measured |
|---|---|
| `course_list` (10 courses with meters) | 0.8 ms |
| `chapter_list` (1 course) | 1.7 ms |
| `topic_list` (1 course) | 0.2 ms |
| `time_analytics` — month | 39.8 ms |
| `time_analytics` — semester | 137.9 ms |
| Time history — month | 119.3 ms |
| Learning analytics — global | 17.6 ms |
| Learning analytics — one course | 95.2 ms |
| Revision list (all open) | 21.5 ms |
| FTS search (one course) | 13.2 ms |
| Planner preview (14-day horizon, 100 tasks → 48 proposed blocks) | 22.8 ms |
| Seeding the dataset (not a target) | 1,198.6 ms |

All operations are below the ~200 ms threshold, so no indexes were added. Debug builds are slower; the numbers above are release-mode. Not yet measured: a real Mac, and UI render time (needs Playwright, not approved).

