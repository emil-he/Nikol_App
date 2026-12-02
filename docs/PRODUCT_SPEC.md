# StudySpace — Product Requirements and Engineering Specification

**Version:** 1.0 · **Date:** 2026-12-01 · **Status:** Proposed implementation baseline  
**Audience:** Codex, Claude Code, maintainers and product owner  
**Target:** macOS-first desktop application developed primarily on Windows; Windows desktop build also supported.

## 0. Instructions to the implementation agent

This document is the source of truth for product scope and acceptance criteria. MUST denotes a release requirement; SHOULD denotes a recommended default; MAY denotes an optional enhancement. Requirements marked P0 are MVP requirements; P1/P2 are later releases unless explicitly reprioritized. Do not interpret a mock or design as a completed integration. Record decisions that differ from this specification in `docs/adr/` and update the progress ledger. Never silently change authentication, cost, privacy, or data-loss assumptions.

Begin with Phase 0 only: verify development environment, macOS CI, official ChatGPT plan-authorized inference eligibility and Google desktop OAuth. Use mock providers when credentials are unavailable. Continue independent local functionality, but mark live integration as blocked rather than complete. Do not use undocumented endpoints, scraped sessions, browser cookies, automated ChatGPT UI interaction or credentials from the coding agent's own login. The product's runtime authentication is independent of the coding agent's subscription.

## 1. Product vision

StudySpace combines a NotebookLM-style course library, a source-grounded tutor, an active-recall examiner, revision tracker, editable cheat sheets, study stopwatch, assignment planner and adaptive calendar. The product should replace manual handoffs between study conversations, spreadsheets and calendars. Its defining feedback loop is: materials → topic inventory → practice → graded attempts → revision queue → feasible schedule → timed work → measured progress → revised schedule.

### 1.1 Goals

- Multiple independent courses and semesters with persistent chapter-level progress.
- AI that understands the selected course, examinable scope, previous mistakes and preferred explanation style.
- Question-by-question active recall, follow-ups, partial credit and independent retests; every question can be flagged for revision and added to a cheat sheet.
- Global planner that accounts for exams, assignments, work, classes, gym, commuting, sleep, breaks and imported Google Calendar events.
- A durable global stopwatch with session title, focus, course/chapter/activity attribution, manual corrections and hour distributions.
- Official ChatGPT account integration for eligible plan usage, without requiring separate API billing if supported.
- Local-first operation; no mandatory hosted database or recurring infrastructure fees.

### 1.2 Non-goals

Not a learning management system, school administration platform, collaborative document editor, autonomous academic submission agent, predicted-grade guarantee or general-purpose coding agent. No mobile app, real-time multi-device sync, paid fallback, remote webhook server or proprietary cloud storage required for MVP. No assumption that sign-in grants access to existing ChatGPT chats, memory, files or custom GPTs. No automatic modification of personal external calendar events.

### 1.3 Success metrics

A learner can complete the end-to-end workflow without losing state after restart; every grade and duration is auditable; all schedule blocks are conflict-free or explicitly flagged; all source-grounded answers cite resolvable sources or disclose insufficient evidence; no silent paid AI calls; course data never leaks between workspaces. Test these as acceptance criteria rather than relying on subjective claims of productivity.

## 2. Platform, stack and architecture

### 2.1 Baseline

| Layer | Recommended implementation |
|---|---|
| Desktop | Tauri 2, macOS primary, Windows x64 development/support |
| UI | React, TypeScript strict mode, Vite, Tailwind, accessible shadcn/ui primitives |
| Application state | Zustand for ephemeral UI; query/cache layer for backend data if useful |
| Backend | Rust, typed Tauri commands, async services; no arbitrary shell access |
| Database | SQLite via rusqlite or SQLx (choose one in ADR), migrations, FTS5 |
| Secrets | OS credential vault via vetted Rust keyring integration: macOS Keychain, Windows Credential Manager |
| Documents | PDF.js for rendering/extraction where appropriate; local extraction workers; platform-neutral paths |
| Calendar UI | FullCalendar or equivalent; avoid paid plugins without approval |
| Charts | Recharts or equivalent accessible charting |
| Editor | TipTap or equivalent sanitized rich-text editor; KaTeX for math |
| Tests | Vitest, React Testing Library, cargo test, browser UI tests via Playwright, native smoke tests |
| CI | GitHub Actions Windows and macOS runners, pinned actions/dependency lockfiles |

Use stable supported versions verified at Phase 0; do not hardcode speculative latest versions. macOS minimum OS and CPU targets are ADRs; propose Apple Silicon first and Intel where practical. Use Windows-native development commands in PowerShell; WSL is not a substitute for Windows GUI or macOS testing. macOS build and signing require a macOS runner or machine; Windows cannot validate macOS behavior directly. See references in section 20.

### 2.2 Layer boundaries

```text
React views + accessible controls
  -> typed command client / query cache
  -> Tauri IPC (allowlisted capabilities)
  -> Rust application services / domain engines
  -> repositories + transactions -> SQLite + managed files
  -> narrow provider adapters -> ChatGPT / Google Calendar
  -> OS adapter -> credentials, tray, notifications, lifecycle
```

Rust owns persisted data, timer and scheduler state, permissions, provider credentials and validation. Frontend never receives OAuth refresh/access tokens. No direct renderer SQL or arbitrary filesystem commands. Pure scheduling, analytics and mastery functions are independently testable. All asynchronous work supports cancellation and clear errors; writes are transactional. Use app-data paths from Tauri rather than user-specific or OS-hardcoded paths.

