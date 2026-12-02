# StudySpace — Architecture

**Status:** Phase 0 baseline, 2026-12-01. Labels: **implemented** (code exists and tests pass), **verified** (exercised live), **planned** (designed, not built), **mocked** (test double only).

## 1. Platform

Cross-platform, local-first desktop app; **macOS 12+ universal is the primary target**, Windows x64 is the development and secondary platform ([ADR-0001](adr/0001-stack-tauri-react-rust.md), [ADR-0004](adr/0004-macos-target-and-signing.md)).

| Layer | Choice | Version (lockfile) |
|---|---|---|
| Desktop shell | Tauri 2 | tauri 2.13.0, @tauri-apps/cli 2.13.0 |
| UI | React 19 + TypeScript (strict) + Vite + Tailwind v4, Radix primitives, lucide icons | see `package.json` |
| UI state | TanStack Query (backend data), Zustand (ephemeral UI) | |
| Backend | Rust (edition 2021), tokio | |
| Database | SQLite via rusqlite (bundled, FTS5) | rusqlite 0.40.2 ([ADR-0003](adr/0003-sqlite-rusqlite.md)) |
| Secrets | OS vault via `keyring` (macOS Keychain, Windows Credential Manager) | keyring 3.6.3 |
| HTTP | reqwest (rustls) | 0.13.5 |
| CI | GitHub Actions (Ubuntu, Windows, macOS runners) | `.github/workflows/ci.yml` |

## 2. Layers

```text
React views + accessible controls                         src/features/*, src/components/ui/*, src/app/*
  -> typed command client / query cache                    src/lib/ipc/{client,api,types}.ts, src/lib/query.ts
  -> Tauri IPC (allowlisted capabilities)                  src-tauri/capabilities/default.json
  -> Rust commands (thin, typed)                           src-tauri/src/commands/*
  -> application services / transactions                   src-tauri/src/services/*
  -> domain engines (pure, deterministic)                  src-tauri/src/domain/*
  -> repositories + transactions -> SQLite + managed files src-tauri/src/persistence/db.rs, platform/files.rs, migrations/
  -> narrow provider adapters -> ChatGPT / Google Calendar src-tauri/src/providers/*
  -> OS adapter -> credentials, tray, notifications         src-tauri/src/platform/*
```

Rules (enforced by review, see [AGENTS.md](../AGENTS.md)): Rust owns persisted data, timer and scheduler state, credentials and validation. The renderer never receives OAuth tokens, never runs SQL and has no filesystem/shell/HTTP plugin access. Domain functions take an injected `Clock` and are unit-testable without I/O. Multi-statement writes go through `Db::tx` (IMMEDIATE transaction; commit only on `Ok`).

## 3. Repository layout (actual)

```text
AGENTS.md  CLAUDE.md  README.md  LICENSE
docs/            PRODUCT_SPEC, DESIGN_SYSTEM, ARCHITECTURE, DATABASE_SCHEMA, AI_INTEGRATION,
                 SCHEDULING_ENGINE, SECURITY, TEST_PLAN, DEVELOPMENT_PROGRESS, DEVELOPMENT_INSTRUCTIONS, adr/
src/
  app/           App.tsx (bootstrap, onboarding gate), routes.tsx, appStore.ts, theme.ts, shell/{AppShell,Sidebar,Toolbar,sidebarCounts}
  components/ui/ button, field, overlay (dialog/popover/tooltip/menu/inspector), status (chips/banner), misc (empty/error/meter/tabs/segmented/card), toast
  features/      courses, onboarding, settings, dashboard, connections, timer, planner, documents, tutor, practice, revision, cheatsheets, analytics, backup
  lib/           ipc/, query.ts, format.ts, platform.ts, cn.ts, useNow.ts
  styles/        tokens.css (design tokens), index.css (Tailwind theme mapping)
src-tauri/
  src/           lib.rs (setup + command registry), state.rs, error.rs,
                 commands/{core,courses,availability}, services/{settings,courses,availability,dashboard,planning_revision},
                 domain/{clock,time}, persistence/db.rs, providers/chatgpt/{oauth,api}, platform/files.rs
  migrations/    0001_initial.sql
  examples/      siwc_poc.rs (Phase 0 live sign-in + inference proof)
  capabilities/  default.json
scripts/         screenshot-window.ps1 (Windows dev visual review)
.github/workflows/ci.yml
```

