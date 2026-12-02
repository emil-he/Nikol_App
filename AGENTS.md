# AGENTS.md — repository instructions for coding agents

Applies to every agent (Claude Code, Codex, others) working in this repository.

## Read first

1. [docs/PRODUCT_SPEC.md](docs/PRODUCT_SPEC.md) — scope and acceptance criteria (source of truth).
2. [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) — every UI change must follow it; §10 is the review checklist.
3. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/DATABASE_SCHEMA.md](docs/DATABASE_SCHEMA.md), and the doc for the area you touch.
4. [docs/DEVELOPMENT_PROGRESS.md](docs/DEVELOPMENT_PROGRESS.md) — current phase, blockers, backlog.

Decisions that differ from the spec go into `docs/adr/` (new numbered ADR) and the progress ledger. Never silently change authentication, cost, privacy or data-loss assumptions.

## Layer rules

```
src/ (React)  →  src/lib/ipc (typed invoke)  →  src-tauri/src/commands (thin)
   →  services (application logic, transactions)  →  domain (pure, deterministic)
   →  persistence (SQLite)            providers (ChatGPT, Google) behind traits
                                      platform (vault, files, tray, OS)
```

- **Commands are thin:** parse args, call one service function, return `AppResult<T>`. No SQL in commands.
- **Services** own validation, transactions (`Db::tx`) and cross-entity integrity.
- **Domain** code is pure: no I/O, time via the injected `Clock`, deterministic output for identical input.
- **Providers** sit behind traits so they can be mocked; never call providers from domain code.
- **No SQL, filesystem or network access from the renderer.** Only typed commands.
- **Tokens/secrets never reach the renderer, logs, exports or the database.** OS vault only (`keyring`).

## Conventions

| Topic | Rule |
|---|---|
| IDs | UUIDv7 strings via `domain::clock::new_id()`; stable across renames |
| Instants | `INTEGER` UTC milliseconds, columns named `*_at` |
| Local dates / times | `TEXT 'YYYY-MM-DD'` / `INTEGER` minutes after midnight + IANA zone; resolve with `domain::time` |
| Durations | `INTEGER` seconds (`*_s`); round only at display |
| Intervals | half-open `[start, end)` |
| DTOs | `#[serde(rename_all = "camelCase")]`; mirror every DTO in `src/lib/ipc/types.ts` and wrap commands in `src/lib/ipc/api.ts` |
| Errors | `AppError { code, message, retryable, correlationId, details? }`; user-safe messages, no secrets |
| Migrations | append-only files in `src-tauri/migrations/NNNN_name.sql`, registered in `persistence::db::MIGRATIONS`; never edit a shipped migration |
| Planning inputs | any write that can affect the schedule calls `services::planning_revision::bump(tx, reason)` in the same transaction |
| Course isolation | validate cross-references with `ensure_course_exists` / `ensure_chapter_in_course` / `ensure_topic_in_course` on every command, not only in the UI |
| Deletion | archive (`archived_at`) or tombstone (`deleted_at`); permanent purge only with explicit confirmation and a preview; no `ON DELETE CASCADE` on historical data |
| Idempotency | retryable mutations take a client `requestId`; dedupe via unique `request_id` columns or `request_journal` |

## UI rules

- **Tokens only.** The default Tailwind palette is removed (`--color-*: initial`); use `bg-surface`, `text-fg-secondary`, `border-line`, etc. No raw hex in components.
- Every status is **icon + text** (`StatusChip`, `Banner`, `ProvenanceChip`); never color alone.
- **One primary button per view.** Destructive actions confirm in a dialog that names the object.
- **No fake numbers.** Missing denominators show `N/A`; mock AI output always carries the **Demo** chip.
- **Toasts only after a durable commit**, and never for decisions or validation errors (use inline banners/fields).
- Dialogs only for: destructive confirmation, timer-gap resolution, unsaved changes, OAuth hand-off. Otherwise inline panels / `Inspector`.
- Keyboard: visible focus, logical order, `Esc` closes overlays; shortcuts via `src/lib/platform.ts` (⌘ on macOS, Ctrl on Windows).
- Light, dark and system themes must all be checked.

## Testing requirements (every phase)

1. `npm run typecheck` and `npm test` pass.
2. `cargo test` (in `src-tauri`) passes; new domain/service logic ships with unit tests using `FixedClock` and in-memory DBs.
3. Acceptance tests from spec §19 relevant to the phase are implemented (see [docs/TEST_PLAN.md](docs/TEST_PLAN.md)).
4. The app is launched and the changed screens are actually viewed (Windows: `scripts/screenshot-window.ps1`).
5. Docs and the progress ledger are updated; commit coherent changes.

**Never fabricate** test results, successful integrations, source references or completed functionality. Label work as implemented / verified / mocked / planned. Live integration tests are opt-in and never run with the coding agent's own credentials.

## Dependencies

Only libraries on the owner-approved list in [docs/adr/0002-dependencies.md](docs/adr/0002-dependencies.md) may be added. Anything else — including dev tools and browser downloads — needs the owner's approval first. No paid services or subscriptions.

## Secrets

Never commit secrets, OAuth client secrets, tokens, `.env` files or real personal/academic data. Fixtures must be synthetic. Never paste secrets into chat or logs.
