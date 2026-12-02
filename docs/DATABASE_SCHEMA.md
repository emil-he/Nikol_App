# StudySpace — Database Schema

**Engine:** SQLite (bundled via rusqlite 0.40.2, FTS5 enabled). **Schema version:** 1 (`src-tauri/migrations/0001_initial.sql`). **Status:** implemented; migrated and constraint-tested by `persistence::db::tests`.

## 1. Conventions

| Topic | Rule |
|---|---|
| IDs | `TEXT` UUIDv7 (time-ordered); never reused; stable when names change |
| Instants | `INTEGER` ms since Unix epoch, UTC, suffix `_at` |
| Local dates | `TEXT 'YYYY-MM-DD'`; local times `INTEGER` minutes after midnight + IANA `timezone` column |
| Durations | `INTEGER` seconds, suffix `_s`; never negative (CHECK) |
| Booleans | `INTEGER` 0/1 |
| Scores / weights | `REAL`; bounds enforced by CHECK and re-validated in services |
| JSON | `TEXT` columns suffixed `_json`, always validated by a Rust type before write |
| Deletion | **archive** (`archived_at`, reversible, hidden from default views/planning) → **tombstone** (`deleted_at`/`purged_at`, references kept, marked unavailable) → **purge** (explicit, previewed, confirmed). No `ON DELETE CASCADE` anywhere. |
| Connection | `foreign_keys=ON`, `journal_mode=WAL`, `synchronous=NORMAL`, `busy_timeout=5000` |

## 2. Tables

### Meta and settings

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `app_meta` | Key/value meta (e.g. `planning_revision`, `planning_revision_reason`) | `key` PK |
| `settings` | Single-row profile + preferences | `id = 1` CHECK; `timezone`; `theme ∈ {system,light,dark}`; `week_start 1–7`; `landing_page ∈ {overview,courses}`; `onboarding_completed_at`; `preferences_json` (Rust `Preferences`, validated) |
| `semester` | Academic terms | `label` non-empty; `end_date ≥ start_date` |

### Courses and knowledge inventory

| Table | Purpose | Key columns / constraints / indexes |
|---|---|---|
| `course` | Isolated course workspace | `code`, `title` non-empty; `color ∈` 10 palette keys; `source_policy ∈ {strict,exam_only,general}`; `pinned`, `is_example`, `last_opened_at`, `archived_at`; `ix_course_archived` |
| `chapter` | Chapters/lessons | `course_id` FK; `sort_order`; `reading_state ∈ {unread,in_progress,read}` (independent of mastery); `ix_chapter_course(course_id, sort_order)` |
| `topic` | Topic inventory | `course_id` FK, `chapter_id` FK nullable; `concept_type` (11 values); `scope ∈ {in_scope,out_of_scope,unknown}`; `difficulty 1–5`; `inventory_status ∈ {proposed,confirmed,rejected}`; `origin ∈ {manual,ai,demo}`; `ix_topic_course` |
| `topic_source` | Evidence links topic ↔ chunk | PK `(topic_id, chunk_id)` |

### Assessments, assignments, tasks

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `assessment` | Exams, quizzes, deadlines | `due_at` (resolved instant) always set; `date_only` ⇒ `due_date` **and** `cutoff_minute` required (CHECK) — date-only deadlines are never silently midnight; `weight 0–100`; `score ≥ 0`, `max_score > 0`; `scope_all`; `final_review_minutes ≥ 0`; `status ∈ {upcoming,done,cancelled}`; `ix_assessment_course_due` |
| `assessment_chapter` / `assessment_topic` | Scope subsets (e.g. 4 of 12 chapters) | composite PKs |
| `assignment` | Assignments | `due_at`, date-only fields as above; `estimate_s ≥ 0`; `status` ∈ 8 task statuses |
| `study_task` | Schedulable units of work | `course_id` FK + optional chapter/topic/assignment/assessment/revision links; `task_type`; `estimate_s`, `remaining_s ≥ 0`; `earliest_start_at < deadline_at`; `importance 0–1`; `splittable`, `min_block_s > 0`; `status`; `origin ∈ {manual,ai,revision,system}`; indexes on `(course_id,status)`, `deadline_at` |
| `task_dependency` | Prerequisites | PK `(task_id, prerequisite_id)`; `task_id ≠ prerequisite_id`; cycles rejected in service code |

