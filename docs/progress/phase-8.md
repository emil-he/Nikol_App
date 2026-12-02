# Phase 8: adaptive planner feedback, dashboard, learning analytics, integrated workflow

Date: 2026-12-02 · Branch: `worktree-agent-abdadbfdee0cfcd1f` (from main @ 07abe53) · Spec: §1 feedback loop, §3.1 dashboard, §8 revision, §10 replanning, §13 learning analytics, §18 Phase 8.

## Scope and status

| Item | Status | Where |
|---|---|---|
| Revision workload → review tasks (grouped per course and due day, synced in plan preview, completion frees time, unstarted tasks shrink/cancel) | Implemented + tested (unit + integrated loop) | `services/revision_tasks.rs`, migration `0006_adaptive.sql`, SCHEDULING_ENGINE §12.1 |
| Suggested study tasks per upcoming assessment (reading + active recall from scope and state; review before create; idempotent) | Implemented + tested; exercised in the app | `services/study_suggestions.rs`, `features/planner/SuggestedTasks.tsx` |
| AI "Propose tasks" for assignments (validated; Demo under the mock provider; same review flow) | Implemented; type-checked; **live ChatGPT not run** | `study_suggestions::propose_for_assignment`, `ProposeTasksSlot.tsx` |
| Planner: empty state names the next step; suggestions banner; out-of-date reason for newly due revision | Implemented; seen in the app | `PlannerPage.tsx`, `planner::status` |
| K (mastery) and R (revision) priority inputs | Verified wired (no change needed) | `planner::mean_k`, `TaskIn.revision_due` |
| Plan history preserved; completed blocks untouched on replan | Tested | `adaptive_loop_tests` |
| Overview dashboard (capacity, banners, today's plan with Start, deadlines with explicit date-only cutoffs, due-for-revision with one-click review round, week time) | Implemented; seen in the app | `features/dashboard/Overview.tsx`, `derive.ts` (+ tests), `dashboard::today` |
| Learning analytics (accuracy with disclosure, coverage/mastery with denominators, revision backlog, per-chapter) on Analytics and Course › Analytics | Implemented + tested; seen in the app | `services/learning_analytics.rs`, `features/analytics/LearningSection.tsx`, `CourseAnalyticsTab.tsx` |
| Course-filtered time analytics; example course excluded from global views | Implemented | `services/time_analytics.rs` (`RangeSpec.courseId`) |
| Example course (synthetic, idempotent, removable; onboarding + empty library + empty Overview) | Implemented + tested | `services/example_course.rs`, `features/courses/ExampleCourse.tsx` |
| One locale-aware date module | Implemented + tested | `src/lib/dates.ts` |
| Shortcut labels via `shortcutLabel()` | Audited: no hard-coded labels outside comments/macOS-only copy | — |
| Sidebar counts consistent with pages | Verified (revision "due now" shared definition, tested in `derive.test.ts`) | — |
| P1 grade calculator (§13) | **Not done** (optional; future work) | — |

## Integration bugs found and fixed

1. **Assessments produced no schedulable work.** The planner said "Nothing to plan yet". Fixed with suggested tasks plus automatic review tasks.
2. **Inconsistent dates** across screens ("Nov 30 – Dec 6, 2026" vs "30 Nov – 6 Dec 2026"). `format.ts` hand-assembled date parts and Timer/Analytics showed Rust-formatted labels. Fixed: one locale-aware module.
3. **Duration under-reporting.** A 75-minute session split across midnight summed to 4499 s and showed "1 h 14 min". `formatDuration` now rounds to the nearest minute at display time.
4. **Course code duplicated in plan diffs** ("FIN 301 FIN 301 · …"). Generated titles no longer repeat the code.
5. **Nested card** (chart card inside the week-time card). `DailyChart` now takes `title`/`summary` and is used directly.
6. **Status reason** when only revision items came due: it reported a stale earlier reason; it now says "N revision items came due".
7. `TryExampleCourse` is also rendered during onboarding, which sits outside the router. It navigates via the hash instead of `useNavigate`, which would have thrown.

## Verification

**Commands (final run):**
- `cargo test --lib`: **220 passed**, 0 failed (11 new)
- `npx tsc --noEmit`: clean
- `npx vitest run`: **49 passed** (10 new: `dates.test.ts`, `dashboard/derive.test.ts`)
- `npx vite build`: OK
- `npx tauri build --debug --no-bundle`: OK (Windows)

**Integrated run** (Windows debug build, demo provider, synthetic data, `scratchpad/phase8-data`):
- seed → Overview (capacity, suggestions banner, deadlines, 4 due revision items, week time)
- Planner → review 34 suggestions → add → generate plan (38 blocks, including the automatic "Revision — 4 items due today") → apply
- Overview "Start" on a block → timer running, attributed to the course
- import a synthetic PDF → extracted (5 pages) → **PDF.js viewer renders under the Phase 7 CSP change**
- cheat-sheet entry with inline math → **KaTeX renders correctly**
- Analytics learning section (N/A accuracy with no graded answers; 36/88 coverage; mastery and backlog)

The practice → graded attempt → revision item → replan → completion segment is covered end to end by the integration test (demo provider) rather than clicked through. Practice UI was verified visually in Phase 6.

**Mocked / pending live:**
- AI task proposals and every other generation path were run only with the demo provider.
- Google busy time comes only from fixtures.
- No real-Mac run.

## Design review #8 (2026-12-02)

One round: 1 P1, 9 P2, 7 P3, plus answers to three questions.

**Applied**
- **P1:** Learning is labelled "to date". Statuses set without graded answers are counted (`unearned_topics`) and disclosed on the coverage tile and under mastery. The dev seed marks its synthetic statuses as manual.
- **(a)** Start appears only on the current or next block. Past blocks show Done or Missed. Titles wrap, with a course dot and code.
- **(b)** Suggestions are grouped per assessment and chapter (tri-state), with read-only rows and click-to-edit (Enter/Esc).
- **(c)** The Overview banner is removed, replaced by "Review N suggested tasks", which deep-links into the planner panel. The Planner banner stays.
- **P2-1** Suggestion feasibility against free study time before the deadline (`dashboard::free_study_s`).
- **P2-2** Top-aligned cards.
- **P2-3** Data-scaled daily axis.
- **P2-4** One duration format.
- **P2-5** Exclusive backlog buckets that sum to Open.
- **P2-7** Plan diff grouped by day, with the common reason stated once.
- **P2-8** Plan progress in the Today's plan header.
- **P2-9** Seed deadlines at round local times.
- **P3:** zero mastery chips dimmed, single-course revision header, tertiary info note, tertiary proposal meta, first-run available time, one review button per course, empty course subtitle hidden, "Remove example course" in the example banner.

**Not applied**
- P2-6 (course code in narrow proposed blocks) belongs to Phase 3's week grid and its container-query rules; I left it as is.

**Screenshots** (scratchpad)
- Before review: `p8-overview.png`, `p8-planner.png`, `p8-suggestions.png`, `p8-preview.png`, `p8-overview-planned.png`, `p8-started.png`, `p8-imported.png`, `p8-pdfviewer.png`, `p8-katex.png`, `p8-learning.png`, `p8-firstrun.png`, `p8-example-analytics.png`, `p8b-*-light.png`, `p8b-*-dark.png`
- After review: `p8c-overview.png`, `p8c-suggestions.png`, `p8c-learning.png`

## Shared-file edits (watch at merge)

- `src-tauri/src/lib.rs`: `// insights (Phase 8)` command block.
- `persistence/db.rs`: migration 6.
- `services/mod.rs`: `revision_tasks`, `study_suggestions`, `learning_analytics`, `example_course`, `#[cfg(test)] adaptive_loop_tests`.
- `commands/mod.rs`: `insights`.
- `services/courses.rs`: purge deletes `revision_task_item` first.
- `services/planner.rs`: preview calls `revision_tasks::sync`; status gains `pendingRevisionItems`/`suggestionCount` and the new reason; `load_rules` is `pub(crate)`.
- `services/dashboard.rs`: `today`.
- `services/time_analytics.rs`: `RangeSpec.course_id` and example exclusion.
- Frontend:
  - `lib/format.ts` (aliases dates, duration rounding)
  - `features/planner/{zoned,shared,WeekGrid,PlannerPage,ProposeTasksSlot}.tsx`
  - `features/analytics/{AnalyticsPage (exports),charts (DailyChart props),LearningAnalyticsSlot,CourseAnalyticsTab}`
  - `features/timer/TimerPage.tsx` and `features/tutor/TutorTab.tsx` (date helpers)
  - `features/courses/{CourseLibrary,CourseSettingsTab}.tsx`
  - `features/onboarding/Onboarding.tsx`
  - `lib/ipc/{planner,analytics}.ts`

## Migration

`0006_adaptive.sql` (version 6) adds table `revision_task_item`. `course_delete_permanently` deletes its rows first. No other schema change.
