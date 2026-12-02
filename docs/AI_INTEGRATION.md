# StudySpace — AI Integration

**Decision:** AI runs on the user's own ChatGPT Plus/Pro plan via OpenAI's official **Sign in with ChatGPT** (open-source token-sharing flow). No API key, no separate billing, no paid fallback ([ADR-0006](adr/0006-ai-provider-siwc.md)). A deterministic **MockProvider** keeps every local feature usable when not connected.

## 1. Feasibility result (Phase 0) — **VERIFIED 2026-12-01**

Run: `cargo run --example siwc_poc` (`src-tauri/examples/siwc_poc.rs`) on Windows 11, owner signing in with their own account in the system browser, with the owner's explicit consent. Observed output, summarized exactly:

| Step | Observed |
|---|---|
| Authorize (dynamic registration, `client_id=dynamic_agent_client`, `agent_name_hint=StudySpace`, `ext_agent_host_id=urn:uuid:…`, PKCE S256, loopback `http://127.0.0.1:<port>/auth/callback`) | Callback received; **issued client id present: true** |
| Scopes in callback and token response | `chatgpt.tokens.use.direct email offline_access openid profile resource.invoke` — **plan-usage scope granted** |
| Token exchange | OK; **refresh token issued** |
| ID token | **Verified** — RS256 signature via JWKS, issuer, audience (= issued client id), nonce |
| `GET /v1/models` | 10 models listed: gpt-6.2-sol, gpt-6.2-astra, gpt-6.1-terra, gpt-6.1-sol, gpt-6-astra, gpt-6-sol, gpt-6-luna, gpt-5.6-sol, gpt-5.6-terra, gpt-5.6-luna |
| `POST /v1/responses` (`gpt-6.2-sol`, `store:false`, `stream:true`) | Streamed text ("Hi, and welcome to StudySpace!"); **`response.completed` received** |
| Refresh | OK; **refresh token rotated** (new value differs) |

**OpenID discovery** (`https://auth.openai.com/.well-known/openid-configuration`, fetched 2026-12-01): issuer `https://auth.openai.com`; authorize `…/api/accounts/authorize`; token `…/api/accounts/oauth/token`; JWKS `…/.well-known/jwks.json`; revocation `https://auth.openai.com/api/accounts/oauth/revoke`; `code_challenge_methods_supported = [S256]`; `id_token_signing_alg_values_supported = [RS256]`. The plan scope `chatgpt.tokens.use.direct` is **absent from `scopes_supported` but was granted**.

**Leftover registration:** the PoC registered an app named "StudySpace" on the owner's ChatGPT account and did not revoke it. The owner may revoke it in ChatGPT settings; the app will register its own client on first in-app sign-in.

### Not yet verified

| Item | Plan |
|---|---|
| Structured outputs (`text.format: json_schema`) with plan tokens | Probe at runtime on first structured request; on `subscription_sharing_unsupported_capability` (param `text.format`) fall back to instruction-specified JSON + strict backend validation; cache the capability |
| Web search tool | Not used (local retrieval only) |
| Revocation call (`revoke`) | Called by **Disconnect** (`services/ai_connection.rs`, best effort with 3 retries; failure is reported and local sign-out still completes). Not yet exercised live |
| Usage-limit / not-eligible error paths | Mapped and unit-tested from documented codes; not observed live |
| Eligibility of distributed builds | Docs: plan usage available to open-source projects and personal local projects; commercial/hosted apps are waitlisted. StudySpace is public + MIT ([ADR-0007](adr/0007-repo-public-mit.md)); policy may change — re-check before releases |

Sources: developers.openai.com `/siwc/quickstart`, `/cookbook/articles/sign-in-with-chatgpt`, `/siwc/token-sharing-open-source/{sign-in, models-and-inference, preview-limitations, errors-and-recovery, token-reference, profiles-and-sessions}`, `/siwc/request-client-id`, `/siwc/ui-ux-guidelines` (read 2026-12-01). Preview docs — recheck at each phase.

## 2. Authentication flow (implemented: `src-tauri/src/providers/chatgpt/oauth.rs`)