### Documents and retrieval

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `document` | Logical document in a course | `category ∈ {exam_slides,lecture_slides,textbook,notes,rubric,past_exam,other}`; `examinable`; `retrieval_enabled`; `active_version_id`; `deleted_at` (tombstone) |
| `document_chapter` | Chapter association | composite PK |
| `document_version` | Immutable imported version | `content_hash` (sha256), `version_no` (UNIQUE per document); `managed_path` (relative, NULL after purge); `extraction_status ∈ {queued,extracting,indexing,ready,partial,failed,cancelled}`; `scan_suspected`; `ix_docver_course_hash(course_id, content_hash)` for in-course dedupe |
| `document_chunk` | Page/slide-anchored text chunks | `page_index ≥ 0` (physical) + `display_label` (printed label) stored separately; `ordinal`; `char_start ≤ char_end`; `token_estimate`; `quality ∈ {ok,low_text,garbled}` |
| `chunk_fts` (FTS5) | Lexical search | `text` indexed; `chunk_id, course_id, version_id` UNINDEXED; tokenizer `porter unicode61 remove_diacritics 2`. Maintained transactionally by services on import/delete/version change; queries filter by `course_id` before ranking |

### Practice

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `study_round` | A round (definitions…mock, review, mixed weak, custom) | `round_type`; `status ∈ {not_started,in_progress,paused,complete}`; `config_json`; `cursor_question_id` (exact resume) |
| `question` | Generated or manual question | `qtype ∈ {written,mcq,case,calculation}`; `max_points > 0`; `choices_json`, `correct_choice_ids_json` (never sent before submission); `normalized_text`; provenance (`origin`, `provider`, `model`, `prompt_version`, `generation_request_id`); **`ux_question_course_text` UNIQUE(course_id, normalized_text) WHERE archived_at IS NULL** |
| `question_topic` / `question_source` | Topic mapping; citations (`chunk_id`, `document_version_id`, `page_index`) | composite PKs, FKs to chunks/versions |
| `rubric_item` | Marking rubric | `points > 0`; optional `topic_id` (enables per-topic mastery evidence) |
| `question_state` | Interaction cursor per question | `state` (spec §7.2 state machine), `draft_answer`, `draft_choice_ids_json`, `choice_order_json`, `hint_used`, `answer_revealed` |
| `question_attempt` | Immutable attempt record | `attempt_type ∈ {first_independent, independent_retest, delayed_independent_retest, mixed_independent_retest, hinted, immediate_correction, i_dont_know}`; `independent`; `assistance_json`; `status ∈ {submitted,evaluating,evaluated,failed,cancelled}`; `0 ≤ score ≤ max_points`; **`request_id` UNIQUE** (retries never duplicate); failures keep `score NULL` (never auto-zero) |
| `evaluation` | One evaluation per attempt | `attempt_id` UNIQUE; rubric results, missing elements, feedback, correct answer, simple explanation, example, sources; `confidence ∈ {low,medium,high}`; provider/model/prompt provenance; `is_demo` |
| `grade_override` | User dispute/correction (append-only) | `new_score ≥ 0`, `reason` non-empty |

### Mastery and revision

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `mastery_record` | Current status per topic **and** per question (separate from bookmarks) | PK `(subject_kind, subject_id)`; `status ∈ {not_tested,relearn,redo,mastered_revisit,mastered}`; `ambiguous`; evidence attempt ids; first/latest independent ratio; `manual_override` |
| `mastery_history` | Append-only status changes | reason, `attempt_id`, `manual`, `changed_at` |
| `revision_item` | Revision queue | `origin ∈ {manual,automatic}`; `reason ∈ {flagged,incorrect,partial,guided,scheduled_review,final_review}`; `priority 1–3`; `state ∈ {open,snoozed,resolved}`; needs question or topic. **`ux_revision_auto_topic` UNIQUE(topic_id, reason) WHERE automatic, unresolved, topic-only** (auto queue dedupe). **`ux_revision_manual_question` UNIQUE(question_id) WHERE manual, unresolved** (one open flag per question; flags survive mastery promotion until resolved) |