## 4. Services

| Service (dev instructions) | Module | Status |
|---|---|---|
| Course and chapter management (incl. topic inventory, semesters) | `services/courses.rs`, `commands/courses.rs`, `features/courses` | **Implemented** (unit-tested) |
| Settings / profile / preferences | `services/settings.rs`, `commands/core.rs`, `features/settings`, `features/onboarding` | **Implemented** |
| Availability (study windows, protected time, exceptions) | `services/availability.rs` | **Implemented** (scheduler consumption planned) |
| Local persistence and file storage | `persistence/db.rs`, `platform/files.rs` | **Implemented** (migrations, backups-before-migrate, path validation) |
| Document processing and retrieval | `services/documents.rs` (PDF.js extraction in renderer worker, chunking + FTS5 in Rust) | Planned (Phase 5) |
| AI provider integration | `providers/chatgpt/{oauth,api}.rs` | OAuth + Responses streaming **implemented and verified live** via `examples/siwc_poc.rs`; app integration (vault, `AIProvider` trait, UI) planned |
| AI context assembly | `services/ai_context.rs` | Planned (Phase 5) |
| Question generation and grading | `services/practice.rs`, `domain/grading.rs` | Planned (Phase 6) |
| Revision and mastery tracking | `domain/mastery.rs`, `services/revision.rs` | Planned (Phase 6–7) |
| Cheat-sheet management | `services/cheatsheets.rs` | Planned (Phase 7) |
| Study scheduling | `domain/scheduler.rs`, `services/planner.rs` — see [SCHEDULING_ENGINE.md](SCHEDULING_ENGINE.md) | Planned (Phase 3); `planning_revision` counter implemented |
| Google Calendar synchronization | `providers/google/*`, `services/calendar_sync.rs` | Planned (Phase 4); blocked on owner OAuth client for live test |
| Assignment management | `services/assignments.rs` | Planned (Phase 3) |
| Time tracking | `services/timer.rs`, `domain/timer.rs` | Planned (Phase 2); schema + single-active constraint implemented |
| Analytics | `domain/analytics.rs`, `services/analytics.rs` | Planned (Phase 2/8) |
| Notifications | `platform/notify.rs` (tauri-plugin-notification) | Planned |
| Import, export and backup | `services/backup.rs`, CSV/Markdown/ICS exporters | Planned (Phase 7/9); pre-migration backup implemented |
| Sidebar/overview read models | `services/dashboard.rs` | Sidebar counts **implemented** |

## 5. IPC pattern

- Commands are `async fn` with `#[tauri::command]`, registered in `lib.rs` `generate_handler!`. Rust snake_case args are camelCase in JS (`client_timezone` → `clientTimezone`).
- Results are `Result<T, AppError>`. `AppError` serializes to `{ code, message, retryable, correlationId, details? }` with codes: `auth_required, permission_denied, quota_exhausted, not_eligible, offline, invalid_input, not_found, conflict, stale_revision, source_insufficient, provider_error, storage_error, cancelled, internal` (`src-tauri/src/error.rs` ↔ `src/lib/ipc/client.ts`). SQLite UNIQUE violations map to `conflict`, FK/CHECK violations to `invalid_input`, busy/locked to retryable `storage_error`.
- The renderer calls `call<T>(command, args)` which rethrows `IpcError`. Typed wrappers are grouped in `src/lib/ipc/api.ts`; DTO shapes in `src/lib/ipc/types.ts` mirror Rust `camelCase` structs (drift guarded by review today; a contract test is planned).
- Retryable mutations carry a client `requestId` (`requestId()` in `client.ts`) stored in unique columns (`question_attempt.request_id`, `cheat_entry.request_id`) or `request_journal`.
- Events (planned): timer state, import progress, calendar sync status, AI stream deltas, plan invalidated — subscribed per view and unsubscribed on unmount.

