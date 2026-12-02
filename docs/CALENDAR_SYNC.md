# Google Calendar sync (read-only)

Status 2026-12-01: **implemented and tested against a scripted fake Google server; not yet verified live.** Live verification needs an OAuth client that only the owner can create (§4). No live Google sign-in has been run.

Code: `src-tauri/src/providers/google/{oauth,api}.rs`, `services/calendar_sync.rs` (+ `calendar_sync/tests.rs`), `domain/busy.rs`, `platform/{calendar_runtime,oauth_loopback,keychain}.rs`, `commands/calendar.rs`; UI in `src/features/connections/{GoogleCalendarCard,CalendarStatusRow,useCalendarStatus}.tsx`.

## 1. API facts used (read 2026-12-01)

Sources: Calendar API v3 reference for `events.list`, `calendarList.list` and the `Events` resource; plus the sync guide and native-app OAuth guide read in Phase 0 (docs/AI_INTEGRATION.md companion notes).

| Topic | Finding | How StudySpace uses it |
|---|---|---|
| Incompatible with `syncToken` | `iCalUID, orderBy, privateExtendedProperty, q, sharedExtendedProperty, timeMin, timeMax, updatedMin`; "all other query parameters should be the same as for the initial synchronization" | Incremental requests send only `syncToken`, `singleEvents=true`, `maxResults`, `pageToken`. |
| `singleEvents` | Not on the incompatible list (also not explicitly blessed) | Always `true` in both full and incremental requests (same parameter set). |
| Deleted entries | With `syncToken`, all deletions since the last request are always returned; `showDeleted=false` is not allowed | `showDeleted` is never sent. Cancelled items delete cached rows. |
| Cancelled instances | With `singleEvents=true` + deleted entries, *single instances* of deleted events are returned, not the underlying series; cancelled items are only guaranteed to carry `id`, `recurringEventId`, `originalStartTime` | Delete by `id`; a cancelled item **without** `recurringEventId` (the series itself) also deletes every cached instance with that `recurring_event_id`. |
| Pagination | `nextPageToken` and `nextSyncToken` are mutually exclusive; the sync token is on the last page | Pages are staged; the token is persisted only with the last page, in the same transaction as the data. |
| Expired token | HTTP **410 GONE** → clear storage and full sync without token | Staged full resync; the old cache stays until the resync fully succeeds. |
| Page size | `events.list` default 250, max 2500; `calendarList.list` default 100, max 250 | 2500 / 250. |
| Scopes | `calendarList.list` accepts `calendar.calendarlist.readonly`; `events.list` accepts `calendar.events.readonly` (and broader ones) | Requested: `openid email calendar.calendarlist.readonly calendar.events.readonly`. No write scope, no broad `calendar.readonly`. |
| `status` | `confirmed` (default), `tentative`, `cancelled` | Tentative follows the per-calendar policy. |
| `transparency` | `opaque` (default, busy) / `transparent` (available) | Transparent never blocks time. |
| `eventType` | `default, birthday, focusTime, fromGmail, outOfOffice, workingLocation` | `workingLocation` and `birthday` are ignored; others follow normal rules. |
| `attendees[].self` + `responseStatus` | `needsAction, declined, tentative, accepted` | The user's own response: declined → not busy; tentative → policy. |
| All-day | `start.date` / `end.date` (`yyyy-mm-dd`, end exclusive) | Stored as dates; resolved in the event/calendar time zone with exclusive end. |