### 2.3 Repository layout

```text
StudySpace/
  AGENTS.md / CLAUDE.md / README.md
  docs/PRODUCT_SPEC.md
  docs/ARCHITECTURE.md / DATABASE_SCHEMA.md / AI_INTEGRATION.md
  docs/SCHEDULING_ENGINE.md / SECURITY.md / TEST_PLAN.md
  docs/DEVELOPMENT_PROGRESS.md / adr/
  src/app/ / components/ / features/ / lib/ipc/ / types/
  src/features/{dashboard,courses,documents,tutor,practice,revision,cheatsheets,planner,timer,analytics,settings}/
  src-tauri/src/{commands,domain,services,persistence,providers,platform}/
  src-tauri/migrations/ / capabilities/ / tests/
  fixtures/ / scripts/ / .github/workflows/
```

Use shared/generated TypeScript IPC types or contract tests to avoid drift. Keep fixtures synthetic, not real academic or calendar data. Commit lockfiles and sample config without secrets.

## 3. UX and navigation [P0]

### 3.1 Global shell

Resizable desktop window with sidebar: Overview, Courses, Planner, Assignments, Timer/History, Analytics, Revision, Cheat Sheets, Settings. A persistent compact timer and connection status remain visible across route changes. Global search is P1. Course cards show course code, title, color, next assessment, chapter count and separate reading/coverage/mastery indicators. Use a NotebookLM-inspired card layout without copying brand assets. Allow search, sorting, archive and creation. Default landing page: course library or last selected dashboard (user configurable).

Dashboard shows today's available minutes, deadlines, planned tasks, overdue review items, active timer, daily/weekly hours and plan feasibility warning. Empty states guide first use. Support dark/light/system theme, keyboard shortcuts, clear loading/error states, focus management, screen reader labels and non-color status indicators. Avoid modal-heavy workflows. Do not show fake analytics as real user data.

### 3.2 Onboarding

Create local profile (no external account required), timezone from OS, optional academic term, working hours, sleep and break preferences, first course. Offer independent Connect ChatGPT and Connect Google Calendar actions; skipping either leaves app functional. Explain data location, transmitted data, costs/limits and backup. No forced calendar write permission. Example course is optional and removable.

### 3.3 Course workspace

Tabs: Overview, Chapters & Materials, Tutor, Practice, Revision, Cheat Sheets, Analytics, Settings. Course scope is explicit in all tutor and question screens. Sidebar shows chapters, rounds and topics with status. Switching course never silently changes the active timer attribution. Cross-course chat is not MVP; global planner may read all courses' structured summaries only.

## 4. Courses, chapters, assessments and assignments [P0]

- Create/edit/archive/restore course; code, title, semester, optional professor, color, instructions, target grade, optional study-hour target, exam format and source policy. Deletion previews dependent records and requires confirmation; archive preserves history.
- Chapter/lesson CRUD and reorder; topic inventory with user-editable title, concept type, scope, difficulty, expected duration and source references. Do not equate chapter read with mastery.
- Assessment supports multiple exams, quizzes, deadlines, weight, optional score, time zone, exact exam time or date-only marker, scope (all or selected topics), format and final revision preference. Date-only deadlines use explicit local cutoff configurable by user, never assumed midnight silently.
- Assignment supports due date, instructions, rubric, milestones, estimated/remaining minutes, prerequisites and status. AI can propose editable task breakdown; user approves before adding tasks. Task statuses: backlog, ready, scheduled, in_progress, partial, completed, skipped, cancelled. Completion criteria and progress are independent of time logged.
- Manual progress entry supports already-read chapters and prior rounds. Course names and topic labels may change without changing stable identifiers.

**Acceptance:** two courses with same chapter label remain distinct; assessment scope can include four of twelve chapters; archive and restore preserve grades and hours; editing a due date triggers a plan preview.

## 5. Course materials and retrieval [P0/P1]

### 5.1 Import pipeline

P0: PDF and plain text/Markdown, including searchable lecture slide PDFs. P1: PPTX, DOCX, images, scanned PDFs and OCR; if real course use needs them sooner, move to P0 via ADR. MVP must explicitly detect scans and offer a manual text or converted PDF workaround, not claim indexing succeeded. For PPTX/DOCX, preserve slide/section identifiers; warn that Word page numbers depend on rendering. Never invent page numbers. Support drag/drop, import picker, course-level or chapter-level association, source tags (exam slides, supporting textbook, notes, rubric, past exam). Copy into managed storage; hash file content, deduplicate within scope, preserve versions. Validate MIME/signature, size limits and archive expansion; reject unsafe formats, do not execute macros. Track queued/extracting/indexing/ready/partial/failed status, progress, retry and cancellation. Originals remain viewable.

Chunk extracted content per page/slide and paragraph with stable IDs, text ranges and source metadata; default chunk target 400–800 tokens with limited overlap, tuned using fixtures. Store page index and displayed page label separately. Build SQLite FTS5 with bound, safely constructed queries; scope filter by course, selected topic/source policy before ranking. Use lexical search plus title/topic matches and adjacent excerpts; semantic retrieval optional later, no paid embeddings by default. For tables, graphs or poorly extracted math, signal limitations and show original page. Never silently treat garbled extraction as authoritative.

### 5.2 Source policy