## 6. Frontend state, routing, theming

- **Backend data:** TanStack Query with central keys in `src/lib/query.ts` (`qk.*`). Retries only for `retryable` IPC errors. Mutations invalidate by key.
- **Ephemeral UI:** Zustand (`app/appStore.ts`: bootstrap info, settings mirror, focus mode; `components/ui/toast.tsx`).
- **Routing:** hash router (`createHashRouter`) so deep links survive reloads under Tauri's custom protocol.

| Route | Screen | Status |
|---|---|---|
| `/` | Overview (or Courses per landing-page setting) | Interim |
| `/courses` | Course library | Implemented |
| `/courses/:courseId/:tab?` | Workspace: overview, materials, tutor, practice, revision, cheatsheets, analytics, settings | Overview, materials (chapters/topics), settings implemented; others interim |
| `/planner`, `/assignments`, `/timer`, `/analytics`, `/revision`, `/cheatsheets` | Feature pages | Interim placeholders |
| `/settings` | Settings | Implemented (connections/data sections interim) |

- **Theming:** `src/styles/tokens.css` (from DESIGN_SYSTEM §2.7) + `index.css` (`@theme inline` mapping; default palette removed). `<html>` attributes set by `app/theme.ts`: `data-theme` (light/dark, resolved from System), `data-platform` (macos/windows), `data-density`, `data-text-size`, `data-reduced-motion`. Course color via `data-course="<key>"` with rgb-alpha tints ([ADR-0004](adr/0004-macos-target-and-signing.md)).
- **Shell:** sidebar (resizable 200–320 px, collapsible, persisted in preferences), 52 px toolbar with drag region and a portal slot (`ToolbarSlot`) for page title/actions, persistent timer pill, connection status footer. Window uses `titleBarStyle: Overlay` + `trafficLightPosition {18, 19}` on macOS; native title bar on Windows.

## 7. Background work (planned)

| Job | Owner | Behaviour |
|---|---|---|
| Timer checkpoint | `services/timer.rs` tokio task | Writes `last_checkpoint_at` every `checkpointSeconds` (30 s); wall-clock gap > threshold ⇒ `session_gap` pending review |
| Calendar polling | `services/calendar_sync.rs` | On launch/focus/manual + every `pollMinutes` (5) while running; backoff; resync on wake |
| Document extraction | renderer PDF.js worker → `document_ingest_*` commands | Status `queued → extracting → indexing → ready/partial/failed`, cancellable |
| Replan detection | `planning_revision` + debounced trigger | Preview computed against a revision; stale applies rejected |

All long operations must be cancellable and leave state recoverable.

## 8. AI provider architecture

- `AIProvider` trait (planned) with `capabilities, connection_status, generate_inventory, generate_questions, evaluate_answer, explain, stream_chat, propose_tasks, propose_cheat_entry` (spec §6.2).
- `ChatGPTPlanProvider` — built on the implemented `providers/chatgpt/oauth.rs` (PKCE, loopback, dynamic registration, ID-token validation, refresh rotation, revocation) and `api.rs` (models list, Responses SSE streaming, error mapping). Verified live 2026-12-01 — see [AI_INTEGRATION.md](AI_INTEGRATION.md).
- `MockProvider` — deterministic, offline, every output flagged `is_demo` and rendered with the **Demo** chip.
- `APIKeyProvider` — **deferred, not implemented**; would require explicit owner authorization and cost disclosure.
- The model proposes content; deterministic services validate, score and persist. No model-controlled writes or tool execution.

## 9. Window, tray and lifecycle (implemented in Phase 2, see §11)

- Single instance (`tauri-plugin-single-instance`, implemented): a second launch focuses the existing window.
- Tray / macOS menu-bar extra with timer start/pause/resume/stop (Phase 2). Closing the window while a timer runs follows `preferences.timer.closeToTray` (`null` ⇒ ask once). Quitting persists timer state for recovery. No auto-start.
- Native menu with File/Edit/View/Go/Study/Window/Help and discoverable shortcuts (Phase 9).

