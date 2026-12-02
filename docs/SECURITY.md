# StudySpace — Security and Privacy

**Scope:** single-user, local-first desktop app. **Status labels:** implemented / planned.

## 1. Assets and trust boundaries

| Asset | Where | Protection |
|---|---|---|
| ChatGPT OAuth tokens (access, rotating refresh, ID) | OS vault only | Keychain / Credential Manager via `keyring`; never in DB, logs, IPC, exports, backups |
| Google OAuth tokens (Phase 4) | OS vault only | same |
| Course data, attempts, sessions, calendar cache | `<app-data>/studyspace.sqlite3` | OS user account + full-disk encryption (not app-encrypted) |
| Imported documents | `<app-data>/files/` | managed copies, path-validated |
| User machine | — | no remote code, no shell, least-privilege IPC |

Boundaries: **renderer** (untrusted-ish UI, treated as if compromisable) ↔ **Rust core** (validates every command) ↔ **network** (OpenAI, Google only, HTTPS/rustls) ↔ **untrusted content** (imported documents, model output, calendar data).

## 2. Threats and controls

| Threat | Control | Status |
|---|---|---|
| Script injection in the webview (via documents, model output, calendar text) | Restrictive CSP (below); React escaping; rich text sanitized with DOMPurify before render and sanitized again on write (`cheat_entry.body_html`); no `dangerouslySetInnerHTML` without sanitization; external links open in the system browser via `opener` | CSP implemented; sanitization planned with cheat sheets/tutor |
| Renderer abusing IPC | Only typed StudySpace commands; no `fs`, `shell`, `http` plugins; every command validates ids, ownership (same-course checks) and bounds server-side | Implemented for existing commands |
| Prompt injection in uploaded documents (T27) | Documents and model output are **data**: the model only proposes; backend validates structure, citations (must be ⊂ evidence sent), scope and scores; no tool execution, no model-controlled writes, no browsing; actions require user confirmation via normal commands | Design; enforced in Phase 5–6 |
| Fabricated sources/grades (T05) | Citation membership checks, rubric-id checks, backend-computed scores, errors never become zero grades | Phase 6 |
| OAuth interception / CSRF | System browser; loopback listener bound to **127.0.0.1 only** on an ephemeral port; random `state` (validated) and `nonce` (checked in ID token); PKCE S256; 10-minute timeout; ID token signature (JWKS, RS256 only), issuer, audience, expiry verified; no client secret embedded | Implemented (`providers/chatgpt/oauth.rs`, tested) |
| Token leakage | Vault-only storage; `TokenSet` `Debug` redacts secrets (tested); error messages strip URLs (`without_url()`); tokens never cross IPC | Redaction implemented; vault integration Phase 5 |
| Path traversal / unsafe files | `platform::files::resolve_managed` rejects absolute paths and `..`/root/prefix components (tested); MIME/signature validation, size limits, no macro execution, no archive expansion without limits | Path check implemented; import checks Phase 5 |
| Spreadsheet formula injection in CSV exports | Prefix cells starting with `= + - @ \t \r` with `'` | Planned (Phase 7) |
| Silent costs | No paid API provider implemented; no fallback; no background quota use | Implemented by design |
| Data loss / corruption | Transactions for multi-statement writes; migrations transactional with pre-migration backup; backups via SQLite backup API; restore via staging + validation + backup of current | Migration path implemented; backup/restore Phase 7/9 |
| Unauthorized calendar changes | Read-only scope by default; optional writes (P1) only to an app-owned calendar after explicit consent | Planned |
| Supply chain | Lockfiles committed; owner-approved dependency list ([ADR-0002](adr/0002-dependencies.md)); actions pinned to major versions; no CDN/remote scripts or fonts | Implemented |

## 3. Content Security Policy (`src-tauri/tauri.conf.json`)

```json
"csp": {
  "default-src": "'self'",
  "script-src": "'self' 'wasm-unsafe-eval'",
  "style-src": "'self' 'unsafe-inline'",
  "img-src": "'self' data: blob:",
  "font-src": "'self' data:",
  "worker-src": "'self' blob:",
  "connect-src": "ipc: http://ipc.localhost",
  "object-src": "'none'",
  "base-uri": "'none'",
  "frame-ancestors": "'none'",
  "form-action": "'none'"
},
"freezePrototype": false
```

