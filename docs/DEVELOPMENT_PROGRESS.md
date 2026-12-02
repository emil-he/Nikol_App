# StudySpace — Development Progress (current ledger)

Last consolidated: **2026-12-02** (Phase 9 branch, version 0.9.0). Detailed per-phase notes live in [`docs/progress/phase-N.md`](progress/). This file is the single current summary.

Evidence terms:
- **implemented** — code exists and its automated tests pass.
- **verified** — exercised live or end to end in the running app.
- **mocked** — exercised only against a test double (demo AI provider, fake Google server, fixtures).
- **pending-live** — needs the owner's account or credentials, or a real Mac.
- **future** — not built.

## 1. Phase status

| Phase | Scope | Status | Evidence | Pending / notes |
|---|---|---|---|---|
| 0 | Feasibility, ADRs, repo, CI, auth spikes | Done | Sign in with ChatGPT **verified live** (PoC 2026-12-01). CI green on Windows + macOS runners (universal macOS build artifact). | Google OAuth pending the owner's Desktop client ID |
| 1 | Course library, DB, navigation, settings, backup foundations | Done | Implemented + verified (Windows, light/dark) | — |
| 2 | Timer, history, tray/menu bar, manual/split sessions, time analytics | Done | Implemented + verified (Windows); macOS menu-bar code compiles and its tests pass on CI | Real-Mac behaviour; real laptop sleep (simulated clock only) |
| 3 | Assessments, assignments, tasks, deterministic scheduler, planner | Done | Implemented + verified (Windows); T16–T20 | Drag-and-drop has no automated tests (Playwright not approved) |
| 4 | Google Calendar read-only sync | Done (mocked) | Implemented; T21–T23 against a scripted fake Google | **Pending-live:** owner's Google Cloud client; 7-day Testing-mode expiry in practice |
| 5 | Documents, FTS5 retrieval, AI provider layer, tutor | Done | Implemented + verified with the demo provider; PDF.js and KaTeX rechecked under the Phase 7 CSP (Phase 8) | **Verified live 2026-12-02:** in-app sign-in (after fixing the Windows Credential Manager size limit), tutor, topic suggestions, generation, grading, json_schema supported, revocation — AI_INTEGRATION.md §10 |
| 6 | Rounds, questions, grading, attempt types, mastery, revision queue | Done (mocked AI) | Implemented + verified (demo provider); T05, T07, T08, T09, T11 | Live grading via ChatGPT; exam simulation (P1, future) |
| 7 | Cheat sheets, Add to cheat sheet, Markdown export, backup/restore | Done | Implemented + verified (Windows backup + restore); T10, T24, T28 | Restore on a different physical machine; macOS file dialogs |
| 8 | Adaptive feedback loop, dashboard, learning analytics, integration | Done | Implemented + tested (integrated loop) + verified in the app | Grade calculator (P1) not built |
| 9 | Stabilization: accessibility, recovery, security review, performance, packaging | Done (branch) | a11y fixes + 124 new frontend tests (49 → 173); crash/secret tests; security audit (SECURITY.md §12); measured perf; draft-release workflow; v0.9.0 | Real-Mac smoke test ([MAC_SMOKE_TEST.md](MAC_SMOKE_TEST.md)); VoiceOver/Narrator; first tagged release run |
| 10 / P1 | Calendar writes, OCR/PPTX/DOCX, exam simulation, transcript import, richer exports, grade calculator | Future | — | Separate acceptance and consent review |

## 2. Test totals (actually run)

| Suite | Count | Run |
|---|---|---|
| Rust (`cargo test`, src-tauri) | **225 passed**, 0 failed — lib 220 + `tests/phase9_safety.rs` 5 (2 child-process helpers and `tests/perf.rs` are `#[ignore]` by design) | Phase 9 branch, 2026-12-02 |
| Rust performance (`cargo test --release --test perf -- --ignored perf`) | 1 passed; all measured paths < 200 ms (TEST_PLAN §13) | Phase 9 branch, Windows, release profile |
| Frontend (`npx vitest run`) | **173 passed** in 19 files | Phase 9 branch, 2026-12-02 |
| Typecheck / build | `tsc --noEmit` clean; `vite build` OK; `tauri build --debug --no-bundle` OK | Windows |
| Dependency audit | `npm audit --omit=dev`: 0; `npm audit`: 0; `cargo audit` not available (recommended) | 2026-12-02 |
| CI (GitHub Actions, public repo) | Frontend + Rust tests on windows-latest and macos-latest + Tauri builds (Windows NSIS, macOS universal) | Green through the Phase 4/5 merges; re-runs on every push |