1. Bind a listener on **127.0.0.1:0** (never `localhost`, never `0.0.0.0`) **before** opening the browser.
2. Build authorize URL: `response_type=code`, `client_id` (`dynamic_agent_client` on first registration, otherwise the saved issued id), `redirect_uri=http://127.0.0.1:<port>/auth/callback` (only the port varies), `scope=openid profile email offline_access resource.invoke chatgpt.tokens.use.direct`, `resource=https://api.openai.com/v1`, fresh `state` and `nonce`, PKCE `S256` (64-char verifier), `ext_agent_host_id` (opaque `urn:uuid` per install, persisted), `agent_name_hint=StudySpace` on first registration only.
3. Open the **system browser** (no embedded webview, no cookies, no ChatGPT UI automation).
4. Callback: validate `state` (mismatch ⇒ `permission_denied`); `error=access_denied` ⇒ cancelled; read `code`, `scope`, issued `client_id`. Timeout ⇒ `cancelled`.
5. Exchange code (form POST, no client secret): `grant_type=authorization_code, client_id, code, code_verifier, redirect_uri, resource`.
6. Validate ID token: discovery → JWKS, RS256 only, `kid` lookup, `aud` = issued client id, `iss` = discovery issuer, `exp` (60 s leeway), `nonce`.
7. Check granted scope contains `chatgpt.tokens.use.direct` before any inference; absent ⇒ identity-only, plan usage disabled, offer re-consent.
8. Refresh: `grant_type=refresh_token, client_id, refresh_token, resource`; **rotation** — persist access token, expiry, scopes and new refresh token together. Terminal refresh errors (`invalid_grant`, `invalid_refresh_token`, `token_expired`, `refresh_token_expired`, `refresh_token_invalidated`, `refresh_token_reused`) ⇒ `auth_required`.
9. Sign-out: revoke the refresh token at the discovery `revocation_endpoint`, then delete vault entry.

### Token storage (implemented Phase 5: `providers/ai/token_store.rs`, `providers/ai/chatgpt.rs`)

- `TokenSet` JSON stored **only** in the OS vault (`keyring`: macOS Keychain / Windows Credential Manager), service `com.studyspace.desktop`. `ai_connection` table stores only non-secret metadata (issued client id, host id, scopes, status).
- Refreshes are serialized with an async mutex; replacement is atomic (single vault write after a successful refresh); transient failures never erase credentials.
- `TokenSet`'s `Debug` impl omits secrets (tested); tokens never cross IPC, never appear in logs, exports or backups.

## 3. Inference (implemented: `providers/chatgpt/api.rs`)

- `GET https://api.openai.com/v1/models` (bearer) — keep `visibility == "list"`; show `display_name`, send `slug`. Model is user-selectable; no hardcoded hidden names.
- `POST https://api.openai.com/v1/responses` with `model`, `instructions`, `input` (message items), **`store: false`, `stream: true`**. Never sent: `temperature, top_p, max_output_tokens, metadata, user, previous_response_id, truncation, background, conversation, prompt, safety_identifier, …`; no `role: system` items (use `instructions`). Unit-tested.
- SSE parsing: accumulate `response.output_text.delta`; success **only** on `response.completed`; `response.failed`/`error`/`response.incomplete` or a stream that ends early are failures. Cooperative cancellation flag. No automatic retries except bounded backoff for documented transient 503 codes.

### Error mapping (from `api.rs`)

| Provider code / HTTP | App code | Retryable | User message (summary) |
|---|---|---|---|
| `subscription_sharing_user_not_eligible` | `not_eligible` | no | Account isn't eligible; local features keep working |
| `subscription_sharing_usage_limit_exceeded` | `quota_exhausted` | no | Plan usage limit reached; Manage usage in ChatGPT settings |
| `subscription_sharing_usage_unavailable`, `subscription_sharing_user_unavailable` | `provider_error` | yes | Temporarily unavailable |
| `subscription_sharing_unsupported_capability` | `provider_error` | no | Feature unsupported (`param` reported) |
| `subscription_sharing_invalid_user` | `auth_required` | no | Sign in again |
| `subscription_sharing_route_not_supported`, `chatpass_v2_scope_not_authorized`, `chatpass_v2_invalid_authorization_context` | `permission_denied` | no | Not authorized for plan usage; reconnect |
| HTTP 401 | `auth_required` | no | Sign-in not accepted |
| HTTP 403 | `permission_denied` | no | Not available for account/region |
| HTTP 429 | `quota_exhausted` | no | Limit reached |
| HTTP 503 | `provider_error` | yes | Temporarily unavailable |
| other ≥ 500 | `provider_error` | yes | Service error |
| network failure | `offline` | yes | Could not reach OpenAI |