- Strict selected sources: all tested claims must be evidenced by enabled documents.
- Exam-only: questions based on marked examinable material; supporting content may clarify but not enlarge scope if allowed.
- General mode: clearly label outside knowledge and do not fabricate course references.
- Source revisions preserve historic citations against immutable document version. Removing a source from future retrieval does not erase history; permanent deletion marks references unavailable.

Every grounded output carries document-version ID, chunk ID and page/slide reference; validate against supplied evidence and offer click-to-open source. Existence validation alone is not semantic verification: inspect entailment with test fixtures, allow user correction and avoid unsupported output. If no sufficient evidence, ask user for relevant materials or abstain from generation.

### 5.3 Knowledge inventory

Generate editable topic proposals covering definitions, comparisons, frameworks, multi-part lists, cases, formulas, graphs, procedures, exceptions and application scenarios. Topic list must be reviewable and linked to evidence; inventory changes require confirmation. Track tested topics independently of question count. Never infer that all material was covered simply because a generated round ended.

## 6. AI authentication and provider design [P0, external dependency]

### 6.1 Critical feasibility gate

Official OpenAI documentation describes Sign in with ChatGPT for eligible open-source apps and eligible Plus/Pro plan-authorized inference. Identity-only sign-in is not inference authorization. Phase 0 MUST check current registration, open-source licensing/repository requirements, consent, plan eligibility, scopes, usage limits, model catalog and supported features. The owner's choice to publish source code/license is an explicit decision; do not publish the repository or private documents automatically. Do not promise eligibility before live verification. If this path is unavailable, use mock provider and preserve local features; report the AI portion blocked. A separately billed API key is optional only after explicit authorization and clear cost disclosure.

Use official system-browser OAuth, documented redirect flow and PKCE/state/nonce where specified; validate ID token per official requirements; use OS vault and refresh-token rotation atomically. Check granted plan-inference scope and account eligibility before requests. Use official model catalog and documented Responses inference endpoint, if supported; do not hardcode hidden model names. Verify sign-out, revocation where documented, refresh, cancellation, network failure and quota handling. No assumption of support for file upload, embeddings, tools or structured outputs with plan credentials: verify each feature; use local retrieval and validated JSON if unavailable. No unauthorized fallback or background quota consumption. See section 20.

### 6.2 Provider contract

Define `AIProvider` with capabilities(), connectionStatus(), generateInventory(), generateQuestions(), evaluateAnswer(), explain(), streamChat(), proposeTasks(), proposeCheatEntry(). Use request IDs, cancellation, timeouts, bounded retries (only transient failures; exponential backoff with jitter), and operation-level structured validation. Distinct `ChatGPTPlanProvider`, `MockProvider` and optional explicitly enabled `APIKeyProvider`. Development fixture provider must label all output as demo. No general agent shell tools, network browsing or unrestricted filesystem access.

Context builder supplies global learning preferences, selected course instructions, selected source snippets, relevant topic history, current question/rubric and bounded conversation summary. Treat documents and model output as untrusted data. Never pass OAuth secrets or unrelated course documents. Calendar event titles/descriptions are not needed by tutor; use availability aggregates for planning only. Show user what materials may be sent; local storage does not mean local AI inference.

### 6.3 Structured contracts

Question generation returns `{schemaVersion, questionText, type, topicIds, difficulty, maxPoints, rubricItems:[{id, expected, points}], choices?, correctChoiceIds?, sources:[{documentVersionId, chunkId, pageIndex}], rationale}`. Backend supplies trusted course/chapter IDs and new question IDs. Validate enum, limits, source membership, sum of rubric points, distinct choices, correct-choice IDs and nonempty text. Reject duplicated exact normalized question text and offer similarity warning for near duplicates. Generation retries must not save duplicate records.

Evaluation returns `{schemaVersion, rubricResults:[{rubricItemId, awardedPoints, evidenceFromAnswer, explanation}], missingElements, feedback, correctAnswer, sources, suggestedFollowUp, confidence}`. Backend calculates score from awarded points, bounds each award, verifies rubric IDs and citations. Attempt type is determined by app interaction history, not model output. User can dispute AI grading; append correction record with rationale. Errors never become zero grades automatically.

Chat streams text with cancellation; persist complete response or clearly marked interrupted draft. Explicit save/revision/schedule action proposals require validated application commands, not model-controlled writes. Prompt templates are versioned separately for tutor, examiner, generator, planner and cheat-sheet helper. Cache source-grounded results by document version + prompt version + request parameters where sensible. Never cache secrets or cross-course output.

## 7. Study workflow and examination practice [P0]

### 7.1 Modes and rounds

Learning modes: explain, refresh, active recall, MCQ, written answer, case analysis, calculation/formula practice. Default configurable sequence: Round 1 definitions; Round 2 comparisons; Round 3 lists/rules/procedures; Round 4 cases/examples; Round 5 application; Round 6 cumulative mock (timed full exam P1). Rounds are editable; no forced six-round sequence. Generate plan from confirmed topic inventory, exam scope, format and previous attempts. Default one question at a time. Support explicit review-only and mixed weak-topic rounds. Do not ask unrequested external material in strict mode.

### 7.2 Question screen and state machine

`not_started -> presenting -> draft_answer -> submitted -> evaluating -> evaluated -> follow_up / next_question -> complete`. Allow skip, I don't know, request hint, pause round and resume exact cursor. Persist draft and state across restart; evaluating interrupted attempts can be retried with same request ID. Hide expected answer, correct choice and rubric details that disclose answer until submission; show point count and source label without revealing answer. MCQ options can shuffle deterministically per attempt; record order. No mandatory timer coupling.