**Unverified assumption (to confirm live):** the docs don't say whether `timeMin`/`timeMax` may be used on the *initial* full sync whose token is later used incrementally. Google's own sync sample sets `timeMin` on the full sync only. StudySpace bounds the full sync to **now − 7 days … now + 180 days** (so unbounded recurring series don't expand forever) and runs a **fresh full sync every 7 days** to roll the window forward. The window is part of the query fingerprint (`v1;singleEvents=true;maxResults=2500;window=-7d..+180d`); changing it forces a full resync.

## 2. Sync algorithm

1. **Triggers:** app launch (+3 s), every `preferences.calendar.pollMinutes` (default 5) while the app runs, window focus (debounced 2 min), manual "Refresh now", selecting a calendar, turning privacy off. Overlapping syncs are skipped. Failures back off exponentially (poll × 2ⁿ, max 1 h). Push channels (webhooks) are out of scope (spec §11); nothing syncs while the app is closed or the computer sleeps, and the first sync after wake/launch catches up.
2. **Calendar list:** paginated `calendarList.list`. New calendars are added unselected except the **primary** calendar. Calendars missing from the list are marked removed, unselected, and their events dropped.
3. **Per selected calendar:** full sync if there is no token, the fingerprint differs, or the last full sync is ≥ 7 days old; otherwise incremental.
   - *Full:* all pages are fetched into memory, then one transaction replaces the calendar's cached events and stores the new token (`last_full_sync_at`).
   - *Incremental:* all pages are fetched, then one transaction applies upserts/deletes and stores the next token.
   - *410:* staged full resync as above.
   - A failure records `sync_state.status = 'error'` with the message and leaves the cache and token untouched (T22).
4. **Change detection:** merged busy intervals in `[now, now + horizon]` (via `domain::busy`, the same rules the planner uses) are compared before/after. Only a difference bumps `planning_revision` with reason "calendar changed" and emits `calendar://changed`, which makes the planner show "Plan out of date" with a preview. Re-syncs that change nothing never trigger replanning.
5. **Tokens:** access tokens refresh 60 s before expiry under a mutex; refreshed tokens are written to the keychain in one write. A 401 triggers one forced refresh and retry. Terminal refresh errors (`invalid_grant`, `invalid_client`, …) set the account to `needs_reauth` and stop polling it; cached busy times keep being used and the UI asks to reconnect. An `invalid_grant` 6–8 days after connecting is explained as the Testing-mode 7-day limit.
6. **Rate limits:** 429 or 403 `rateLimitExceeded`/`userRateLimitExceeded`/`quotaExceeded` → up to 3 retries with exponential backoff + jitter, then the poll-level backoff.

### Stored data (minimal)

`calendar_event` keeps only: ids (`account_id, calendar_id, event_id`), `recurring_event_id`, `original_start`, status, transparency, the user's own response, start/end (instant or dates), time zone, etag, updated, and the **title only if privacy mode is off**. Descriptions, locations and attendee lists are never stored. Turning privacy mode on clears stored titles immediately.

### Busy rules (`domain/busy.rs`, shared with the planner)

Busy: opaque, not cancelled, not declined by the user. Tentative (event status or own response): per calendar `tentative_busy` (default on). All-day: per calendar `all_day_busy` (default off). Privacy: label "Busy". App-owned calendars are ignored (P1 calendar writing would create one).

### Disconnect (T23)

`calendar_disconnect(accountId, purge)`: best-effort revoke at `oauth2.googleapis.com/revoke`, delete the keychain entry, mark the account `disconnected` (polling skips it — no network at all once nothing is connected), clear sync tokens. `purge = false` keeps cached events but they stop counting as busy; `purge = true` deletes cached events, calendars and the account row. Nothing is ever deleted on Google.

## 3. OAuth (desktop / installed app)

- System browser; loopback redirect `http://127.0.0.1:<random port>/oauth2/callback` (listener bound to 127.0.0.1 only); PKCE S256; random `state`; 10-minute timeout; user-cancellable.
- `access_type=offline`, `prompt=consent` (always returns a refresh token).
- Token exchange sends `client_secret` only if the owner configured one (Desktop clients are public; Google documents the secret as optional for installed apps and not confidential).
- The ID token comes straight from Google's token endpoint over TLS; StudySpace checks `iss` and `aud` and uses `sub`/`email` only to label the account (OIDC Core §3.1.3.7 permits TLS validation in place of signature checks for this case).
- If the user unticks a scope on Google's consent screen, the grant is revoked and the UI explains both read-only scopes are needed.
- Calendar auth is completely independent of ChatGPT auth (separate keychain entries, separate flows).

## 4. Owner setup (one time, ~5 minutes, free)

1. Go to <https://console.cloud.google.com/> and create a project (e.g. "StudySpace personal").
2. **APIs & Services › Library** → search **Google Calendar API** → **Enable**.
3. **OAuth consent screen** (newer consoles: **Google Auth Platform › Branding / Audience**):
   - User type **External**, app name "StudySpace", your email as support and developer contact.
   - Publishing status **Testing**; under **Audience › Test users** add the Google account whose calendar you'll connect.
4. **Data access** (scopes): add `.../auth/calendar.calendarlist.readonly` and `.../auth/calendar.events.readonly`.
5. **Clients** (or **Credentials › Create credentials › OAuth client ID**) → Application type **Desktop app** → Create. Copy the **Client ID** (ends with `.apps.googleusercontent.com`) and, if shown, the client secret.
6. In StudySpace: **Settings › Connections › Google Calendar** → paste the client ID (and secret) → **Save client ID** → **Connect Google Calendar**, sign in, keep both permission boxes ticked.
7. **Testing-mode limit:** Google expires refresh tokens for Testing-mode apps with calendar scopes after **7 days**; StudySpace will show "Reconnect". Publishing the app to Production removes the limit (Google may require verification for calendar scopes before showing it to other users; for personal use, staying in Testing and reconnecting weekly also works).

The client ID/secret are stored in the OS keychain (`com.studyspace.desktop` / `google-oauth-client`), never in the repo, the database or backups. For development only, debug builds also read `STUDYSPACE_GOOGLE_CLIENT_ID` (and `STUDYSPACE_GOOGLE_CLIENT_SECRET`), and `STUDYSPACE_GOOGLE_AUTH_BASE` / `STUDYSPACE_GOOGLE_API_BASE` to point at a local fake server; release builds ignore all of these.

## 5. Verification status

| Item | Status |
|---|---|
| Full/incremental/410/pagination/cancellations/recurrence/policies/disconnect | Verified with the fake server (`cargo test calendar_sync`) |
| New meeting → revision bump → preview moves the block | Verified (integration test with the real planner service) |
| Token refresh, 401 retry, `needs_reauth`, Testing-mode message | Verified with the fake server |
| PKCE S256 + 127.0.0.1 loopback + scope check | Verified end-to-end against the fake token endpoint |
| Real Google consent, real event shapes, initial-window `timeMin`/`timeMax` + `syncToken` behaviour | **Pending live test** (needs owner credentials) |
| Keychain storage | **Windows: verified** (debug build stored and read the client ID and tokens in Credential Manager during the visual test; entries removed afterwards). macOS Keychain: pending a real Mac |
| App flow end-to-end (save client ID → Connect → browser → loopback → token → sync → busy blocks in planner → offline/stale banners → disconnect dialog) | **Verified in the running Windows app against the local fake Google server** |
