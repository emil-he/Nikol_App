# Phase 9 — Stabilization, accessibility, recovery, security, packaging

Branch from main @ dfbed24 (Phases 0–8 merged). Date: 2026-12-02. Spec §16, §17, §18 Phase 9, §19 (T12, T26, T28).

The independent code review's correctness fixes are being made on a separate branch. This phase deliberately did **not** touch the functions that branch owns:
- timer pause/stop/discard/checkpoint
- scheduler allocation/validate
- planner apply/undo
- practice evaluate/finish/cancel/reveal
- cheat-sheet answer_allowed/draft
- ChatGPT error mapping and token cache
- calendar disconnect
- `oauth_loopback`
- backup restore/manifest
- rich_text
- the path-taking backup/import commands

## Scope and status

| Item | Status | Evidence |
|---|---|---|
| Keyboard / a11y pass | Done (code audit + automated) — manual VoiceOver/Narrator pending | All 54 icon-only buttons carry `aria-label`. Charts have `role=img` and table views. Overlays are Radix/Inspector (Esc + focus return). Fixes below. |
| Token contrast + dark-block test | Done | `src/styles/tokens.test.ts` (64 cases) |
| Frontend coverage | Done | 49 → 142+ Vitest tests (see TEST_PLAN §13) |
| Recovery / data safety (T28, T12) | Done | `src-tauri/tests/phase9_safety.rs`: child-process `abort()` mid-write and mid-migration; multi-service partial-write rollback. T12 tests (Phase 2) re-verified passing. |
| Destructive-action inventory | Done | SECURITY.md §12 table |
| Security review | Done | SECURITY.md §12 (S9-1 … S9-13) |
| Performance | Done (measured) | TEST_PLAN §13: every path < 200 ms in release; no indexes needed |
| Leftover design items | Done | Narrow planner titles; settings nav follows scroll; unsaved-changes guard; live toolbar connection indicator |
| Release workflow | Done (not yet run — needs a tag push) | `.github/workflows/release.yml` |
| Version 0.9.0 + consistency check | Done | `src/test/version.test.ts` |
| macOS bundle / dmg layout | Done (config only) | `tauri.conf.json` `bundle.macOS.dmg` |
| Real-Mac checklist | Done (document) | `docs/MAC_SMOKE_TEST.md` |
| README install/release | Done | README › Install, Releasing |

## Fixes made

1. **Settings number fields** silently reverted out-of-range input. They now keep the input and show an announced inline error (`role=alert`, `aria-invalid`, described-by). Escape restores the saved value.
2. **Settings section nav** didn't follow scrolling. It now uses an IntersectionObserver, `aria-current="location"`, and moves focus to the section on click.
3. **Toolbar ConnectionIndicator** (sidebar collapsed) only knew ChatGPT. It now reflects ChatGPT and Calendar, shows a warning badge when either needs attention, and opens Settings › Connections.
4. **Planner:** narrow blocks showed only "FIN 301…"; they now show the task part of the title (`displayTitle`). The full title stays in the accessible name.
5. **Unsaved cheat-sheet edits** were lost when navigating away via the sidebar or shortcuts. `UnsavedChangesGuard` (data-router `useBlocker`) now asks first.
6. **Native time inputs** truncated "09:00 AM" in 12-hour locales and showed "--:-- --" when empty. Replaced by a shared typed `TimeInput` (design review #9).
7. **Capabilities:** removed the unused `dialog:allow-ask/confirm/message` and `notification:default`.
8. **jsdom test setup:** `matchMedia` and element scrolling polyfills.

## Commands run (results)

| Command | Result |
|---|---|
| `npx tsc --noEmit` | clean |
| `npx vitest run` | 19 files, **173 tests passed** |
| `cargo test` (src-tauri) | lib 220 passed; `phase9_safety` 5 passed (2 child helpers ignored by design); `perf` ignored by design |
| `cargo test --release --test perf -- --ignored --nocapture perf` | 1 passed; numbers in TEST_PLAN §13 |
| `npx tauri build --debug --no-bundle` | OK (Windows) |
| `npm audit --omit=dev` / `npm audit` | 0 vulnerabilities / 0 vulnerabilities |
| `cargo audit` | not run — not installed and not on the approved list (recommendation) |

## Screenshots (Windows, light and dark)

`p9-number-error-{light,dark}.png`, `p9-guard-{light,dark}.png`, `p9-collapsed-{light,dark}.png`, `p9-planning.png` in the session scratchpad. Design review: see the "Design review" note below.

## Still requires the owner

- Run `docs/MAC_SMOKE_TEST.md` on a real Mac. This covers:
  - Gatekeeper
  - traffic-light alignment (y=19 unconfirmed)
  - menu-bar timer, close/⌘Q
  - Keychain prompts
  - PDF/KaTeX rendering, file dialogs, drag-and-drop
  - sleep/wake gap detection
  - VoiceOver
- Live in-app ChatGPT sign-in, including the `json_schema` capability result and revocation.
- Google Calendar: create the Desktop OAuth client and connect.
- Push a `v0.9.0` tag to exercise `release.yml`, then review and publish the draft release.
- Decide on `cargo audit` / `cargo deny` in CI (needs a new tool approval) and on Apple signing/notarization.

## Design review #9 (2026-12-02)

Light and dark screenshots of the number-field error, the unsaved-changes dialog and the collapsed-sidebar indicator: **no P1**, 5 P2, 7 P3.

Applied:
- **P2-1** Cross-field validation: shortest ≤ longest block. The error re-checks when the partner changes.
- **P2-2** One shared typed `TimeInput` (`src/components/ui/time-input.tsx`) replaces all four native `type="time"` fields: availability rules, preferred start/end, date-only cutoff, planner date-time. Empty optional fields show "Any time". It accepts "9", "930", "9:30 pm", "21:30" and formats in the locale's 12/24-hour style.
- **P2-3** The unsaved-changes dialog names the entry and offers Keep editing · Discard changes · **Save and leave** when the entry can be saved. Otherwise it says why ("it needs a body"). A duplicate keeps you on the page.
- **P2-5** Busy blocks are back out of the tab order (no tab-stop bloat). The Agenda view lists them for keyboard users.
- **P3-1** Day-name tooltips on M T W T F S S (aria-pressed already present).
- **P3-2** Specific names for repeated controls ("Weekdays start time", "Remove Weekdays (study window)").
- **P3-3** Number errors say "Not saved." and show the saved value.
- **P3-4** Errors are announced through a persistent polite live region, not a re-firing `role=alert`.

Deferred (recorded in the ledger):
- **P2-4** Guard on window close / ⌘Q and the inline prompt for in-page view switches. This touches the Phase 2 close/quit runtime, which the review-fixes branch is also changing.
- **P2-5 follow-up** Roving-tabindex week grid.
- **P3-5** Connection status popover.
- **P3-6 / P3-7** macOS layout checks (on MAC_SMOKE_TEST).
- Preferred start/end cross-check.