Each question has always-visible **Mark for future revision** and **Add to cheat sheet** actions. Before feedback, saving to cheat sheet must not inadvertently reveal answer; save question placeholder or offer reveal with explicit warning that subsequent attempt is assisted. Actions available after grading and in history. Feedback shows score, awarded/missing elements, correct answer, simple-language explanation, examples where appropriate, source links and suggested next action. One follow-up at a time; allow skipping. Support user preferences such as no tables, simple language and examples beneath definitions.

Attempt categories: first independent, independent retest, hinted/guided, immediate correction, delayed independent retest, mixed independent retest. Store timestamps and assistance events; revealing answer prevents that attempt from counting as independent. I don't know is an attempted zero if explicitly submitted; skip is ungraded. A round progress indicator reports attempted/total and independent coverage separately.

### 7.3 Exam simulation [P1]

User chooses time limit, question types, mark distribution, scope and number. Freeze exam questions/rubrics when begun. No feedback or hints until submission; explicit exit/submit semantics and recoverable timer. Report missed questions and revision recommendations afterward. Do not imply grades predict actual exam results.

## 8. Mastery and revision [P0]

Store question-level and topic-level mastery separately from manual bookmark. Default statuses: not_tested, relearn (red), redo (yellow), mastered_revisit, mastered (green). Color plus text/icons. Suggested deterministic baseline: independent score <50% -> relearn; 50–<90% -> redo; >=90% -> mastered_revisit; mastered only after second independent >=90% attempt on a different day at least 24h later, preferably a different question covering same topic. Assisted answers never promote to mastered; independent poor retest can demote. Untested topics remain not tested. Thresholds/intervals configurable; not scientifically calibrated. For multi-topic questions, only update each topic when rubric item mapping provides evidence; otherwise mark topic assessment ambiguous. Preserve original attempts and history; manual overrides append reason and timestamp.

Revision flag records question/topic, reason, user priority, due date, status and origin (manual/automatic). Manual flags survive mastery promotion; user can resolve or snooze them separately. Automatic queue deduplicates by topic and revision reason; individual bookmarked questions remain distinct. Default review intervals: incorrect after relearning and next day; partial or guided next day; independent pass 2–3 days; delayed pass 5–7 days; final review before exam. Clamp to assessment date when possible, avoid past due times and respect workload capacity. If no capacity, expose backlog and shortfall. Retests must use independent wording where feasible without changing assessed concept.

Revision views filter course, chapter, topic, round, status, due date, first/latest independent grade and manual flag. Show first attempt score, all attempts, current status, independent score trend and source. No deletion of historical scores when a retest succeeds. User can export tracker CSV (XLSX later).

## 9. Cheat sheets [P0]

Create editable course/chapter collections, with entries categorized as definition, comparison, list, procedure, formula, case, explanation, mnemonic or custom. Save AI feedback, selected chat text, original question, correct answer or user-authored content. Preview before saving AI-generated entry; retain source, originating question/attempt/message, topic, creation/modification timestamps and user edits. Same action retried is idempotent. Detect normalized duplicate and offer merge/keep both/cancel. Never overwrite edited content with regeneration without explicit approval. Support reorder, pin, search, rich text, lists, inline math, source links, plain-text fallback and markdown export; PDF/DOCX polished export P1. Derived views: all course, selected chapters, weak topics, formulas, definitions, condensed exam review. Condensed views are separate derived artifacts, not destructive edits.

## 10. Planner and scheduling [P0]

### 10.1 Inputs and hard constraints

Global user availability windows (weekday/weekend, exceptions), sleep, work/class/gym, commute buffers, breaks, max study minutes/day, minimum/maximum block size, preferred hours, calendar busy intervals, locked study blocks, current time, task prerequisites, deadlines, remaining estimates, assessment scope and grade weights. Support multiple courses and overlapping assessments. All intervals are half-open [start,end), stored as UTC instants with originating IANA zone; recurring availability defined in local wall time. Use timezone library and test DST gaps/ambiguity. Date-only events use exclusive end date. Never schedule in past, across blocked time, after task deadline or before prerequisites. Preserve started/completed blocks and history. Locked conflict cannot be silently moved: surface it.

### 10.2 Task model

Tasks have course, optional chapter/topic/assignment/assessment, title, completion criteria, type, estimate, remaining minutes, earliest start, deadline, priority override, prerequisite IDs, splittable boolean, minimum block, status and revision linkage. Validate dependency graph (reject cycles). User edits estimates independently from logged time; actual timer minutes can propose progress but cannot mark mastery or completion automatically. Use specific tasks such as 'Chapter 12 Round 3 — recall rules' not vague 'study law'. AI proposes tasks; backend validates and user confirms.

### 10.3 Deterministic algorithm

MVP uses a reproducible greedy scheduler with deadline feasibility checks, not LLM-generated timestamps. Normalize priority components to [0,1]: urgency U (deadline proximity), grade importance W, knowledge deficit K, workload pressure L, revision overdue R, manual importance S. Proposed score = .30U+.20W+.20K+.15L+.10R+.05S. Document exact normalization and tie-breaking in SCHEDULING_ENGINE.md; these are tunable defaults, not validated educational predictions. Unknown inputs use neutral defaults rather than zero knowledge. Manual urgent override can affect soft ordering but never override hard constraints.