No remote origins: the renderer cannot reach the network at all; all network I/O happens in Rust. `wasm-unsafe-eval` and `blob:` workers exist for PDF.js; `unsafe-inline` styles for Radix positioning/dynamic widths.

## 4. Capabilities (`src-tauri/capabilities/default.json`)

```json
"windows": ["main"],
"permissions": [
  "core:default",
  "core:window:allow-start-dragging", "core:window:allow-set-theme", "core:window:allow-theme",
  "core:window:allow-set-background-color",
  "core:event:default",
  "dialog:allow-open", "dialog:allow-save",
  { "identifier": "opener:allow-open-url", "allow": [{ "url": "https://*" }, { "url": "mailto:*" }] },
  "opener:allow-reveal-item-in-dir"
]
```

Phase 9 (2026-12-02) removed `dialog:allow-ask`, `dialog:allow-confirm`, `dialog:allow-message` and `notification:default`: nothing in the renderer used them.

No filesystem, shell, process, HTTP or SQL plugins are exposed. File imports return paths from the native dialog to Rust commands, which copy and validate them.

## 5. Logging and diagnostics

- `tracing` with `studyspace_lib=info` by default (`RUST_LOG` overrides). Logs never include tokens, auth headers, raw calendar descriptions or course excerpts.
- Errors carry a `correlationId` shown to the user only behind "Copy details".
- **No telemetry**, no analytics service, no crash reporter.

## 6. Data at rest and backups

- The SQLite database and managed files are **not encrypted by StudySpace**; protection relies on the OS account and full-disk encryption (FileVault on macOS, BitLocker/Device Encryption on Windows). Users are told this in onboarding (data location) and the README.
- Backups (planned) contain the database snapshot, files and a hash manifest — **never credentials**. Restoring requires reconnecting ChatGPT/Google. Optional encrypted backups are future work.
- Users can export and delete their data and disconnect each service independently.

## 7. Distribution

- macOS builds are **ad-hoc signed, not notarized** ([ADR-0004](adr/0004-macos-target-and-signing.md)). Users must approve the first launch (README). Implications: no Apple-verified publisher identity; users should only install builds from this repository's CI artifacts/releases; we never instruct users to disable Gatekeeper globally.
- No secrets are embedded in binaries or CI artifacts; CI needs no secrets.
- Windows installer is unsigned; SmartScreen may warn.

## 8. Accessibility as a safety property

Status is never color-only; focus is always visible; destructive actions require confirmation naming the object, with archive as the reversible alternative.

### `freezePrototype` disabled (2026-12-01, Phase 2)

Tauri's `freezePrototype: true` froze `Object.prototype` and a bundled dependency failed at load with
`TypeError: Cannot assign to read only property 'valueOf' of object '#<Object>'`, leaving production
builds blank (only `tauri dev` had been exercised before). It is now `false`. Mitigations that remain:
restrictive CSP with no remote scripts, no `eval`, least-privilege capabilities, typed IPC with backend
validation, and untrusted content rendered as text or sanitized HTML. `src/boot-error.ts` now renders a
readable startup error instead of a blank window if the app fails to load.
## 9. Phase 5 controls (documents and AI)