Correction recorded 2026-12-02: earlier frontend totals reported on `main` (29, 36, 58) were inflated because Vitest also ran tests inside `.claude/worktrees/`. The Vitest config now excludes them.

## 3. Acceptance matrix snapshot (spec §19)

| ID | State | ID | State | ID | State |
|---|---|---|---|---|---|
| T01 course isolation | implemented (tested) | T11 resume cursor + draft | implemented (tested) | T21 recurrence / transparency | mocked (fake Google) |
| T02 duplicate / version | implemented (tested) | T12 timer pause / restart / sleep | implemented (simulated clock) | T22 paginated failure / 410 | mocked (fake Google) |
| T03 scan / corrupt / malicious | implemented (tested) | T13 single active timer | implemented (tested) | T23 disconnect | mocked (fake Google) |
| T04 strict slides vs notes | implemented (tested) | T14 split 60/120 | implemented (tested) | T24 backup → restore | implemented + verified (same machine) |
| T05 invalid AI output rejected | implemented (tested) | T15 midnight / DST | implemented (tested) | T25 Windows + macOS builds | verified on CI; real-Mac run pending |
| T06 quota / offline / expired | mocked | T16 24 h vs 32 h shortfall | implemented (tested) | T26 keyboard / screen reader | partial — automated role/name tests + static audit (Phase 9); VoiceOver/Narrator pending |
| T07 hint → assisted | implemented (tested) | T17 early deadline | implemented (tested) | T27 prompt injection | implemented (tested) |
| T08 3/5 then 5/5 | implemented (tested) | T18 locked block conflict | implemented (tested) | T28 crash mid-write / migration / restore | implemented (tested; real child-process abort) |
| T09 bookmark survives mastery | implemented (tested) | T19 dependency cycle | implemented (tested) | | |
| T10 double-click cheat entry | implemented (tested) | T20 stale / double apply | implemented (tested) | | |

## 4. Live-verification checklist (needs the owner)

- [ ] In-app **Continue with ChatGPT**, then: a live tutor answer, question generation, grading, task proposals; record whether `json_schema` structured output is supported; disconnect revokes access. (The standalone PoC passed on 2026-12-01.)
- [ ] Create the Google Cloud Desktop OAuth client (see [CALENDAR_SYNC.md](CALENDAR_SYNC.md)), connect, sync, and watch a new meeting trigger a replan preview.
- [ ] Real-Mac smoke test of the CI universal build:
  - Gatekeeper first open
  - traffic-light alignment (`trafficLightPosition` y=19)
  - menu bar and menu-bar timer, Dock reopen, ⌘Q with a running timer
  - Keychain prompts
  - PDF rendering and KaTeX fonts
  - file dialogs and drag-and-drop
  - macOS 12 WebKit (container queries degrade gracefully)

## 5. Risk register (updated 2026-12-02)