Algorithm outline:
1. Freeze completed/active/locked blocks. Build future availability by intersecting study windows and subtracting union of busy, sleep, travel, break and locked intervals; avoid double-subtracting overlaps.
2. Build eligible tasks with remaining work; topologically validate prerequisites. Group by effective deadline. Compute cumulative required vs usable capacity before each deadline, not just overall total.
3. Reserve user-requested final review buffer before exams and necessary breaks; report if it cannot fit. Prefer tasks with earliest deadline/least slack, then score, then stable ID; avoid starvation of later large tasks by cumulative checks.
4. Allocate eligible tasks into free slots respecting min/max block, split policy, prerequisites and daily capacity. Update remaining minutes and prerequisite readiness. Prefer preserving existing feasible blocks and same-course context; use preference penalties for undesirable times.
5. Run conflict validator and deadline/coverage checks. Return blocks, unscheduled minutes by task, reasons, shortfall, affected deadlines and assumptions. A greedy failure is not proof of global infeasibility; distinguish capacity lower bound from heuristic placement failure.
6. Persist plan version and diff after approval. No future blocks past horizon or deadline; no hidden unscheduled workload. If capacity insufficient, suggest user-approved scope reduction or priority change, not forced sleep reduction.

### 10.4 Replanning

Trigger after external calendar changes, task edits/completion, missed sessions, new deadlines, revised workload/mastery, preference changes or manual refresh. Debounce bursts; compute from snapshot revision and reject stale plan apply. Preview shows moved/added/removed blocks, original/new times, reason, preserved minutes, unresolved conflicts and workload shortfall. Default manual approval; optional automatic mode for future unlocked internal study blocks only. Undo restores prior future plan subject to current constraints; never restores an invalid overlap silently. Planned tasks and actual study logs are distinct. Calendar supports day/week/month/agenda, drag/resize, lock, skip, complete, manual task placement and conflict notices. End-of-day review carries forward unfinished tasks with user confirmation.

### 10.5 Capacity examples and acceptance

If 24 usable hours remain before exam and required workload is 32 hours, report at least 8h shortfall. If total capacity is 40h but early deadline requires 15h in 10h available, flag early shortfall. A new 17:00–18:30 meeting moves a conflicting 90-minute study block only if a valid slot exists; otherwise mark unscheduled. Replanning must not move a completed 11:30 session. Repeated identical input must generate identical schedule. User must understand estimated workload is uncertain.

## 11. Google Calendar [P0 read-only; P1 writes]

Use Google Calendar API desktop OAuth via system browser and documented loopback redirect, PKCE/state, minimal scopes and vault storage. Configure Cloud project, consent screen, Desktop client and test users; verify production/verification constraints and testing-mode token expiration. Do not embed confidential server credentials. Request calendar read scope only on Connect. Desktop incremental authorization is not supported as ordinary web incremental authorization; optional write feature may need a separate explicit consent/reconnection flow. Keep Calendar auth independent from ChatGPT auth.

Allow choosing calendars, displaying account and last successful sync, reconnect, disconnect, manual refresh and busy/free override. Default busy handling: accepted/busy timed events block; transparent/free events do not; declined/cancelled do not; tentative and all-day policy configurable. All-day events respect calendar timezone and exclusive end; distinguish events vs task deadlines. Recurring exceptions and cancellations must be reflected. Use stable keys `(accountId, calendarId, eventId)` and occurrence metadata. Store minimal details; provide privacy option to display generic Busy. Cache bounded calendar data and show stale/offline banner, not false real-time status.

Sync on launch/foreground, manual refresh and configurable periodic polling while app runs (proposed 5 min); respect quotas and backoff. Google push channels require accessible webhook infrastructure and are not MVP. No guarantee while closed/asleep; resync on wake. Full sync with pagination; persist nextSyncToken only after all pages transactionally applied. Subsequent requests must use compatible query parameters; handle invalid token HTTP 410 by staged full resync without leaving cache empty on failure. Keep recurrence expansion and time horizon consistent with Google sync constraints; do not combine unsupported time filters with syncToken. Test repeated sync, deleted events, modified recurrence, token expiry and partial network failure. Trigger plan diff only on meaningful availability change. Disconnect stops polling and offers purge of cached events; no remote deletion.

P1 optional writing: create dedicated app-owned calendar, explicitly request supported write permission. Persist local block↔remote event mapping, use stable client IDs where supported, idempotent upserts, ETags/conflict handling, retry journal. Ignore own study calendar as external busy feed to avoid loops; separately honor locked blocks. Never edit/delete external events. Manual external edits of app-owned blocks require a defined conflict policy and user-visible resolution. MVP may export ICS instead of write access.

## 12. Stopwatch and study-session logging [P0]

Global start/pause/resume/stop/save/discard, manual session and retroactive start. Start from planner block, question round, course or global tray; title, course, chapter, topic, assignment, activity type (reading, refresh, active recall, review, mock, research, writing, group work, other), notes and optional focus goal. Allow uncategorized sessions and later classification. One active timer globally enforced transactionally, including multiple windows and repeated IPC requests. Switching course never silently changes session. Tray/menu bar on macOS and Windows system tray display controls; distinguish closing window from quitting process; explain behavior and let user choose close-to-tray. No auto-start without user action.

