# Phase 4 — Google Calendar (read-only) — 2026-12-01

Branch: `worktree-agent-aa7951854dee5dec4` (from main @ 27238cc). Spec §11, §18 Phase 4. Algorithm and setup: docs/CALENDAR_SYNC.md. ADR-0010.

## Scope delivered

| Area | Status | Where |
|---|---|---|
| API research (events.list, calendarList.list, Events resource) | Done, dated findings recorded | docs/CALENDAR_SYNC.md §1 |
| Desktop OAuth: loopback 127.0.0.1, PKCE S256, state, timeout, cancel, read-only scopes, offline access | Implemented + tested (fake server) | `providers/google/oauth.rs`, `platform/oauth_loopback.rs` |
| Owner-supplied client ID/secret in OS keychain; debug-only env overrides | Implemented + tested | `services/calendar_sync.rs`, `platform/keychain.rs` |
| Calendar list, selection (primary by default), per-calendar policies (tentative, all-day, privacy) | Implemented + tested | `services/calendar_sync.rs` |
| Staged full sync (paginated), incremental sync, 410 → staged resync, query fingerprint, weekly window roll | Implemented + tested (T22) | same |
| Recurrence instances, moved exceptions, cancelled instances and series | Implemented + tested (T21) | same |
| Shared busy normalization for planner + sync | Implemented (moved from planner.rs) + tested | `domain/busy.rs` |
| Change detection → `planning_revision` bump only on real busy-time change | Implemented + tested (incl. planner preview moving a block) | same |
| Token refresh, 401 retry, rate-limit backoff, `needs_reauth`, Testing-mode 7-day explanation | Implemented + tested | same |
| Disconnect (revoke, keychain delete, stop polling, keep-or-purge cache) | Implemented + tested (T23) | same |
| Polling (launch, every N min, focus debounce, manual), backoff, status/changed events | Implemented; loop itself not unit-tested (thin wrapper over tested `sync_all`) | `platform/calendar_runtime.rs` |
| UI: setup card with steps, connect/cancel, calendars + policies, refresh, disconnect dialog, sidebar status row, planner stale banner | Implemented; screenshots below | `src/features/connections/*` |

## Verified vs mocked vs pending

- **Verified by automated tests (fake Google server):** everything in the table marked "tested". `cargo test`: 109 passed (21 new: 13 calendar sync, 3 busy, 3 oauth, 2 loopback). `npx vitest run`: 16 passed (2 new). `npx tsc --noEmit` clean.
- **Verified in the running app (Windows, fake Google server):** save client ID → Connect → browser → loopback callback → token exchange → keychain (Windows Credential Manager) → sync → busy block in the planner grid, offline/stale banners, disconnect dialog; light and dark.
- **Mocked:** Google itself. The visual review used a local fake OAuth/API server (dev-only script, synthetic events) via `STUDYSPACE_GOOGLE_AUTH_BASE`/`_API_BASE` in a debug build.
- **Pending live (needs owner's Google Cloud Desktop client):** real consent screen, real payload shapes, behaviour of `timeMin`/`timeMax` on the initial full sync followed by `syncToken` (docs are silent; Google's sample does this), Testing-mode expiry after 7 days, Keychain on macOS.

## Decisions

- No staging table: full syncs are staged in memory and applied in one transaction (atomic, simpler). Migration v3 only adds `calendar.is_primary`, `calendar.removed_at`, `sync_state.last_full_sync_at` and two indexes.
- Full-sync window now−7 d … now+180 d (covers the 120-day max planning horizon), rolled by a full resync every 7 days.
- `workingLocation` and `birthday` events are ignored; the user's own `tentative` response is treated like tentative status.
- Unselecting a calendar drops its cached events (minimal retention). Privacy on clears stored titles at once.
- `platform/oauth_loopback.rs` is a separate copy; `providers/chatgpt/oauth.rs` was not touched (Phase 5 refactored it; avoids merge conflicts).

## Shared-file edits (watch at merge)

- `src-tauri/src/lib.rs`: CalendarRuntime managed + `start_polling` in setup (after timer background); `// calendar (Phase 4)` command block after the planner block.
- `src-tauri/src/persistence/db.rs`: `(3, 0003_calendar.sql)` — **renumber to 4** on main (Phase 5 owns 3).
- `src-tauri/src/services/planner.rs`: `EventRow`/`busy_from_events` moved to `domain/busy.rs` (re-exported); `load_events` is now `pub(crate)`. Tentative own-response now follows policy.
- `mod.rs`: services (`calendar_sync`), commands (`calendar`), domain (`busy`), platform (`calendar_runtime`, `keychain`, `oauth_loopback`), providers (`google`).
- Frontend: `ConnectionsOnboarding.tsx` (Google item → `<GoogleCalendarCard compact={!fullCalendar} />`, new `fullCalendar` prop), `ConnectionsSection.tsx` (`<ConnectionsOnboarding fullCalendar />`), `StatusFooter.tsx` (`<CalendarStatusRow />`), `AppShell.tsx` (`<CalendarFocusSync />`), `PlannerPage.tsx` (`<CalendarStaleBanner />`).
- `platform/keychain.rs` adds a `SecretStore` trait; if Phase 5 added its own vault helper, consider unifying.

## Screenshots (scratchpad)

`p4-setup.png`, `p4-setup-steps.png`, `p4-configured.png`, `p4-connected.png`, `p4-dark-connected.png`, `p4-dark-disconnect.png`, `p4-dark-offline.png`, `p4-dark-planner-stale.png`, `p4-planner-busy.png`.

## Design review (one round, 2026-12-01)

Applied: account row with visible "Sync now" and a "…" menu (Change OAuth client…, Setup steps, Disconnect…); collapsible per-calendar policy rows with a one-line summary; inline client-ID form with live format validation, a real console link (system browser) and copy buttons for the scopes; a distinct needs-reauth banner (key icon, Reconnect) in the card and planner; error wording split by kind (offline / Google rate-limiting / Google problem) with one retry control; "Sync now" verb everywhere; the red "Disconnect and delete" when purging plus "Your current plan isn't changed…"; a sync summary line ("16 events from 1 calendar, busy times through …"); busy-block time under the title in compact "11–12:30" form; "Waiting for your browser…" with Cancel during sign-in; the window is brought to the front after the OAuth callback. The card renders as divider-row content (no outer border).

Not applied here by instruction from main: the ChatGPT card wording (P1) and the connections layout (P2-1) — main's Phase 5 versions win at merge.

Revised screenshots: `p4b-reauth-pre.png` (needs-reauth via the real missing-token path), `p4b-connected.png`, `p4b-disclosure.png`, `p4b-menu.png`, `p4b-dialog-keep.png`, `p4b-dialog-delete.png`, `p4b-after-purge.png` (purge disconnect run in-app; vault verified empty afterwards).

## Known issues

- The polling loop starts even with no account (it does no network work then); fine but wakes every N minutes.
- The OAuth browser tab shows a plain confirmation page; there's no deep link back into the app window.