| Threat | Control | Where |
|---|---|---|
| Malicious / mislabelled uploads | Extension + content signature (`%PDF-`, UTF-8 without NUL); 200 MB limit; Office/images rejected with guidance; files are copied, never opened by the OS or executed | `services/documents.rs::classify`, `import_file` |
| Path traversal via stored paths | Managed paths are relative and content-addressed; `resolve_managed` rejects absolute/`..` paths | `platform/files.rs` |
| Arbitrary file reads | `document_import` reads only the user-chosen path (dialog / drag-drop), validates it, and copies it; there is no generic read command — `document_read_bytes` only returns managed copies by version id | `commands/documents.rs` |
| PDF exploits in the renderer | PDF.js legacy build in a Web Worker; no PDF scripting (QuickJS not shipped); same-origin assets only; existing CSP unchanged | ADR-0008 |
| FTS query injection | User text → quoted alphanumeric terms joined with OR; passed as a bound parameter | `domain/fts.rs` (tested) |
| Prompt injection in documents / answers (T27) | Material is placed in delimited `<course_materials>` blocks with delimiter/label forgery neutralized; instructions state it is untrusted; the model has no tools and its output is text only; all structured output is validated; no command executes model-proposed actions | `services/ai_context.rs`, `prompts/*.v1.md`, tests in `ai_context`/`tutor` |
| Cross-course leakage (T01) | Retrieval filters `chunk_fts.course_id` and `document.course_id` before ranking; pinned chunks are re-checked against the course | `services/documents.rs::search`, `ai_context::pinned` |
| Fabricated sources / grades (T05) | Citations must reference supplied chunks; out-of-range awards rejected; score computed by the backend | `domain/ai_contracts.rs`, `services/tutor.rs::resolve_citations` |
| Token exposure | Tokens only in the OS credential vault (`keyring`); in-memory cache behind a mutex; never in SQLite, logs, IPC, or backups; `TokenSet` Debug redacts | `providers/ai/token_store.rs` |
| Model-output XSS | Tutor Markdown: HTML-escaped first, minimal constructs, DOMPurify allow-list, no links | `features/tutor/markdown.ts` (tested) |
| Silent paid usage | No API-key provider; quota errors are surfaced, never retried or rerouted | ADR-0009 |
| External link opening | `opener:allow-open-url` scoped to `https://*` and `mailto:*`; the only link opened programmatically is the ChatGPT "Manage usage" page | `capabilities/default.json` |


## 10. Phase 7 controls (cheat sheets, backup/restore)

- **Rich text sanitization (defence in depth).** Cheat-sheet HTML is sanitized on every write by `domain/rich_text.rs` (own allowlist tokenizer; no sanitizer crate is approved): allowed tags `p br strong b em i u s code pre blockquote ul ol li h2 h3 h4 a span div hr`; attributes only `a[href]` (http/https/mailto after stripping control/whitespace characters and decoding entities) and math `data-type`/`data-latex` on `span`/`div`; `script style iframe object embed svg math template noscript textarea …` are dropped *with their content*; unknown tags are dropped but their text kept and escaped; attribute values are re-escaped; output is re-balanced. Tests cover script/on*/`javascript:` (incl. entity-obfuscated)/`data:`/svg/iframe/attribute break-out. The renderer sanitizes again with a private DOMPurify instance (same allowlist) and renders math with KaTeX (`trust: false`).
- **Placeholder entries never leak answers.** Drafts are built server-side; a question-only placeholder contains just the question text. Saving an answer-bearing entry (`correct_answer`) for a question is refused unless the answer was revealed (attempt becomes assisted) or an attempt was submitted.
- **CSP `style-src` injection disabled** (`app.security.dangerousDisableAssetCspModification: ["style-src"]`). Tauri otherwise appends hashes for inline `<style>` blocks (index.html has one to prevent the launch flash); a hash makes browsers ignore `'unsafe-inline'`, which silently blocked `style` attributes inserted via `innerHTML` — KaTeX positions fractions/sub-scripts that way, so all math rendered as overlapping glyphs. Script injection protection (`script-src` nonces/hashes) is untouched. Exposure is unchanged: `style-src 'unsafe-inline'` was already the intended policy, and both sanitizers (Rust allowlist and DOMPurify) strip `style` attributes from any user- or model-supplied HTML.
- **Markdown export** escapes Markdown syntax in text and link targets; files are written to the user-chosen path via temp file + rename.
- **Backups contain no credentials** (see DATABASE_SCHEMA §5). **Restore** treats the archive as untrusted: allowlisted names, zip-slip and link rejection, size limits, manifest SHA-256 verification, SQLite integrity check, schema-version guard, explicit two-step confirmation, pre-restore copy and rollback.

## 11. Google Calendar (Phase 4)