## 10. File storage

- Imported files are copied into `<app-data>/files/` and referenced by **relative** `managed_path` (portable backups).
- `platform::files::resolve_managed` rejects absolute paths and any non-`Normal` component (`..`, root, prefix) — unit-tested.
- Files are removed only after the DB transaction that dereferences them commits.
- App data dir comes from Tauri (`app_data_dir()`), never hardcoded.

## 11. Phase 2 — Timer, sessions and time analytics (implemented 2026-12-01)

| Piece | Module | Notes |
|---|---|---|
| Pure session arithmetic | `src-tauri/src/domain/timer.rs` | Half-open intervals, union/subtract, net time = span − pauses − non-included uncertain gaps (+ included clock-jump credit), local-midnight split, allocation validation, largest-remainder split. |
| Timer service | `src-tauri/src/services/timer.rs` | State machine `running ⇄ paused → stopped_pending_save → saved/discarded`; one transaction per transition; single active session via `active_slot`; idempotency via `request_journal`; attribution integrity (course inferred from chapter/topic/task/block, cross-course links rejected); manual/retroactive entries with overlap rejection; audited edits with optimistic `revision`; soft delete/restore; segments. |
| Time analytics + history | `src-tauri/src/services/time_analytics.rs` | Range resolution (day/week with configurable week start/month/semester/custom) in the settings zone; counting rules in the module doc; planned vs actual from `schedule_block`; CSV export with formula-injection escaping. |
| Tray / menu bar, lifecycle | `src-tauri/src/platform/tray.rs` | Tray icon (macOS template glyph `icons/tray-template.png`, title = elapsed time; Windows app icon + tooltip). Menu: status, Start/Pause/Resume/Stop…, Open, Quit (ids `tray:*`, routed from the app menu handler). Close-while-active → preference (`closeToTray`) or `app://close-requested` dialog. `RunEvent::Reopen` shows the window; `RunEvent::Exit` checkpoints. |
| Background loops | `platform::tray::start_background` | Startup recovery (`app_not_running` gap), checkpoint every `checkpointSeconds` (gap `suspended` if wall delta > `gapThresholdSeconds`, `clock_jump` if time went backwards), 1 s tray ticker from an in-memory snapshot (no DB reads). |
| Events | `timer://state` (full `TimerState`), `timer://needs-save` (tray stop), `app://close-requested` | Frontend bridge: `src/features/timer/useTimer.ts` (`useTimerBridge`, mounted by `TimerPill`). |
| Frontend | `src/features/timer/*`, `src/features/analytics/*`, `src/lib/ipc/{timer,analytics}.ts`, `src/lib/zoned.ts` | Display = `netS + (Date.now() − snapshotAt)` while running; intervals only repaint. `zoned.ts` converts wall time in the settings zone ↔ UTC for `datetime-local` inputs (DST rules match the backend). |
## 12. Planning (Phase 3)

```text
features/planner/*  --IPC (src/lib/ipc/planner.ts)-->  commands/planner.rs
        services/{assessments,assignments,tasks}.rs   CRUD, integrity, planning_revision::bump
        services/planner.rs  load_input(DB) --> domain/scheduler::plan (pure) --> PlanResult
                 ^ domain/availability::expand (rules -> UTC, DST-safe)
                 ^ busy_from_events (calendar_event cache, filled by Phase 4)
        plan_version (preview -> applied | discarded | superseded | undone) + schedule_block
```

