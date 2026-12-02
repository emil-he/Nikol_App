# StudySpace — Development Progress

Legend: **[x]** done · **[~]** partial · **[ ]** not started. Evidence tags: *implemented* (code + tests pass) · *verified* (exercised live/end-to-end) · *mocked* (test double only) · *future*.

## 2026-12-01 — Phase 0: feasibility, architecture, foundations

### Checklist

| | Item | Evidence |
|---|---|---|
| [x] | Read spec and dev instructions | `docs/PRODUCT_SPEC.md`, `docs/DEVELOPMENT_INSTRUCTIONS.md` |
| [x] | Inspect environment | Windows 11 Home 10.0.26200; Node 22.17.1; npm 10.9.2; Git 2.50.1; Python 3.13.2; MSVC 14.41 + 14.44 (VS 2022 Community/BuildTools); WebView2 158.0.4370.45 |
| [x] | Install Rust (owner-approved) | rustup → rustc/cargo 1.100.1, `x86_64-pc-windows-msvc` |
| [x] | Owner decisions recorded | Tauri stack; Phase 0 then continue; public repo + MIT; universal macOS 12+; ad-hoc signing; dependency set — ADRs 0001–0007 |
| [x] | Design direction | `docs/DESIGN_SYSTEM.md` ("Quiet Paper") by design-review agent; tokens in `src/styles/tokens.css` |
| [x] | Tauri 2 shell builds on Windows | `cargo build` OK (tauri 2.13.0); `npm run typecheck` + `vite build` OK |
| [x] | Database + migrations | `0001_initial.sql`, `persistence::db` (WAL, FK, user_version, pre-migration backup, newer-schema refusal) — *implemented*, 5 tests |
| [x] | **Sign in with ChatGPT feasibility** | *verified live* via `examples/siwc_poc.rs`: dynamic registration, plan scope granted, ID token verified, 10 models listed, streamed `/v1/responses` completed, refresh rotation — [AI_INTEGRATION.md](AI_INTEGRATION.md) |
| [~] | Google Calendar desktop OAuth feasibility | Docs reviewed (loopback 127.0.0.1, PKCE, desktop client = public client, `calendar.readonly`/`calendar.events.readonly`, testing-mode 7-day refresh expiry, syncToken/410 rules). **Blocked:** needs an owner-created Google Cloud Desktop OAuth client + test user. Implementation proceeds behind a mock (Phase 4) |
| [~] | macOS CI | `.github/workflows/ci.yml` added (frontend, Rust tests on Windows+macOS, Tauri builds incl. universal macOS). **Not yet run** — repository not pushed |
| [x] | Rust tests | 25 passing (`cargo test`), list in [TEST_PLAN.md](TEST_PLAN.md) |
| [x] | Architecture, schema, AI, scheduling, security, test docs | `docs/*.md`, ADRs |
| [~] | Frontend foundation (started early, beyond Phase 0 scope after docs) | Shell, design tokens, UI primitives, course library/workspace, onboarding, settings — *implemented*, not yet design-reviewed or visually verified |

### Implemented beyond Phase 0 (foundations for Phase 1)

- Services: settings/preferences (validated), courses/semesters/chapters/topics (archive/restore, permanent delete with preview + code confirmation, cross-course integrity), availability rules + exceptions, sidebar counts, planning revision counter.
- UI: app shell (sidebar, toolbar slot, theme/platform attributes), course library + cards, course workspace (overview, chapters & topic inventory, settings), onboarding (profile, availability, first course, data disclosure), settings page. Other routes show interim placeholders (clearly labeled "being built in a later phase").

### Blockers

| Blocker | Impact | Needed from |
|---|---|---|
| Google Cloud Desktop OAuth client + test user | Live Phase 4 verification | Owner |
| Repository not pushed | macOS CI build unverified (T25) | Owner approval to push |
| No real Mac available to the agent | macOS behavior (traffic lights, Keychain, tray, Gatekeeper) unverified | Owner smoke test on a Mac |

## Risk register

