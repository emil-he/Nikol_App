# StudySpace

A local-first desktop study workspace: a course library with source-grounded tutoring, one-question-at-a-time active recall with rubric grading, revision tracking, editable cheat sheets, a durable study timer, and a deterministic planner that respects your calendar. Your data stays on your computer.

- **Primary target:** macOS 12+ (universal: Apple Silicon + Intel). **Also builds on:** Windows 10/11 x64.
- **Stack:** Tauri 2 · React + TypeScript · Rust · SQLite (FTS5). See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- **License:** MIT.

## Status

| Phase | State |
|---|---|
| 0 — Feasibility, ADRs, repo, CI, auth spikes | Complete (Google OAuth live test blocked on owner-created credentials; macOS CI not yet run) |
| 1+ — Course library, timer, planner, documents, AI, practice, revision… | In progress |

Details, evidence and blockers: [docs/DEVELOPMENT_PROGRESS.md](docs/DEVELOPMENT_PROGRESS.md).

## Prerequisites

- **Node.js 22** and npm.
- **Rust stable** via [rustup](https://rustup.rs).
- Platform dependencies from the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/):
  - **macOS:** Xcode Command Line Tools (`xcode-select --install`).
  - **Windows:** Microsoft C++ Build Tools (MSVC) and WebView2 (preinstalled on Windows 11).

## Development

```sh
npm install                 # install frontend + Tauri CLI
npm run tauri dev           # run the desktop app with hot reload
npm run typecheck           # TypeScript (strict)
npm test                    # Vitest
cd src-tauri && cargo test  # Rust unit/integration tests
```

On Windows, if `cargo` is not on `PATH` in your shell, it lives in `%USERPROFILE%\.cargo\bin`.

## Building installers

```sh
npm run tauri build                          # current platform (Windows: NSIS installer)

# macOS universal binary (Apple Silicon + Intel)
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target universal-apple-darwin
```

CI builds both on every push to `main` and uploads the `.dmg`/`.app` and the Windows installer as workflow artifacts ([.github/workflows/ci.yml](.github/workflows/ci.yml)).

## Installing the macOS build (unsigned / ad-hoc)

StudySpace is not notarized (no Apple Developer membership — see [ADR-0004](docs/adr/0004-macos-target-and-signing.md)). The first time you open it, macOS Gatekeeper will block it. Either:

1. Right-click (Control-click) **StudySpace.app** → **Open** → **Open**, once; or
2. Try to open it, then go to **System Settings › Privacy & Security** and click **Open Anyway**; or
3. From Terminal: `xattr -dr com.apple.quarantine /Applications/StudySpace.app`

## Where your data lives

All data is stored in the OS app-data directory for the identifier `com.studyspace.desktop`:

| OS | Location |
|---|---|
| macOS | `~/Library/Application Support/com.studyspace.desktop/` |
| Windows | `%APPDATA%\com.studyspace.desktop\` |

It contains `studyspace.sqlite3` (database), `files/` (managed copies of imported documents) and `backups/` (automatic pre-migration backups). Sign-in tokens are **not** stored here — they live in the macOS Keychain / Windows Credential Manager.

## Configuration

### ChatGPT (AI features)

No configuration needed. Users connect their own ChatGPT Plus/Pro account in the app via the official *Sign in with ChatGPT* flow; there is no API key and no separate billing. See [docs/AI_INTEGRATION.md](docs/AI_INTEGRATION.md).

**Phase 0 proof of concept** (verified 2026-12-01):

```sh
cd src-tauri
cargo run --example siwc_poc
```

It opens your browser, signs in, lists models and streams one short response. The sign-in registers an app named **StudySpace** on your ChatGPT account; you can revoke it from ChatGPT's settings (connected apps / security section). Tokens are held in memory only and discarded when the example exits.

### Google Calendar

Read-only busy-time sync (Phase 4). It needs a free Google Cloud **Desktop app** OAuth client that you create yourself; StudySpace ships no shared credentials.

1. Follow [docs/CALENDAR_SYNC.md §4](docs/CALENDAR_SYNC.md#4-owner-setup-one-time-5-minutes-free) to create the client (enable the Calendar API, consent screen in Testing with yourself as test user, the two read-only scopes, client type *Desktop app*).
2. In StudySpace open **Settings › Connections › Google Calendar**, paste the client ID (and secret if shown), then **Connect Google Calendar**.
3. Choose which calendars block study time and how tentative/all-day events count.

The client ID and tokens live in your system keychain. While the Google project is in Testing mode, Google ends sign-ins after 7 days and StudySpace asks you to reconnect. Status: implemented and tested against a fake Google server; live verification pending your credentials.

## Documentation

| Document | Purpose |
|---|---|
| [docs/PRODUCT_SPEC.md](docs/PRODUCT_SPEC.md) | Product requirements (source of truth) |
| [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) | Visual design system ("Quiet Paper") |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Technical design |
| [docs/DATABASE_SCHEMA.md](docs/DATABASE_SCHEMA.md) | Persistence design and migrations |
| [docs/AI_INTEGRATION.md](docs/AI_INTEGRATION.md) | ChatGPT authentication and AI architecture |
| [docs/SCHEDULING_ENGINE.md](docs/SCHEDULING_ENGINE.md) | Planner constraints and algorithm |
| [docs/SECURITY.md](docs/SECURITY.md) | Threat model and controls |
| [docs/TEST_PLAN.md](docs/TEST_PLAN.md) | Testing strategy and acceptance criteria |
| [docs/DEVELOPMENT_PROGRESS.md](docs/DEVELOPMENT_PROGRESS.md) | Progress ledger, risks, backlog |
| [docs/adr/](docs/adr/) | Architecture decision records |
| [AGENTS.md](AGENTS.md) | Instructions for coding agents |
