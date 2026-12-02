# ADR-0006: AI via Sign in with ChatGPT (plan usage); mock fallback; no paid fallback

**Status:** Accepted (2026-12-01) — feasibility **verified live**

## Context
Spec §6 requires validating whether the user's ChatGPT subscription can authorize inference through the official integration — without cookies, impersonation or undocumented endpoints — and forbids unauthorized costs.

## Decision
- `ChatGPTPlanProvider` uses OpenAI's open-source **Sign in with ChatGPT** flow: system browser, 127.0.0.1 loopback, PKCE, dynamic registration (`dynamic_agent_client` → issued client id), scope `chatgpt.tokens.use.direct`, documented `/v1/models` and `/v1/responses` (`store:false`, `stream:true`).
- Phase 0 PoC (`src-tauri/examples/siwc_poc.rs`) verified on the owner's account: plan scope granted, ID token verified, 10 models listed, streamed response completed, refresh rotation ([AI_INTEGRATION.md](../AI_INTEGRATION.md)).
- `MockProvider` for offline/unconnected use; all output labeled **Demo**.
- **No paid fallback.** An `APIKeyProvider` is not implemented and may be added only after explicit owner authorization with cost disclosure.
- Structured outputs are probed at runtime; fallback to instruction-JSON + strict backend validation.

## Consequences
- Depends on a preview program whose terms and limits may change (risk R1); re-check docs each phase.
- AI features need ChatGPT Plus/Pro; everything else works without it.
- Tokens live only in the OS vault; refresh is serialized and rotation-safe.