### Cheat sheets and tutor

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `cheat_sheet` | Course/chapter collection (one default sheet created with each course) | `title` non-empty |
| `cheat_entry` | Entry | `category` (9 values); `body_html` (sanitized on write) + `body_text` fallback; `normalized_key` (duplicate detection); provenance (`origin`, question/attempt/message ids, `is_demo`); `edited`, `edit_version`; **`request_id` UNIQUE** (idempotent save) |
| `conversation` / `message` | Course-scoped tutor threads | `message.state ∈ {complete,streaming,interrupted,failed}`; `sources_json`; provider/model; `is_demo` |

### Availability and planning

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `availability_rule` | Recurring local-time windows | `kind ∈ {study_window,sleep,commute,work,class,gym,break,other_busy}`; `weekdays` bitmask 1–127 (bit 0 = Monday); `start_minute 0–1439`, `end_minute 1–1440`, `start ≠ end` (`end ≤ start` = crosses midnight); IANA `timezone`; validity dates |
| `availability_exception` | One-off date changes | `kind ∈ {busy,available,day_off}` |
| `plan_version` | Plan preview/apply history | `parent_id`; `input_revision` + `input_hash`; `status ∈ {preview,applied,discarded,superseded,undone}`; `proposal_json`, `diff_json`, `diagnostics_json`, `prior_blocks_json` (undo) |
| `schedule_block` | Live planned blocks | `end_at > start_at`; `locked`; `state ∈ {planned,in_progress,completed,skipped,missed,superseded,cancelled}`; `origin ∈ {scheduler,manual}`; indexes on time and task |

### Time tracking

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `study_session` | Timer/manual/retroactive session | `state ∈ {running,paused,stopped_pending_save,saved,discarded}`; **`active_slot` (1 while unsaved, else NULL) with `UNIQUE(active_slot)` ⇒ at most one active timer globally**, enforced by SQLite even across windows/repeated IPC; `ended_at ≥ started_at`; `duration_s ≥ 0`; `last_checkpoint_at`; `revision`; `timezone` |
| `pause_interval` | Pauses | `end_at ≥ start_at` (open while paused) |
| `session_gap` | Uncertain time (app not running, suspended, clock jump) | `resolution ∈ {pending,included,excluded}`; pending gaps are excluded from duration until the user decides |
| `session_segment` | Split allocation across chapters/topics | timestamps both-or-neither; `allocation_s ≥ 0`; sums validated in service (≤ net duration; remainder = uncategorized) |
| `session_audit` | Edit history | `revision`, `change_json`, `reason` |

### External calendar, AI, idempotency

| Table | Purpose | Key columns / constraints |
|---|---|---|
| `calendar_account` | Google account link | `vault_ref` only (never the token); `status ∈ {connected,needs_reauth,disconnected}` |
| `calendar` | Remote calendars | UNIQUE `(account_id, remote_id)`; `selected`; busy policy (`tentative_busy`, `all_day_busy`); `privacy_generic`; `is_app_owned` (ignored as busy feed) |
| `calendar_event` | Cached events | PK `(account_id, calendar_id, event_id)`; recurrence ids; `status`, `transparency`, `self_response`; timed (`start_at/end_at`) or all-day (`start_date`, exclusive `end_date`) |
| `sync_state` | Incremental sync cursor | `sync_token` persisted only after all pages applied; `query_fingerprint`; `status ∈ {never,ok,error,resyncing}` |
| `ai_connection` | Single-row ChatGPT metadata (no tokens) | `provider ∈ {mock,chatgpt_plan}`; `issued_client_id` (public); `host_id`; `scopes`; `plan_usage_enabled`; `status`; `welcome_shown` |
| `request_journal` | Idempotency for retried mutations | `request_id` PK; `state ∈ {pending,completed,failed}` |