- **Least privilege:** scopes `calendar.calendarlist.readonly` + `calendar.events.readonly` (+ `openid email`); no write scope. A grant missing either calendar scope is revoked and rejected.
- **OAuth:** system browser; loopback listener bound to `127.0.0.1` only, random port, `state` check, PKCE S256, 10-minute timeout, user cancel. The ID token is used only to label the account (issuer and audience checked).
- **Secrets:** the owner's client ID/secret and per-account tokens live only in the OS keychain (`google-oauth-client`, `google:<accountId>`); never in SQLite, logs, IPC responses or backups. `Debug` impls redact them. The renderer only sees a 12-character client-ID hint.
- **Minimal data:** cached events keep times, status, transparency, own response and (unless privacy mode is on) the title. No descriptions, locations or attendees.
- **No remote writes:** StudySpace never modifies Google data; disconnect revokes locally held tokens and optionally purges the local cache.
- **Dev overrides** (`STUDYSPACE_GOOGLE_*`) are compiled in but only honoured when `cfg!(debug_assertions)`.

## 12. Phase 9 security audit (2026-12-02)

Scope: spec §16 against main @ dfbed24 plus the Phase 9 branch. Method: config review, code reading (grep of every `tracing` call, env override, export writer and IPC status DTO), automated tests added in this phase, `npm audit`. Some findings belong to the independent review and are fixed on its branch, not here.

| ID | Area | Finding | Status |
|---|---|---|---|
| S9-1 | Capabilities | `dialog:allow-ask/confirm/message` and `notification:default` granted but unused. | **Fixed** — removed (least privilege). |
| S9-2 | Capabilities | `opener:allow-reveal-item-in-dir` has no path scope; the renderer can ask Finder/Explorer to reveal any path. Reveal only, never open or execute. | Accepted (low). Used for "Show in Finder" after a backup. |
| S9-3 | CSP | `script-src 'self' 'wasm-unsafe-eval'` (PDF.js decoders); `style-src 'unsafe-inline'` with `dangerousDisableAssetCspModification: ["style-src"]` (see §10, R16). `connect-src` is IPC only; network calls happen in Rust. `object-src`, `base-uri`, `frame-ancestors`, `form-action` all `'none'`. | Accepted; re-reviewed. |
| S9-4 | Secrets in IPC | Status DTOs returned to the renderer could leak tokens or registration IDs. | **Verified + guarded** — `tests/phase9_safety.rs` serializes `ai_status` and `calendar_status` with secrets present in the DB/vault and asserts no token-like keys or values; the Google client ID is shown only as a 12-character hint; the issued ChatGPT client ID and host ID never leave Rust. |
| S9-5 | Logs | Logs could contain tokens or private excerpts. | **Verified** — all 18 `tracing` calls reviewed. They log paths, migration versions, error messages built from status codes and validator field names, and `reqwest` errors via `without_url()`. No tokens, auth headers, answer text, document excerpts or calendar text. `TokenSet` has a redacting `Debug`. |
| S9-6 | Env overrides | Endpoint overrides could redirect OAuth in release builds. | **Verified** — `STUDYSPACE_GOOGLE_AUTH_BASE`, `STUDYSPACE_GOOGLE_API_BASE`, `STUDYSPACE_GOOGLE_CLIENT_ID/SECRET` are honoured only under `cfg!(debug_assertions)`. `STUDYSPACE_DATA_DIR` works in all builds (data location only, used for testing and owner smoke tests). ChatGPT endpoints have no env override. |
| S9-7 | CSV exports | Formula injection in time-log and revision CSV. | **Verified** — both use `time_analytics::csv_cell` (prefixes `= + - @ TAB CR`, RFC 4180 quoting), with unit tests in each service. |
| S9-8 | Paths and archives | Managed-path traversal and zip-slip. | **Verified** — `platform::files::resolve_managed` rejects absolute and `..` paths (tested); backup restore rejects zip-slip, absolute paths and tampered hashes (Phase 7 tests). |
| S9-9 | Renderer-supplied file paths (L3) | Backup and import commands accept paths from the renderer. | **Fixed** (merged 2026-12-02, see §13) (independent review). |
| S9-10 | 401 handling (M6) | A 401 from the AI API was not followed by a token refresh. | **Fixed** (merged 2026-12-02, see §13). |
| S9-11 | Token rotation persistence (M7) | Rotated refresh tokens might not be persisted atomically in all paths. | **Fixed** (merged 2026-12-02, see §13). |
| S9-12 | Dependencies | `npm audit --omit=dev`: **0 vulnerabilities**; `npm audit` (incl. dev): **0**. `cargo audit` is not installed (not on the approved tool list). | Recommendation: add `cargo audit` (or `cargo deny`) to CI after owner approval. |
| S9-13 | Crash safety | A kill during a write or migration could corrupt data. | **Verified** — `tests/phase9_safety.rs` aborts a child process mid-transaction and mid-migration (real `abort()`, OS releases locks); reopening loses only the uncommitted work, completes the migration once and passes `PRAGMA integrity_check`. |

