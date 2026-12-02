# Phase 6 — Practice, grading, mastery and revision (2026-12-02)

Branch: `worktree-agent-a83a543f10d61e7d3` (from main @ 67743f8).

## Scope and status

| Item | Status | Where |
|---|---|---|
| Study rounds: default six-round plan, editable config, review and mixed weak-topic rounds, pause/resume at exact cursor | Implemented + tested | `services/rounds.rs` |
| Question generation: scoped context, source policy, validation, duplicate handling, idempotent retries, `source_insufficient` | Implemented + tested (demo provider) | `services/questions.rs` |
| Manual question authoring (same contract; sources optional) | Implemented | `services/questions.rs`, Practice tab |
| One-at-a-time state machine, draft autosave, hint, reveal, skip, I don't know, try again, follow-ups | Implemented + tested | `services/practice.rs`, migration `0004_practice.sql` (`round_item`) |
| Answer secrecy before submission | Implemented + tested | `PresentedQuestion` DTO |
| Grading: local (MCQ, I don't know), provider (written) with validation; retry/cancel; errors never become zero grades | Implemented + tested (demo provider) | `services/practice.rs` |
| Attempt types from history; mastery engine; topic attribution; manual overrides | Implemented + tested | `domain/mastery.rs`, `services/mastery.rs`, ADR-0011 |
| Grade disputes (append-only correction, original visible) | Implemented + tested | `services/practice.rs`, Feedback panel |
| Revision queue: manual flags, automatic items (dedupe, supersede, clamp), filters, trends, snooze/resolve, CSV | Implemented + tested | `services/revision.rs`, `RevisionView.tsx` |
| `revision_workload(course)` for Phase 8 | Implemented (counts + estimate) | `services/revision.rs` |
| Creating `study_task` rows from revision items | **Not done** — left to Phase 8 (needs planner integration decisions) | — |
| Exam simulation (§7.3, P1) | **Not done** — future work | ADR-0011 |
| Add to cheat sheet | **Contract stub only** (disabled button); Phase 7 provides the real component | `features/cheatsheets/AddToCheatSheet.tsx` |

**Verified vs mocked vs pending**
- Verified: everything above with the **demo provider** (unit/integration tests), and visually in the Windows debug build (see Screenshots).
- Pending live: generation and grading through the ChatGPT plan provider. Never run live in this phase.
- Not verified: behaviour on a real Mac.

## Commands run (final)

- `cargo test` (src-tauri): **159 passed**, 0 failed (12 Phase 6 integration tests + domain/revision unit tests)
- `npx tsc --noEmit`: clean
- `npx vitest run`: **28 passed** (6 Phase 6 helper tests)
- `npx vite build`: OK
- `npx tauri build --debug --no-bundle`: OK

## Merge notes

- Migration renumbered at merge (2026-12-02) to `0005_practice.sql`, version 5 (version 4 is the Phase 4 calendar migration).
- New table `round_item`: `course_delete_permanently` (services/courses.rs) now deletes its rows before attempts, questions and rounds. Tested by `permanent_course_delete_removes_practice_records`. `courses.rs` is a shared-file edit to watch.
- Shared files touched: `src-tauri/src/lib.rs` (`// practice (Phase 6)`, `// revision (Phase 6)` command blocks), `services/mod.rs`, `commands/mod.rs`, `domain/mod.rs`, `persistence/db.rs` (MIGRATIONS), `src/app/routes.tsx` (`/revision`, `/practice/:roundId`).
- `src/features/cheatsheets/AddToCheatSheet.tsx`: take Phase 7's version.

## Known issues / follow-ups

- Re-answering the same question later within the same round always counts as an immediate correction. Independent retests of a specific question happen via review rounds (by design; ADR-0011).
- Hints are deterministic (topic + source + number of points), not AI-written, to avoid leaking the answer.
- Practice UI flows have no automated end-to-end tests (Playwright pending approval).

## Screenshots (Windows 11 debug build, demo provider, synthetic data)

All in the session scratchpad folder:
- Before review: `p6-practice-tab2`, `p6-q-presenting`, `p6-q-draft`, `p6-q-evaluated2`, `p6-q-assisted`, `p6-q-assisted-graded`, `p6-q-error`, `p6-q-retried`, `p6-revision`, `p6-dark-feedback`, `p6-dark-presenting`, `p6-dark-revision`
- After review fixes: `p6b-practice-tab`, `p6b-hint-confirm`, `p6b-focus`, `p6b-error-locked`, `p6b-feedback-independent`, `p6b-follow-up`, `p6b-revision`

## Design review (2026-12-02)

One round: 3 P1, 11 P2, 9 P3.

All P1 fixed and re-verified in screenshots:
- Mastery status is labelled by level, and assisted attempts don't show a mastery chip.
- A failed attempt locks the answer; Retry is the primary action, and "Edit and resubmit" explicitly replaces the stored answer.
- Error copy is mapped from the error code.

All P2 fixed, including a **global** fix: the `:focus-visible` rules in `tokens.css` were unlayered, so they overrode every Tailwind focus utility (review #1's text-field halo never applied). They're now in `@layer base`.

P3 fixed except:
- An artificial 3 s grading delay to capture the evaluating state (not captured: demo grading is instant).
- Existing demo questions in the scratch DB still include the source in the prompt; newly generated ones don't.

Small edits outside Phase 6 ownership, made for review fixes:
- `providers/ai/mock.rs` (demo copy: plural, no meta rubric item in the correct answer, no source repeated in prompts)
- `src/styles/tokens.css` (layering)