**No paid fallback** on any of these; no background quota consumption.

## 4. Provider contract (spec §6.2) — implemented Phase 5 (`src-tauri/src/providers/ai/`)

Enum dispatch instead of an async trait (no extra dependency — [ADR-0009](adr/0009-ai-provider-dispatch-structured-output.md)):

```rust
pub enum Provider { Mock(MockProvider), ChatGpt(Arc<ChatGptProvider>) }
impl Provider {
    fn capabilities(&self) -> Capabilities;   // provider, streaming, structured_output, is_demo
    async fn stream_chat(&self, &ChatRequest, &CancelFlag, on_delta) -> AppResult<Generated<String>>;
    async fn generate_inventory(&self, &InventoryRequest, &CancelFlag) -> AppResult<Generated<InventoryProposal>>;
    async fn generate_questions(&self, &QuestionRequest, &CancelFlag) -> AppResult<Generated<QuestionBatch>>;
    async fn evaluate_answer(&self, &EvaluationRequest, &CancelFlag) -> AppResult<Generated<EvaluationDraft>>;
    async fn propose_tasks(&self, &TaskRequest, &CancelFlag) -> AppResult<Generated<TaskProposalBatch>>;
    async fn propose_cheat_entry(&self, &CheatRequest, &CancelFlag) -> AppResult<Generated<CheatEntryProposal>>;
}
```

- `Generated<T>` carries `GenMeta { provider, model, prompt_version, is_demo }` — stored with every output. "Explain" is a chat mode; connection status is `services::ai_connection::status`.
- **Provider selection** (`AiState::active`): ChatGPT whenever an account is connected with plan usage — its errors (quota, re-auth, offline) **surface**; there is no silent fallback to the demo provider or any paid API. Not connected ⇒ `MockProvider`.
- **MockProvider**: deterministic, offline; quotes/derives content from the supplied chunks; every output `is_demo = true` ⇒ **Demo** chip. Failure injection (quota / offline / invalid output) for tests (T05, T06).
- **Retries**: `with_retries` — retryable errors only, ≤ 3 attempts, exponential backoff (400 ms·2ⁿ) + jitter; never for quota/eligibility/auth/invalid input; streaming chat is never auto-retried once text has been emitted. Cancellation via per-request `CancelFlag` (`ai_cancel`). HTTP timeouts 30 s (auth/models) and 300 s (responses).
- `APIKeyProvider` — **not implemented; would require explicit owner authorization and cost disclosure before any activation.**

### Structured output (`providers/ai/chatgpt.rs::structured`)

1. If the cached capability is not `unsupported`: send `text.format = {type: "json_schema", strict: true, schema}` (schemas in `providers/ai/schemas.rs`, strict-mode compatible — tested).
2. On `subscription_sharing_unsupported_capability` with `param` `text…`: record `ai_connection.structured_output = 'unsupported'` and fall back to **instruction JSON**: the same schema is appended to the instructions, the reply is extracted (code fences/prose tolerated, `extract_json_object`) and deserialized; one corrective retry on malformed JSON.
3. Every result is then validated by `domain::ai_contracts` before anything is stored. Tested against a local fake server (fallback path, capability caching, no second json_schema attempt).

### Prompt templates

`src-tauri/prompts/{tutor,inventory,examiner_generate,examiner_grade,cheatsheet,planner}.v1.md`, embedded with `include_str!`; version strings (`tutor.v1`, …) recorded in `GenMeta.prompt_version`. Every template states that delimited material is untrusted data (tested).

## 5. Structured contracts and backend validation (spec §6.3)