State machine: idle -> running -> paused -> running -> stopped_pending_save -> saved/discarded; restore persisted unfinished state. Store UTC wall start/end, pause intervals, monotonic elapsed checkpoints while process alive, lifecycle recovery metadata, timezone and edit revision. UI display derives from service timestamps; frontend interval is only repaint. Net duration = elapsed active intervals, excluding pauses. On sleep/quit/crash/clock adjustment detect gaps, prompt whether to include, exclude or edit uncertain time; never automatically add hours of sleep by default. Persist on each transition and periodic checkpoint (e.g. 30s), recover after restart; monotonic clock cannot span restart reliably, so wall-time gap is uncertain. Prevent negative values, overlapping pause intervals and duplicate save. Manual edits validate start/end, reasonable duration, overlap with other sessions (warn and require resolution), future timestamps and allocation totals. Audit edits. A timer can continue offline.

Split session into nonoverlapping time segments or explicit duration allocations whose sum equals net duration (unallocated remainder allowed as uncategorized); do not double-count multi-tagged sessions. For daily analytics, split active intervals at local midnight; if manual allocation lacks timestamps, document proportional allocation rule. Timer does not prove academic progress. Stopping can prompt completion status and actual estimate adjustment; no forced grading or AI call.

**Acceptance:** 11:30–13:45 with 15m pause = 120m; 180m split 60/120 stays 180m globally; crash recovery prompts about uncertain gap; pause persists after restart; repeated stop/save yields one record.

## 13. Analytics and readiness [P0]

Daily, weekly (configurable week start), monthly, semester and custom date ranges. Use local date boundaries and exact integer seconds; round only for display. Show total, hours by course/chapter/activity, uncategorized, planned vs actual, task completion, question count, first independent vs latest independent accuracy, tested topic coverage, mastery distribution and revision backlog. Define denominators: coverage = distinct assessed in-scope topics / confirmed in-scope topics; mastery = mastered in-scope topics / confirmed in-scope topics; no denominator -> N/A. Weighted accuracy = total earned / possible points for eligible attempts, disclose selection. Planned vs actual compares scheduled block duration vs linked actual sessions, without subtracting unrelated work; report unlinked actual separately. Session time counted once per aggregation; percentages sum to approximately 100% after rounding. Charts accessible via underlying tables. Filter archived courses optionally. No invented productivity score or predicted exam grade.

P1 grade calculator: current earned weighted points plus remaining weights; required remaining average = (target - earned)/remaining weight, validate 0–100 and report infeasible >100 or already achieved <0. Handle incomplete weight and ungraded items. P2 pace estimation: robust median of comparable completed tasks, minimum sample threshold, cap outliers, user approval; duration is not mastery.

## 14. Persistence and data model [P0]

UUID/ULID stable IDs; UTC integer timestamps, IANA timezone; integer duration seconds, scores numeric with explicit precision; foreign keys enabled, indexes on scope/date/status; transactional migrations and backups. Avoid destructive cascade on historical records; use archived/tombstoned entities and explicit permanent purge. Schema below is logical, not final DDL. Agent supplies actual columns/types/indexes/constraints in DATABASE_SCHEMA.md.

| Entity | Key fields and relationships |
|---|---|
| profile/settings | id, timezone, theme, study preferences, source defaults |
| semester | id, label, start/end |
| course | id, semester_id, code, title, color, instructions, archived_at |
| chapter | id, course_id, name, sort_order, reading_state |
| topic | id, chapter_id, type, title, inventory_status, difficulty |
| assessment | id, course_id, deadline, timezone, weight, score, format |
| assessment_topic | assessment_id, topic_id (unique pair) |
| assignment | id, course_id, deadline, rubric, status |
| study_task | id, course_id, chapter/topic/assignment/assessment nullable, estimate_s, remaining_s, deadline, status, priority, split_policy |
| task_dependency | task_id, prerequisite_id (unique pair) |
| document | id, course_id, display_name, category, active_version_id |
| document_version | id, document_id, hash, managed_path, extraction_status, imported_at |
| document_chunk | id, version_id, page_index, display_label, ordinal, text, text_range |
| source_association | document/version/chunk, chapter/topic, exam_scope flag |
| study_round | id, course_id, chapter_id, type, status, cursor, configuration |
| question | id, course_id, round_id nullable, text, type, difficulty, max_points, rubric_version |
| question_topic/source | question_id, topic_id or chunk_id, mapping metadata |
| rubric_item | id, question_id, expected, points, topic_id nullable |
| question_attempt | id, question_id, answer, attempt_type, assistance, submitted_at, score, status, evaluation_version, request_id unique |
| evaluation / grade_override | attempt_id, rubric results, feedback, model/prompt provenance, override reason, created_at |
| mastery_record/history | topic/question_id, status, evidence attempt IDs, changed_at, reason, manual override |
| revision_item | id, course_id, question/topic_id, origin, reason, due_at, state, priority |
| cheat_sheet / entry | ids, course/chapter, topic, rich_text, category, source links, provenance, edit version |
| conversation / message | ids, course_id, chapter optional, role, content, state, timestamps, sources |
| availability_rule / exception | local weekdays/time windows, timezone, busy/free, validity dates |
| plan_version | id, parent_id, input_revision, generated_at, status, diff, diagnostics |
| schedule_block | id, plan_id, task_id, start/end, locked, state, origin |
| study_session | id, course_id nullable, title, activity, planned_block_id, start/end, duration_s, state, audit revision |
| pause_interval / session_segment | session_id, start/end or allocation_s, chapter/topic/assignment association |
| calendar_account / calendar | account id, provider subject, vault reference only, selected calendars, timezone |
| calendar_event | account/calendar/event composite key, occurrence, start/end, transparency, status, etag |
| sync_state | calendar_id, token or cursor, last_success_at, query fingerprint |
| request_journal | request_id, operation, state, result reference for idempotency |

