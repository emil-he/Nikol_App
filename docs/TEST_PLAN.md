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

## 6. Phase 5 tests (documents, retrieval, AI) — 2026-12-02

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