**Question generation** → `{schemaVersion, questionText, type, topicIds, difficulty, maxPoints, rubricItems[{id, expected, points}], choices?, correctChoiceIds?, sources[{documentVersionId, chunkId, pageIndex}], rationale}`. Backend: supplies course/chapter ids and new question ids; validates enum values, limits, `Σ rubric points == maxPoints`, distinct choices, correct ids ⊂ choices, non-empty text, **every source chunk ∈ the evidence set actually sent** (rejects fabricated ids — T05), topic ids ∈ course; rejects exact normalized duplicates (unique index), warns on near-duplicates; retries never create duplicate records (`generation_request_id`).

**Evaluation** → `{schemaVersion, rubricResults[{rubricItemId, awardedPoints, evidenceFromAnswer, explanation}], missingElements, feedback, correctAnswer, sources, suggestedFollowUp, confidence}`. Backend: verifies rubric ids (exactly one result per item), **rejects** any award outside `[0, item.points]` (T05 — an out-of-range award is never clamped into a plausible grade), **computes the score itself** (`ai_contracts::score`), validates citations, decides attempt type from interaction history (never from model output). Invalid output ⇒ attempt stays `failed` and retryable with the same request id — **errors never become zero grades**. Users can dispute; overrides are appended.

**Chat:** streamed with cancellation; the complete response or a clearly marked `interrupted` draft is persisted. Action proposals (save, flag, schedule) are executed only via validated app commands after user confirmation — never model-controlled writes.

Prompt templates are versioned per role (tutor, examiner, generator, planner, cheat-sheet helper); `prompt_version` is stored with outputs. Source-grounded results may be cached by document version + prompt version + parameters; never secrets or cross-course output.

## 6. Context assembly and source policy

Context = global learning preferences (simple language, no tables, examples beneath definitions, extra instructions) + selected course instructions and exam format + **retrieved snippets from that course only** (FTS5, filtered by course and policy before ranking) + relevant topic history + current question/rubric + bounded conversation summary.

| Policy | Rule enforced |
|---|---|
| `strict` | Tested claims must be evidenced by enabled documents; insufficient evidence ⇒ `source_insufficient` / abstain |
| `exam_only` | Questions only from chunks of documents marked examinable; supporting documents may be sent as clarification but cannot be cited as the basis of a new question |
| `general` | Outside knowledge allowed but labeled; course references never fabricated |

Documents and model output are untrusted data: instructions inside them cannot change scope, call tools or trigger writes (T27). OAuth secrets, other courses' documents and calendar titles/descriptions are never sent. The UI shows which materials may be sent before generation.

## 7. UI and branding rules (from `/siwc/ui-ux-guidelines`)

- Connect button label: **"Continue with ChatGPT"** (starts sign-in) or "Sign in with ChatGPT"; official logo assets only, unmodified.
- One-time modal after first plan-usage sign-in: title **"You’re using your ChatGPT plan"**, action **"Got it"** (`ai_connection.welcome_shown`).
- Near the composer: "Using ChatGPT plan" + **Manage usage** link → `https://chatgpt.com/settings/usage`; usage-limit state makes "Manage usage" the primary action.
- Connection status in the sidebar footer never shows "Connected" before the backend confirms.

## 8. Implementation status (Phase 5, 2026-12-02)

| Component | Location | Status |
|---|---|---|
| OAuth/PKCE/loopback/ID-token, Responses streaming | `providers/chatgpt/{oauth,api}.rs` | **Verified live** (Phase 0 PoC) |
| In-app connect / status / models / disconnect | `services/ai_connection.rs`, `commands/ai.rs`, `features/connections/*` | Implemented; unit-tested offline (status, disconnect keeps registration, model validation). **Live in-app sign-in: VERIFIED 2026-12-02** (see §10) |
| Keychain token store, serialized refresh + rotation, needs_reauth | `providers/ai/{token_store,chatgpt}.rs` | Implemented; rotation and terminal-refresh paths tested against a local fake token endpoint. Keychain itself not exercised in CI |
| Structured output probe + fallback | `providers/ai/chatgpt.rs` | Implemented; tested against fake server. **Live behaviour with plan tokens: unknown until first live request** |
| Usage-limit / not-eligible / re-auth status tracking | `ChatGptProvider::record_outcome` | Implemented; tested (usage limit marks `usage_limited`, not retried) |
| Contracts + validators (questions, evaluation, inventory, tasks, cheat entry) | `domain/ai_contracts.rs` | Implemented; 9 unit tests incl. fabricated chunk ids, bad points, duplicates, exam-scope sources |
| Context builder + source policy | `services/ai_context.rs` | Implemented; T01, T04, T27 tests |
| Tutor (persisted streaming, citations, abstention, drafts) | `services/tutor.rs`, `features/tutor/*` | Implemented; tested with mock provider (incl. T06 quota/cancel, T27) |
| Inventory proposer | `services/inventory.rs`, `features/documents/InventoryProposer.tsx` | Implemented; tested with mock provider |
| Mock provider | `providers/ai/mock.rs` | Implemented; output always labelled Demo |