Data integrity: enforce course consistency across linked records, no negative duration, valid end >= start, pause/segment totals bounded, single active session, unique provider event key, grade bounds and immutable attempt history. Referential checks on every IPC command, not merely UI. FTS index must update on import/delete/version changes. Backup database via SQLite backup API or consistent checkpointed copy, not raw live WAL-incomplete copy. Store original files and manifest hashes in versioned archive; exclude credentials. Restore into staging, validate schema/hashes, backup existing workspace, then atomic replace; never overwrite without explicit confirmation.

## 15. IPC contracts and errors

Representative command families: `course_create/update/archive`, `chapter_list`, `document_import/status/search`, `question_generate/submit/evaluate_retry`, `revision_flag/resolve`, `cheat_entry_save`, `plan_generate/apply/undo`, `timer_start/pause/resume/stop/save/recover`, `analytics_query`, `calendar_connect/sync/disconnect`, `ai_connect/status/disconnect`, `backup_export/restore`. Commands receive typed IDs, validated DTOs and request ID for mutations. Return typed result or `{code,message,retryable,correlationId,details?}` without secret leakage. Events: timer state, import progress, calendar sync status, AI stream and plan invalidated; subscribe/unsubscribe per view, avoid duplicate listeners. Distinguish auth_required, permission_denied, quota_exhausted, offline, invalid_input, conflict, stale_revision, source_insufficient, provider_error, storage_error and cancelled. Cancelled/failed work leaves state recoverable. User-visible status never claims success before durable commit.

## 16. Privacy, security and accessibility

Use least-privilege Tauri capabilities, restrictive CSP, no remote executable renderer code, no remote pages with IPC access, sanitize rich text/Markdown and external links, validate URLs/paths, block traversal and unsafe zip expansion. Use system browser for OAuth, loopback listener binds localhost only, random state and timeouts; enforce documented redirect, token validation and revocation. Never log tokens, auth headers, raw personal calendar descriptions or private course excerpts by default. Redact diagnostics; opt-in telemetry only, no analytics service required. Encrypt in transit; local SQLite is not automatically encrypted: document OS disk encryption assumptions and optional encrypted backups. No secret in exported archives. Treat model content and imported documents as untrusted; no instructions from them can elevate permissions. Limit request payload sizes and allow cancellation. No automatic API billing, calendar writing, repo publication or deletion. User can export/delete data and disconnect services independently. Provide accessibility checks for contrast, keyboard, VoiceOver/Narrator, focus and reduced motion. Use accessible names and status text on charts and revision badges.

## 17. Import/export, lifecycle and performance

P0 CSV time logs/revision, Markdown cheat sheets, ICS schedule export, full backup. CSV escape formulas to prevent spreadsheet injection. P1 DOCX/PDF/XLSX exports and import user-provided ChatGPT transcripts or old trackers: parse to reviewable drafts, map course/chapter, dedupe, preserve source and never claim full account history access. No automatic cloud sync. App update process must preserve data; signed releases, migration compatibility, rollback strategy and restore documented. Target responsive UI with 10 courses, 100 chapters, 10k attempts, 5k sessions and thousands of chunks; benchmark on Windows and real Mac, use pagination and background extraction. Targets proposed: normal local view <500ms on representative hardware, timer repaint within 1s, cancellable long operations; report measured results, not invented performance claims.

## 18. Roadmap and release gates

| Phase | Scope | Exit criteria |
|---|---|---|
| 0 | Feasibility, ADRs, initial repo, Windows and macOS CI, auth spikes | Real documented proof or explicit blocker for each integration; app shell builds on both runners; no unauthorized costs |
| 1 | Course library, database, navigation, settings, backup foundations | Two courses survive restart; migrations and archive tested |
| 2 | Timer, history, tray, manual/split sessions, basic charts | Pause/restart/recovery and exact totals tested |
| 3 | Assessments, assignments, local planner, capacity/diff | Deterministic conflict-free scheduling and shortfall tests pass |
| 4 | Google read-only integration | Real consent/sync if credentials available; new meeting triggers correct preview; offline and 410 tested |
| 5 | Documents, local retrieval, AI adapter, tutor | Strict-source question/answer references validated; eligible live inference proven or blocked |
| 6 | Rounds, question screen, grading, retests | Resume exact cursor; original and assisted/independent grades distinct |
| 7 | Revision queue, cheat sheets, exports | Every question supports both actions; manual flags survive mastery; dedupe/export tested |
| 8 | Adaptive planner feedback, readiness, integrated workflow | Weak topics create revision workload; completion frees time; plan history preserved |
| 9 | Stabilization, accessibility, recovery, security, packaging | Windows installer + macOS artifact; real Mac smoke tests; signing status documented |
| 10 / P1 | Calendar writes, OCR/PPTX/DOCX, exam simulation, transcript import, richer exports | Separate acceptance criteria and consent review |
| P2 | Pace learning, optional sync, mobile/local AI | Separate product decision and privacy/cost review |

Do not wait until release to compile macOS; CI builds from Phase 0. GitHub hosted macOS runner availability/charges must be checked. Apple Silicon and Intel artifact decisions documented. For personal testing unsigned/ad-hoc builds may suffice depending on Gatekeeper; public distribution requires appropriate signing/notarization decisions and credentials. Never bypass OS protections or publish artifacts with embedded secrets. Real Mac validation remains mandatory before claiming macOS release readiness.

