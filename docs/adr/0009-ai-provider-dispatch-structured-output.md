# ADR-0009: AI provider dispatch, demo provider and structured-output fallback

**Status:** Accepted · 2026-12-02 · Phase 5

## Context
Spec §6.2 asks for an `AIProvider` abstraction with a ChatGPT plan provider, a mock provider and an optional API-key provider. `async-trait` is not on the approved dependency list. Whether `text.format: json_schema` works with plan tokens is unverified (AI_INTEGRATION §1).

## Decision
- **Enum dispatch** (`providers::ai::Provider::{Mock, ChatGpt}`) instead of a trait object. Adding a provider is one enum arm per operation.
- **Selection:** the ChatGPT provider whenever an account is connected with plan usage; its errors are surfaced to the user. The demo provider is used only when no account is connected. There is no automatic fallback from ChatGPT to the demo provider (that would silently replace real grading with fake grading) and none to any paid API.
- **Demo provider** outputs are deterministic, derived from the supplied course chunks and always `is_demo = true` (UI "Demo" chip).
- **Structured output:** try strict `json_schema`; on `subscription_sharing_unsupported_capability` (param `text…`) persist `structured_output = 'unsupported'` and use schema-in-instructions + strict JSON extraction/deserialization (one corrective retry). All outputs pass the `domain::ai_contracts` validators before persistence regardless of path.
- **API-key provider:** not implemented; requires explicit owner authorization and cost disclosure.

## Consequences
- Behaviour is identical for callers in both structured-output modes; the capability is learned once per installation.
- Demo mode makes every AI-dependent workflow usable offline and testable, while never presenting demo output as real.