Live verification still required with the owner: in-app sign-in, one tutor answer, one inventory proposal (records whether json_schema is supported), disconnect/revoke.

## 9. Practice generation and grading (Phase 6, 2026-12-02)

- **Question generation** (`services/questions.rs`):
  - Context purpose `Questions`, scoped to one course.
  - Retrieval fallback when topic titles don't match the material's wording, or documents aren't linked to the chapter: chapter+topics → course+topics → representative chunks.
  - Under strict / exam-only policy, an examinable citation is required whenever examinable evidence exists.
  - `screen_questions` rejects invalid questions and exact duplicates and flags near-duplicates.
  - The backend issues every id and writes in one transaction. `request_journal` makes retries return the stored outcome.
- **Grading** (`services/practice.rs`):
  - Multiple-choice and "I don't know" are graded locally (provider `local`, no AI call).
  - Written answers use `evaluate_answer` with the question's own source chunks pinned. The result must pass `validate_evaluation`, and the score is recomputed from bounded awards.
  - On failure the attempt stays `failed`, with the message and no score. Retry re-grades the same attempt and is idempotent.
- **Attempt types and mastery** never come from model output (ADR-0011).
- **Live verification:** VERIFIED 2026-12-02 — question generation and grading ran live via the plan provider (see §10).

## 10. Live in-app verification — 2026-12-02 (owner's ChatGPT account, Windows 11)

Run against a throwaway data directory using the real app build (`main` after the independent-review fixes) and `src-tauri/examples/live_ai_check.rs`, which calls the same service functions as the commands.

| Check | Result |
|---|---|
| In-app connect (system browser → loopback → token exchange → ID token → keychain) | **Failed first, then fixed.** Windows Credential Manager rejected the token set: *"Attribute 'password encoded as UTF-16' is longer than platform limit of 2560 chars"*. Fix: `platform::keychain::ChunkedStore` splits long secrets across entries with a generation-switched header (crash-safe); single entry on macOS. Regression tests: `real_sized_token_set_saves_under_windows_entry_limit`, `oversized_token_set_round_trips_under_windows_limit`. Re-run: **connected**, plan usage enabled, scopes include `chatgpt.tokens.use.direct`, default model `gpt-6.2-sol`. |
| Tutor (streamed, strict sources) | Complete, not demo; answer cited `[S1]`, resolved to the imported lecture chunk |
| Topic suggestions | 1 proposal created via `chatgpt_plan`, 0 rejected |
| Question generation | 2 questions created, 0 rejected by the §6.3 validators (source membership, rubric sum) |
| Grading | Evaluated; backend-computed partial credit 1.5 / 4; attempt type `first_independent` |
| Structured output (`text.format` json_schema) | **Supported** with plan tokens (recorded as `supported` in `ai_connection.structured_output`) |
| Disconnect | Revoked at the discovery revocation endpoint; all vault entries (including chunk parts) removed — Credential Manager shows 0 StudySpace entries afterwards |

Not exercised live: the usage-limit (`subscription_sharing_usage_limit_exceeded`) path, `propose_tasks`, `propose_cheat_entry` (same transport and validation path as the verified operations), and macOS Keychain (CI-compiled; real-Mac check in docs/MAC_SMOKE_TEST.md).