| ID | Risk | L | I | Mitigation | Status |
|---|---|---|---|---|---|
| R1 | SIWC is a preview; endpoints/eligibility/limits change, or distributed OSS builds become ineligible | M | H | Provider behind trait; MockProvider keeps local features; recheck docs each phase; error mapping for not-eligible | Open (verified working today) |
| R2 | Structured outputs (`json_schema`) unsupported with plan tokens | M | M | Runtime capability probe; fallback to instruction-JSON + strict validation + bounded retry | Open |
| R3 | Google testing-mode refresh tokens expire after 7 days | H | M | Clear "reconnect" state; document publishing/verification; cached data stays usable offline | Open |
| R4 | macOS behavior unverifiable from Windows | H | M | CI builds on macOS; owner real-Mac smoke tests per phase; platform branching limited to `data-platform` and `cfg` | Open |
| R5 | Unsigned build Gatekeeper friction | H | L | README install steps; ADR-0004 path to signing | Accepted |
| R6 | PDF extraction quality (scans, math, tables) | H | M | Detect low-text pages ⇒ `scan_suspected`/`partial`; show original page; never treat garbled text as authoritative; OCR is P1 | Open |
| R7 | Greedy scheduler fails where a feasible plan exists | M | M | Capacity bound vs heuristic gap reported separately; stability fallback rerun; tests E1–E9 | Open |
| R8 | Data loss on crash mid-write | L | H | Transactions, WAL, pre-migration backups, idempotent request ids | Mitigated (foundation implemented) |
| R9 | Timer inaccuracy across sleep/crash/clock changes | M | H | Persisted timestamps + pause intervals, 30 s checkpoints, uncertain-gap review, no auto-inclusion | Open (Phase 2) |
| R10 | macOS 12 WebKit lacks newer CSS (`color-mix`, etc.) | M | L | rgb-alpha tints (ADR-0004); avoid newer CSS features; build target `safari15` | Mitigated |
| R11 | Dependency approval constraints slow features | M | L | Approved list in ADR-0002; batch future requests | Accepted |
| R12 | Scope size vs quality | H | H | Phased delivery with exit criteria; no placeholders presented as complete; design gate | Open |
| R13 | `keyring` / vault behavior differs per OS (prompts, locked keychain) | M | M | Handle vault errors as `auth_required`; never fall back to plaintext | Open |

## Phased backlog

| Phase | Items | Acceptance |
|---|---|---|
| 1 Course library | Course/semester/chapter/topic CRUD ✔, archive/restore ✔, delete preview ✔, onboarding ✔, settings ✔, example course (optional), backup foundations (manual DB snapshot), design review of shell + library | Two courses survive restart; migrations + archive tested |
| 2 Timer | `domain::timer` state machine, global single timer, checkpoints, gap detection/resolution, manual/retroactive entries, split segments, history list, tray/menu-bar controls, close-to-tray choice, basic charts | Pause/restart/recovery; 11:30–13:45 − 15 min = 120 min; 180 = 60 + 120; one record on repeated save |
| 3 Planner | Assessments + assignments + tasks UI, dependencies (cycle check), `domain::scheduler`, preview/diff/apply/undo, week/day/agenda grid with block types, capacity banner | T16–T20, E1–E9 pass |
| 4 Google read-only | Desktop OAuth (vault), calendar selection, full + incremental sync with 410 staging, busy normalization, polling/backoff, disconnect + purge, replan trigger | Real consent/sync if creds; new meeting ⇒ correct preview; offline + 410 tested |
| 5 Documents + AI | Import pipeline (copy, hash, dedupe, versions), PDF.js extraction worker, chunking, FTS5 search, source viewer, `AIProvider` + ChatGPT integration in app (vault, status UI, welcome modal, Manage usage), MockProvider, context builder, tutor chat (streaming, interrupt), topic inventory proposals | Strict-source references validated; live inference proven |
| 6 Practice | Rounds config, question generation + validation, question screen state machine, MCQ shuffle, hints/reveal ⇒ assisted, grading + backend scoring, disputes, follow-ups, mastery engine | Resume exact cursor; assisted vs independent distinct; T05, T07, T08, T11 |
| 7 Revision + cheat sheets + exports | Revision queue + intervals, flags, snooze/resolve; cheat sheets (TipTap, KaTeX, dedupe/merge, derived views), CSV/Markdown/ICS exports, full backup/restore | Every question supports both actions; T09, T10, T24 |
| 8 Integration | Overview dashboard, revision workload → tasks, completion frees time, analytics (planned vs actual, distributions, coverage/mastery) | Weak topics create workload; plan history preserved |
| 9 Stabilization | Accessibility pass (VoiceOver/Narrator), native menu, recovery, security review, packaging, real-Mac smoke tests | Windows installer + macOS artifact; signing status documented |
| 10 / P1 | Calendar writes (app-owned calendar), OCR/PPTX/DOCX, timed exam simulation, transcript import, PDF/DOCX/XLSX exports, grade calculator | Separate acceptance + consent review |

## Decisions log

| Date | Decision | Record |
|---|---|---|
| 2026-12-01 | Tauri 2 + React/TS + Rust + SQLite instead of native Swift | [ADR-0001](adr/0001-stack-tauri-react-rust.md) |
| 2026-12-01 | Owner-approved dependency list | [ADR-0002](adr/0002-dependencies.md) |
| 2026-12-01 | rusqlite (bundled, FTS5), single connection | [ADR-0003](adr/0003-sqlite-rusqlite.md) |
| 2026-12-01 | Universal macOS 12+, ad-hoc signing; rgb-alpha tints | [ADR-0004](adr/0004-macos-target-and-signing.md) |
| 2026-12-01 | Custom planner grid instead of FullCalendar | [ADR-0005](adr/0005-custom-planner-calendar.md) |
| 2026-12-01 | AI via Sign in with ChatGPT; mock fallback; no paid fallback | [ADR-0006](adr/0006-ai-provider-siwc.md) |
| 2026-12-01 | Public repository, MIT license | [ADR-0007](adr/0007-repo-public-mit.md) |