- **Purity boundary:** `domain/scheduler.rs`, `domain/intervals.rs` and `domain/availability.rs` take plain data (UTC ms, rules, blocks, tasks). They never read the clock or the DB, so they are deterministic and unit-tested in isolation.
- **Plan lifecycle:** a preview stores the proposal, diff and diagnostics with the `planning_revision` it was computed from. Apply rejects stale previews and is idempotent. Undo restores the prior future blocks that are still valid and reports the rest. Details: `SCHEDULING_ENGINE.md` §8 and §11.
- **Assessments → tasks:** each assessment with a final-review buffer owns one system `final_review` task, kept in sync on save.
- **Planner UI:** a custom grid (ADR-0005) in `WeekGrid.tsx`, with pure layout helpers in `geometry.ts` and settings-time-zone conversions in `zoned.ts` (DST parity with `domain/time.rs`). Month and agenda views live in `PlannerViews.tsx`. `PlannerInspector.tsx` holds the inspector panels: block details, preview diff, feasibility, new block, end-of-day review.
- **Timer hook:** the planner's *Start timer* button calls the `timer_start` command by name (`{ input: { title, courseId, taskId, plannedBlockId, activity } }`). It hides itself if the command is absent. The argument shape must be reconciled with Phase 2's command at merge.
## 13. Documents, retrieval and AI (Phase 5)

```text
MaterialsPanel ──document_import──▶ services::documents ──▶ files/<course>/<sha256>.<ext> + document_version(queued)
ExtractionWorker (PDF.js, renderer) ◀─document_read_bytes── raw bytes
ExtractionWorker ──document_ingest_pages──▶ domain::chunking ──▶ document_chunk + chunk_fts (one transaction)
TutorTab ──tutor_send──▶ services::tutor ──▶ services::ai_context (course-scoped FTS5 + policy) ──▶ providers::ai::Provider
                                     ◀── ai://stream/<requestId> events ──┘          (ChatGPT plan | Demo)
```

| Module | Responsibility |
|---|---|
| `domain/chunking.rs` | Page-bound, paragraph-aware chunks (400–800 tokens, limited overlap); page quality (ok / low_text / garbled); scan verdict |
| `domain/fts.rs` | Injection-safe FTS5 MATCH expressions (quoted alphanumeric terms, bound parameter) |
| `domain/ai_contracts.rs` | §6.3 contracts + validators (questions, evaluations, inventory, tasks, cheat entries), duplicate detection, JSON extraction |
| `services/documents.rs` | Import (signature/size validation, dedupe, versions), extraction state machine, ingest, manual text, soft delete/purge, scoped search, source resolution |
| `services/ai_context.rs` | Context assembly (preferences, course instructions, policy rules, evidence, topic history), untrusted-data delimiting, "what will be sent" preview |
| `services/ai_connection.rs` | Sign-in flow, status, models, disconnect/revoke |
| `services/tutor.rs` | Conversations/messages, persisted streaming, citation validation, abstention |
| `services/inventory.rs` | Topic proposals (always `proposed`, linked to evidence) |
| `providers/ai/*` | `Provider` dispatch, ChatGPT plan provider, demo provider, schemas, prompts, keychain token store |

`AiState` is a second Tauri-managed state (next to `AppState`), holding the provider and per-request cancel flags. Renderer-wide singletons mounted in `App.tsx`: `ExtractionWorker` (PDF queue) and `SourceViewerHost` (global viewer opened with `openSource({versionId, pageIndex, chunkId})`, reusable by practice/feedback screens via `SourceChip`).


## 14. Google Calendar sync (Phase 4)

- `providers/google/{oauth,api}.rs` — desktop OAuth (loopback 127.0.0.1, PKCE S256, read-only scopes) and the Calendar v3 calls; endpoints injectable (`GoogleEndpoints`) for the fake-server tests; debug builds honour `STUDYSPACE_GOOGLE_{AUTH,API}_BASE`.
- `platform/oauth_loopback.rs` — shared PKCE/state/loopback listener with cancellation (`tokio::sync::Notify`). The verified ChatGPT provider keeps its own copy for now.
- `platform/keychain.rs` — `SecretStore` trait: `KeyringStore` (OS vault) in the app, `MemoryStore` in tests.
- `services/calendar_sync.rs` — `CalendarService`: client config, connect/disconnect, calendar selection and policies, staged full / incremental sync, 410 handling, token refresh, change detection that bumps `planning_revision` only when busy time in the horizon changes.
- `domain/busy.rs` — single busy/free normalization used by both the planner and sync.
- `platform/calendar_runtime.rs` — polling loop (launch, every *pollMinutes*, focus, manual), backoff, `calendar://status` and `calendar://changed` events.
- UI: `features/connections/GoogleCalendarCard.tsx` (setup, connect, calendars, policies, disconnect with purge choice), `CalendarStatusRow.tsx` (sidebar), `useCalendarStatus.ts` (+ `CalendarFocusSync`), `CalendarStaleBanner` on the planner.
- Details: docs/CALENDAR_SYNC.md.
## 15. Practice, grading, mastery and revision (Phase 6)