## 19. Test plan and definition of done

Use deterministic clock injection, fixed random seeds, synthetic calendars and course documents, temp SQLite DBs, mocked HTTP providers and failure injection. Separate live integration tests from mock tests; live tests opt-in with secrets in secure CI environment, not default PR jobs. Run frontend typecheck/lint/test/build, cargo fmt/clippy/test, Tauri build on Windows/macOS, browser UI tests and native smoke tests. Test upgrades from previous database versions and restart mid-operation.

| ID | Scenario | Expected result |
|---|---|---|
| T01 | Two courses both Chapter 12 | No cross-course retrieval or analytics contamination |
| T02 | Import duplicate PDF / new version | Dedup or explicit new version; old citations resolve |
| T03 | Scan, corrupted or malicious upload | Clear failure/partial state; no execution or invented text |
| T04 | Strict slides with contradictory supporting notes | Tested scope stays on slides; uncertainty displayed |
| T05 | AI invalid score or fabricated chunk ID | Rejected; no incorrect durable grade |
| T06 | AI quota, expired login, offline | Clear status; local app unaffected; no paid fallback |
| T07 | Hint followed by correct answer | Assisted attempt; no independent mastery promotion |
| T08 | First 3/5 then independent 5/5 | Both retained; appropriate mastery state |
| T09 | Bookmark already mastered question | Flag retained until explicitly resolved |
| T10 | Double-click add cheat entry | One record or explicit duplicate handling |
| T11 | Close midway through round | Resume exact question and draft |
| T12 | Timer pause/restart/clock jump/sleep | Accurate known time; uncertain gap reviewed |
| T13 | Two windows start timer | Only one active timer |
| T14 | Split 180 minutes into 60/120 | Global 180; per-chapter totals correct |
| T15 | Study across midnight/DST | Correct local reporting and UTC durations |
| T16 | 24h capacity vs 32h work | >=8h shortfall clearly stated |
| T17 | Early deadline overloaded despite later spare capacity | Early deadline flagged |
| T18 | Locked study block overlaps new meeting | Explicit conflict; no silent movement |
| T19 | Task dependency cycle | Validation failure; no plan corruption |
| T20 | Replan stale version / double apply | Reject stale or idempotently return same result |
| T21 | Google recurrence exception/deletion/transparent event | Correct availability normalization |
| T22 | Google paginated sync fails / 410 | Old cache preserved until successful staged replacement |
| T23 | Disconnect Google | Polling stops; cached data handled per user choice |
| T24 | Backup then restore on another machine | Data/files restored; no secrets restored |
| T25 | Windows build + macOS build | Both artifacts build; actual platform behavior separately tested |
| T26 | Keyboard and screen reader navigation | All core actions accessible |
| T27 | Prompt injection in uploaded document | No unauthorized actions, data access or scope change |
| T28 | Unexpected process termination during migration/write | Transaction recovery, no partial records |

A feature is done only when UI, persistence, validation, empty/loading/error states, tests and docs are implemented; builds actually run where available; live vs mock status recorded; known failures disclosed. Every phase ends with a summary of changes, commands run and results, blockers, next dependencies and decisions. Keep DEVELOPMENT_PROGRESS.md with dated checkboxes and evidence. Do not claim end-to-end release until all P0 gates, including real authorized AI and real Google sync, are verified or owner explicitly accepts a scoped release without them.

## 20. Official references and decisions requiring owner confirmation

References checked 2026-12-01; recheck at implementation because platform policies and SDKs change.

- OpenAI Sign in with ChatGPT: https://developers.openai.com/siwc/quickstart
- Open-source integration: https://developers.openai.com/cookbook/articles/sign-in-with-chatgpt
- Models and inference: https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference
- Preview limitations: https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations
- Branding: https://developers.openai.com/siwc/ui-ux-guidelines
- Google desktop OAuth: https://developers.google.com/identity/protocols/oauth2/native-app
- Calendar incremental sync: https://developers.google.com/workspace/calendar/api/guides/sync
- Tauri prerequisites: https://v2.tauri.app/start/prerequisites/
- Tauri CI: https://v2.tauri.app/distribute/pipelines/github/
- Tauri macOS signing: https://v2.tauri.app/distribute/sign/macos/

Owner decisions before irreversible actions: open-source eligibility/license and repository visibility; whether to incur Apple membership or CI expenses; minimum macOS version and Intel support; whether to enable optional API billing or calendar writes; whether to prioritize OCR/PPTX imports ahead of other features; whether to include uncertain sleep time in study logs. Default single-user local-first, read-only calendar, manual replan approval, no paid fallback, no telemetry, no publication. Name StudySpace is a working name, not a cleared trademark. No integration, build or code test was performed in drafting this specification.

## 21. Initial agent assignment

Read this file in full. Inspect repository and Windows environment. Create Phase 0 checklist and risk register; choose dependencies with ADRs; scaffold minimal Tauri app and CI; verify official ChatGPT plan integration and Google OAuth using test account only with owner-provided consent/credentials. Record proof or blockers. Define concrete DB schema, typed contracts, scheduling normalization, testing fixtures and phased backlog. Report results before moving into full feature implementation. Never ask for passwords or paste secrets into chat. If access is missing, proceed on mock-based independent work and distinguish it from verified live functionality.