### Destructive actions: confirmation and recovery

| Action | Confirmation | Recovery |
|---|---|---|
| Delete course permanently | Dialog previews dependent records; requires typing the course code | None after commit (intended). Archive is offered first and is fully reversible; time logs are kept as uncategorized. |
| Archive course / chapter | None (non-destructive) | Restore; toast offers Undo. |
| Remove topic from inventory | None (soft delete via `archived_at`) | Data retained; not shown in the UI yet (future: restore list). |
| Remove document | None (soft delete) | Toast offers Undo; history and citations kept. |
| Delete document permanently (purge) | Confirmation dialog | None after confirm (intended); citations show "Source unavailable". |
| Discard timer session | Confirmation dialog | None after confirm (intended). |
| Delete / edit a saved session | Edit panel; audit row kept | Every edit appends to `session_audit`. |
| Cheat-sheet edits | Esc/Cancel ask before discarding; leaving the page asks (Phase 9 guard) | Edited entries keep `edit_version`; merges are previewed first. |
| Disconnect ChatGPT / Google | Google: dialog with optional "delete cached events" | Reconnect; remote data is never deleted. |
| Restore backup | Inspect summary + destructive confirmation naming the action | Pre-restore copy in `backups/pre-restore-<ts>/`; automatic rollback on failure. |
| Apply plan / replan | Preview with diff; stale previews rejected | Undo restores the prior future plan; history is never modified. |
| Database migration | Automatic | Pre-migration backup via the SQLite backup API; newer schemas refused. |
## 13. Independent review fixes (2026-12-02)

An independent review of the security-relevant modules found no critical issues; the following were fixed (details and tests: docs/progress/review-fixes.md).

- **No renderer file paths (L3).** Commands no longer accept filesystem paths from the renderer. Native open/save dialogs run from Rust (`file_pick_open`, `file_pick_save`) and OS drag-and-drop paths are captured from the window event in Rust; both issue opaque, single-use, purpose-bound tokens that expire after 15 minutes (`platform/file_grants.rs`). Import, backup export/inspect and all exports (Markdown, ICS, CSV) take a token; save tokens enforce the file extension. The renderer capability no longer includes `dialog:allow-open`/`dialog:allow-save`. A compromised renderer can only touch files the user explicitly picked or dropped, for that purpose.
- **Auth error classification (M6).** HTTP 401/403/429 decide the error class before any body error code, so an expired token always triggers one refresh-and-retry and, if that fails, `needs_reauth` — never repeated retries with a dead token.
- **Rotated tokens (M7).** After a successful refresh the rotated token set replaces the in-memory copy even if the keychain write fails (the old refresh token is invalid server-side); the write is retried on the next access and the connection shows a status note meanwhile. `install_tokens` takes the cache lock before writing the vault; Google `disconnect` holds the token lock while revoking and deleting.
- **Loopback listeners.** A request with the wrong `state` (or malformed) gets 400 and is ignored; the sign-in keeps waiting for the genuine redirect, so a local process can no longer abort a sign-in.
- **Rich-text sanitizer.** Self-closing and unclosed dangerous elements now remove only themselves (no silent data loss); `http:` links (not openable under the https/mailto opener scope) render as plain text with the URL visible. No XSS bypass was found; all prior vectors still pass.
- **Restore safety (L4/L5).** A restore journal makes a crash mid-swap recoverable at the next launch (rollback to the pre-restore copy, or finish cleanup); backup verification rejects duplicate entries and compares manifest path sets.