| Module | Responsibility |
|---|---|
| `domain/mastery.rs` | Pure rules: status from independent evidence, per-topic attribution, attempt classification, revision intervals (ADR-0011) |
| `services/rounds.rs` | Default six-round plan, round config, review and mixed weak-topic rounds, progress summaries |
| `services/questions.rs` | Scoped generation through `ai_context` (retrieval fallback: chapter+topics → course+topics → representative), `screen_questions` validation, idempotent `request_journal`, manual authoring |
| `services/practice.rs` | State machine on `round_item` (migration 0004), answer-safe `PresentedQuestion` DTO, local MCQ/IDK grading, validated provider grading, retry/cancel, follow-ups, disputes |
| `services/mastery.rs` | Evidence assembly (overrides applied), `mastery_record` upsert + `mastery_history` |
| `services/revision.rs` | Manual flags, automatic queue (dedupe/supersede/clamp), list with trends, workload, CSV export |
| `commands/practice.rs` | Thin IPC layer; grading runs async with a cancel flag registered in `AiState` (`grade-<attemptId>`) |

Frontend: `features/practice/{PracticeTab,PracticeScreen,FeedbackPanel,MathText,ResumeRoundCard}.tsx`, `features/revision/RevisionView.tsx`, IPC in `src/lib/ipc/{practice,revision}.ts`. Route `/practice/:roundId` uses `focusMode` to collapse the sidebar. `features/cheatsheets/AddToCheatSheet.tsx` is the Phase 7 contract; Phase 6 ships a disabled stub.

Answer secrecy: before submission or an explicit reveal, the renderer receives no rubric text, correct choice ids or rationale. The fields don't exist on the DTO until then (tested).

## 16. Integration: dashboard, adaptive planning, learning analytics (Phase 8)

| Module | Role |
|---|---|
| `services/revision_tasks.rs` | Open revision items become review tasks (grouped per course and due day). Synced inside plan preview. Migration 0006 `revision_task_item`. See SCHEDULING_ENGINE §12.1. |
| `services/study_suggestions.rs` | Deterministic reading and active-recall suggestions per upcoming assessment; AI task proposals for assignments; atomic, idempotent confirm. |
| `services/dashboard.rs::today` | Today's free study time (windows − protected − calendar busy, capped by the daily maximum), planned and completed planned time. |
| `services/learning_analytics.rs` | Weighted first and latest independent accuracy (grade corrections applied; assisted attempts excluded), coverage and mastery with denominators, revision backlog, per-chapter breakdown. |
| `services/example_course.rs` | Synthetic, removable example course (`is_example = 1`). |
| `services/time_analytics.rs` | Gains `RangeSpec.courseId`. Global views exclude the example course. |
| `commands/insights.rs` | IPC for all of the above. Frontend: `src/lib/ipc/insights.ts`. |

**Frontend**
- `features/dashboard/Overview.tsx` (+ pure `derive.ts`) — composed from existing queries (planner status and view, revision list and workload, time analytics, timer state) plus `dashboard_today`.
- `features/analytics/LearningSection.tsx` — shared by Analytics and Course › Analytics.
- `features/planner/SuggestedTasks.tsx` — review-before-create, shared by planner suggestions and assignment AI proposals.
- `features/courses/ExampleCourse.tsx`.

**Dates.** `src/lib/dates.ts` is the single locale-aware formatter. `lib/format.ts` and the planner helpers alias it, and Timer/Analytics period titles are formatted from resolved dates on the client rather than Rust-formatted labels.

**Example course isolation.** Global analytics, learning analytics and the dashboard exclude `is_example` courses. The course's own views include them with an "Example course" banner.