| ID | Risk | L | I | Mitigation | Status |
|---|---|---|---|---|---|
| R1 | Sign in with ChatGPT is a preview; eligibility or limits change | M | H | Provider enum with a demo fallback; error mapping (not eligible, usage limit); no paid fallback | Open; standalone PoC verified, in-app pending |
| R2 | `json_schema` unsupported with plan tokens | M | M | Runtime probe; strict JSON fallback with one retry; contract validators | Open (fallback implemented + tested) |
| R3 | Google Testing-mode refresh tokens expire after 7 days | H | M | Distinct needs-reauth state and explanation; cache stays usable | Mitigated in UX; pending-live |
| R4 | macOS behaviour unverifiable from Windows | H | M | CI on macOS runners; owner real-Mac checklist (§4) | Open |
| R5 | Unsigned build Gatekeeper friction | H | L | README steps; ADR-0004 path to signing | Accepted |
| R6 | PDF extraction quality (scans, math, tables) | H | M | Per-page quality flags; `partial` + manual-text workaround; never index garbled text | Mitigated; OCR future |
| R7 | Greedy scheduler fails where a feasible plan exists | M | M | Capacity lower bound vs heuristic gap reported; tests E1–E9 | Open (monitored) |
| R8 | Data loss on crash mid-write | L | H | Transactions, WAL, pre-migration backups, idempotent request ids, verified restore with rollback | Mitigated |
| R9 | Timer inaccuracy across sleep, crash or clock changes | M | H | Persisted timestamps, checkpoints, gap review, no auto-inclusion | Mitigated (simulated); real sleep pending |
| R10 | macOS 12 WebKit lacks newer CSS | M | L | rgb-alpha tints; container queries degrade gracefully | Mitigated |
| R11 | Dependency approval limits features (e.g. Playwright, react-aria) | M | L | Approved list (ADR-0002); hand-written equivalents | Accepted |
| R12 | Scope size vs quality | H | H | Phased delivery, design review gate per phase, honest status labels | Open |
| R13 | Keyring/vault behaviour differs per OS | M | M | Vault errors → `auth_required`; never plaintext | Open (Windows verified; Keychain pending) |
| R14 | Auto-generated review tasks feel noisy | M | L | Grouped per course and day; unstarted tasks shrink or cancel; users can skip; estimates labelled as such | New (Phase 8) |
| R15 | Suggested-task estimates are crude defaults | M | L | Editable before adding; documented constants (SCHEDULING_ENGINE §12.2); pace learning is P2 | New (Phase 8) |
| R16 | CSP relaxation for inline styles (`dangerousDisableAssetCspModification: ["style-src"]`) | L | M | Scripts still strictly `'self'`; HTML sanitized on write and render; SECURITY.md §10 | Accepted (Phase 7) |

## 6. Remaining backlog

| Phase | Items |
|---|---|
| 9 Stabilization (owner-dependent remainder) | Real-Mac smoke test; VoiceOver/Narrator pass; first `v0.9.0` tag → draft release; signing/notarization decision; `cargo audit`/`cargo deny` approval |
| 10 / P1 | App-owned Google calendar writes; OCR/PPTX/DOCX import; timed exam simulation; transcript import; PDF/DOCX/XLSX exports; grade calculator; drag-to-reorder handles; registered backup file type |

## 7. Decisions log

| Date | Decision | Record |
|---|---|---|
| 2026-12-01 | Tauri 2 + React/TS + Rust + SQLite instead of native Swift | [ADR-0001](adr/0001-stack-tauri-react-rust.md) |
| 2026-12-01 | Owner-approved dependency list | [ADR-0002](adr/0002-dependencies.md) |
| 2026-12-01 | rusqlite (bundled, FTS5), single connection | [ADR-0003](adr/0003-sqlite-rusqlite.md) |
| 2026-12-01 | Universal macOS 12+, ad-hoc signing; rgb-alpha tints | [ADR-0004](adr/0004-macos-target-and-signing.md) |
| 2026-12-01 | Custom planner grid instead of FullCalendar | [ADR-0005](adr/0005-custom-planner-calendar.md) |
| 2026-12-01 | AI via Sign in with ChatGPT; demo fallback; no paid fallback | [ADR-0006](adr/0006-ai-provider-siwc.md) |
| 2026-12-01 | Public repository, MIT license | [ADR-0007](adr/0007-repo-public-mit.md) |
| 2026-12-02 | PDF text extraction in the renderer (PDF.js) | [ADR-0008](adr/0008-renderer-pdf-extraction.md) |
| 2026-12-02 | AI provider enum dispatch; structured-output probe and fallback | [ADR-0009](adr/0009-ai-provider-dispatch-structured-output.md) |
| 2026-12-01 | Google OAuth client ID from user configuration (keychain) | [ADR-0010](adr/0010-google-oauth-client-from-user-config.md) |
| 2026-12-02 | Attempt types and mastery rules from interaction history | [ADR-0011](adr/0011-attempt-types-and-mastery-rules.md) |
| 2026-12-02 | Backup restore via staged, verified, atomic swap | [ADR-0012](adr/0012-backup-restore-swap.md) |
| 2026-12-02 | Revision items become system review tasks (not virtual inputs); suggestions require review before create | [SCHEDULING_ENGINE §12](SCHEDULING_ENGINE.md) |

