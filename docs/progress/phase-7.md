# Phase 7 — Cheat sheets, “Add to cheat sheet”, Markdown export, backup/restore

Date: 2026-12-02 · Branch: worktree-agent-aee8b3a021887d439 (from main @ 67743f8)

## Scope (spec §9, §14, §17; T10, T24, T28)

| Item | Status | Where |
|---|---|---|
| Rich-text allowlist sanitizer, plain text, Markdown export/escaping, light Markdown → HTML | Implemented + tested | `src-tauri/src/domain/rich_text.rs` |
| Sheets (course sheet + chapter sheets), CRUD, archive-only-when-empty | Implemented + tested | `services/cheatsheets.rs` |
| Entries: categories, sanitized HTML + plain text, topic, source refs (validated to the course), provenance, `edited` + `edit_version` (optimistic concurrency) | Implemented + tested | `services/cheatsheets.rs` |
| Idempotent save by request id (T10), normalized duplicate detection → Merge / Keep both / Cancel | Implemented + tested (Rust + Vitest) | `entry_save`, `entry_merge`, `parts.tsx` |
| Placeholder entries never contain the answer; answer added only on request after submission/reveal; edited text never overwritten | Implemented + tested | `draft_from_source`, `entry_add_answer`, server guard in `validate_draft` |
| Derived views: all, chapters, weak topics, formulas, definitions, exam review (condensed) — non-destructive | Implemented + tested | `entry_list` |
| Pin, keyboard reorder (menu + ⌥⌘↑/↓, within a sheet), search (escaped LIKE) | Implemented; reorder/search tested in Rust | `CheatSheetsView.tsx` |
| AI “Suggest entry” + “Suggest a rewrite” (proposal only; Replace / Add below / Discard), validated with `validate_cheat_entry`, Demo-labelled under the mock provider | Implemented; exercised with the mock provider | `suggest`, `CheatSheetsView.tsx` |
| TipTap editor (StarterKit incl. Link, Mathematics/KaTeX), sanitized output | Implemented; verified visually | `EntryEditor.tsx` |
| `AddToCheatSheetButton` (Phase 6 contract) incl. chat source in the tutor | Implemented; question flow covered by Vitest, chat flow verified visually | `AddToCheatSheet.tsx`, `TutorTab.tsx` |
| Markdown export of a sheet/view to a user-chosen `.md` | Implemented + tested (escaping) | `export_markdown` |
| Full backup (scrubbed snapshot + files + SHA-256 manifest) | Implemented + tested + verified live (Windows) | `services/backup.rs` |
| Restore: staged inspect → confirm → pre-restore copy → atomic DB swap (`Db::replace_from`) → files swap → rollback | Implemented + tested (T24, T28) + verified live (Windows) | `services/backup.rs`, `persistence/db.rs`, ADR-0010 |
| Settings › Data & backup UI | Implemented; verified visually | `features/backup/DataSection.tsx` |

## Commands run (final)

- `cargo test --lib` → **163 passed**, 0 failed (37 new in Phase 7: 11 rich_text, 14 cheatsheets, 6 backup, plus helpers)
- `npx tsc --noEmit` → clean
- `npx vitest run` → 6 files, **31 passed** (richHtml 6, AddToCheatSheet 3 new; no unhandled errors)
- `npx vite build` → OK
- `npx tauri build --debug --no-bundle` → OK (Windows)

## Verified in the running app (Windows 11, light + dark, synthetic data)

Cheat-sheet list (pinned first, chips, KaTeX), exam review, weak topics, formulas view, new entry with inline formula, Demo suggestion → save → duplicate prompt, tutor “Add to cheat sheet” → preview → “In cheat sheet”, real backup to a `.zip` via the native save dialog, real restore via the open dialog (inspection table, confirmation, pre-restore copy written, reload shows restored data), cancelled restore discards staging.

## Problems found and fixed during visual testing

1. **CSP blocked KaTeX layout** (affects every feature that renders HTML with inline styles): Tauri injected a hash for the inline `<style>` in `index.html` into `style-src`, which makes browsers ignore `'unsafe-inline'`; `style` attributes inserted via `innerHTML` were dropped, so fractions/subscripts overlapped. Fixed with `dangerousDisableAssetCspModification: ["style-src"]` (script-src protection unchanged; see SECURITY §10).
2. Nested `<form>` for the editor's link/formula field — Enter did nothing. Replaced with a group that handles Enter/Escape.
3. Chat-derived titles kept Markdown markers (`**`). Now converted to plain text (test added).
4. Card-in-card border when the entry form is shown inside the popover. `bare` variant.
5. Vitest on `main` was also collecting tests from `.claude/worktrees/*` (inflated counts). Excluded in `vite.config.ts`.

## Design review (#7) outcome

Both P1 applied: chat "Add to cheat sheet" now opens the editable preview **inline under the answer** in one click (popover placement, used by practice, can't be dismissed by stray clicks/Esc while editing); backup defaults to the last backup folder or Documents, shows the file name with Show in Finder/Explorer, and the toast no longer says "0 files".
P2 applied: reading-width list, two-column Exam review, word-boundary titles (60 / 120 chars, no trailing colon), merge preview before changing an entry, Suggest form labels, restore table flags data you'd lose ("−2") and says what, restore-complete dialog reloads on any close and offers Show in Finder/Explorer, "View" toast action + "In cheat sheet" open the entry (`?entry=` deep link), editor shortcuts in tooltips (+ ⌘K link).
Decisions approved with guards: inline editing (⌘↵/⌘S save, Esc asks before discarding), placeholders don't repeat a short question (no italic note), reorder items stay visible but disabled with an explanation, pin toggle with aria-pressed + tooltip.
macOS notes applied: no autocorrect/spellcheck/Grammarly in the LaTeX field, editor ⌘Z never bubbles to global undo.
Deferred: navigation-away guard for dirty editors, one-editor-at-a-time enforcement, drag handles for reorder, `.ssbackup` file-type registration, drop-to-restore, `\text{}` auto-wrapping and a display-formula insert option, Print/PDF for Exam review.

## Not verified / mocked / pending

- Live ChatGPT suggestions (mock provider only, per instructions).
- The question-source popover inside the practice screen (Phase 6 renders it; logic covered by `AddToCheatSheet.test.tsx`).
- macOS: file dialogs, KaTeX fonts in WKWebView, the `rename`-based files swap on APFS (expected to work; same-volume renames).
- Restore onto a *different machine* is simulated with a fresh data directory (T24).
- Playwright UI tests still deferred.

## Shared-file edits (watch at merge)

- `src-tauri/src/lib.rs`: `// cheatsheets (Phase 7)` and `// backup (Phase 7)` command blocks before `.build(...)`.
- `src-tauri/src/{services,commands,domain}/mod.rs`: `cheatsheets`, `backup`, `rich_text`.
- `src-tauri/src/persistence/db.rs`: new `Db::replace_from`.
- `src-tauri/tauri.conf.json`: `app.security.dangerousDisableAssetCspModification: ["style-src"]`.
- `src/app/routes.tsx`: `/cheatsheets` → `CheatSheetsPage`.
- `src/features/tutor/TutorTab.tsx`: `onAddToCheatSheet` prop removed; assistant messages render `AddToCheatSheetButton` (chat source).
- `vite.config.ts`: Vitest `exclude` adds `.claude/**`, `src-tauri/**`.
- No migration (uses schema v1 cheat tables; `app_meta.last_backup_at` key).