## 3. Integrity rules (enforced in services on every command)

- **Course isolation:** every link (chapter, topic, chunk, question, session segment…) must belong to the same course — `ensure_chapter_in_course`, `ensure_topic_in_course` (implemented), equivalents for new entities.
- **Immutable history:** attempts, evaluations, mastery history and audits are append-only; corrections append (`grade_override`, `session_audit`).
- **No negative or inverted intervals**; pause/segment totals bounded by the session; single active session (schema-level).
- **Unique provider keys:** calendar event composite PK.
- **Planning revision:** writes affecting planning bump `app_meta.planning_revision` in the same transaction.
- **Permanent course delete** (implemented): requires typing the course code, previews counts, deletes children before parents in one transaction, detaches study sessions (kept as uncategorized time), and removes managed files only after commit.

## 4. Migrations

- Version stored in `PRAGMA user_version`; migrations are embedded (`persistence::db::MIGRATIONS`) and **append-only**.
- Each migration runs in an EXCLUSIVE transaction and sets `user_version` in the same transaction (crash ⇒ rollback, T28).
- Before migrating an existing database (`user_version > 0`), a consistent copy is written with the **SQLite backup API** to `<data>/backups/pre-migration-v{N}-{timestamp}.sqlite3`.
- A database with a **newer** schema than the app supports is refused with a clear error (tested).
- Versions are contiguous `1..=N` (enforced by `migration_versions_are_contiguous`).
- Upgrade path tested: a v1 database with data migrates to latest, keeps rows and writes a backup (`upgrades_v1_database_preserving_data_with_backup`).

| Version | File | Adds |
|---|---|---|
| 1 | `0001_initial.sql` | Full baseline schema |
| 2 | `0002_planning.sql` | `assignment_milestone`; planning indexes on `study_task(assessment_id)`, `study_task(assignment_id)`, `plan_version(status, generated_at)` (Phase 3) |

## 5. Backup and restore (implemented, Phase 7 — `services/backup.rs`, ADR-0010)

**Archive** (`*.studyspace-backup.zip`): `db.sqlite3` (SQLite backup-API snapshot, never a raw copy of a live WAL file), every file under `files/`, and `manifest.json` = `{format: "studyspace-backup", formatVersion: 1, appVersion, schemaVersion, createdAt, files: [{path, size, sha256}]}`.

**Credential exclusion.** The OS keychain is never read. In the snapshot (before zipping, then `VACUUM` so freed pages can't retain old values): `ai_connection` reset to `not_connected` (subject, email, scopes, issued client id and host id cleared), `calendar_account.vault_ref = ''` + `needs_reauth`, `sync_state.sync_token = NULL`, `request_journal` emptied. A restored install must reconnect ChatGPT and Google (tested: no token or vault reference appears in the archive bytes).

**Restore** (two commands; the second needs the token from the first = explicit user confirmation):
1. `backup_inspect` — extract into `<data>/restore-staging/<token>/` with: allowlisted entry names only (`manifest.json`, `db.sqlite3`, `files/…`), zip-slip rejection (absolute, drive, `\`, `.`/`..`, empty segments), no links, declared-vs-actual size check, 20 GiB / 200k-entry limits; every file must be listed in the manifest with a matching size + SHA-256 and nothing unlisted may exist; the staged DB must open read-only, pass `PRAGMA integrity_check`, and have `user_version` ≤ this app's schema (newer → refused).
2. `backup_restore` — refused while a timer session is active; migrate the staged DB; copy the current DB (backup API) and `files/` to `backups/pre-restore-<ts>-<token>/`; swap the DB with `Db::replace_from` (SQLite backup API in the restore direction under the connection mutex — one write transaction, a failure leaves the old contents); swap `files/` by rename within the data volume; any failure after the DB swap restores the pre-restore copy (T28 tests inject failures after each step). The window reloads afterwards; planning revision is bumped.

`app_meta.last_backup_at` records the last successful backup (shown in Settings › Data).