## 8. Phase 0 record (2026-12-01, kept for history)

- **Environment:** Windows 11 Home 10.0.26200; Node 22.17.1; npm 10.9.2; Git 2.50.1; Python 3.13.2; MSVC 14.41/14.44; WebView2 158. Rust 1.100.1 installed with the owner's approval.
- **Sign in with ChatGPT:** verified live via `examples/siwc_poc.rs`. Dynamic registration and the plan scope were granted, the ID token verified, 10 models were listed, a streamed `/v1/responses` call completed, and the refresh token rotated. See [AI_INTEGRATION.md](AI_INTEGRATION.md).
- **Google OAuth:** documentation reviewed. Live use is blocked until the owner creates a Desktop client.
- **CI:** first push 2026-12-01, all jobs green, including the universal macOS artifact.

## 9. Release readiness (2026-12-02, v0.9.0 candidate)

### Verified on Windows (running app, light and dark)
- Onboarding, course library and workspace, chapters/topics, settings (incl. inline validation), availability editor.
- Timer (start/pause/resume/stop/save, crash-recovery gap banner), history, split sessions, analytics with table views.
- Planner (week/month/agenda, preview/apply, drag conflict), assignments, assessments, suggested tasks.
- Materials import (text PDF, scanned PDF flagged), PDF.js viewer and KaTeX under the production CSP, tutor with citations (demo provider).
- Practice screen in all states (demo provider), revision page, cheat sheets (editor, duplicate prompt, unsaved-changes guard).
- Backup → restore into the same machine; Google Calendar flows against a local fake Google server.

### Verified in CI on macOS (GitHub macos-latest)
- Rust test suite (including Keychain-backed store compile, macOS-only menu-bar/quit code, crash-recovery tests).
- Universal (arm64 + x86_64) `.app` + `.dmg` build, ad-hoc signed.

### Needs real-Mac validation ([MAC_SMOKE_TEST.md](MAC_SMOKE_TEST.md))
- Gatekeeper first open; traffic-light alignment (`trafficLightPosition` y=19 unconfirmed); menu bar + ⌘ shortcuts.
- Close hides window / Dock reopen / ⌘Q with running timer; menu-bar timer title rendering; real sleep/wake gap detection.
- Keychain prompts; native file dialogs and Finder drag-and-drop; PDF rendering on Retina; KaTeX fonts; smart-quote suppression.
- macOS 12 WebKit (container-query fallback); VoiceOver.

### Pending live (owner account or credentials)
- ~~In-app ChatGPT~~ — **verified live 2026-12-02** (AI_INTEGRATION.md §10). Remaining: usage-limit error path; macOS Keychain on a real Mac.
- **Google Calendar** with the owner's Desktop OAuth client (testing-mode 7-day expiry in practice).
- `release.yml` first run: tag `v0.9.0` pushed 2026-12-02 (predates the Windows keychain fix — its Windows installer cannot store sign-ins; macOS build unaffected). Publishing a draft is the owner's choice.

### Known limitations / future work
- Timed exam simulation (spec §7.3, P1).
- OCR for scans; PPTX/DOCX import (P1).
- App-owned Google calendar writes (P1).
- Grade calculator (§13, P1); pace learning (P2).
- Automated UI/E2E tests with Playwright (not approved yet); UI render-time benchmarks.
- Design review #9 deferrals: week grid as a single tab stop with roving tabindex (busy blocks are not focusable meanwhile; the Agenda view lists them); unsaved-changes prompt on window close / ⌘Q and the inline prompt for in-page view switches; connection-indicator status popover; cross-field check for preferred start/end times.
- `cargo audit`/`cargo deny` in CI (tool not approved yet); Apple Developer ID signing + notarization (owner decision).
- Independent review (2026-12-02): all findings (H1, H2, M1–M7, L1–L5, sanitizer) fixed with regression tests and merged; details in docs/progress/review-fixes.md.

