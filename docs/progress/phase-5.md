# Phase 5 — Documents, retrieval, AI adapter, tutor (2026-12-02)

Branch: `worktree-agent-a218c1d847eff4af5` (from `1b7525b`). Exit criterion (spec §18): *strict-source question/answer references validated; eligible live inference proven or blocked.*

## Completed (implemented + tested)

- [x] **Import** — PDF / .txt / .md from the file dialog or window drag & drop; signature + 200 MB checks; Office/images rejected with guidance; content-addressed managed storage `files/<course>/<sha256>.<ext>`; per-course sha256 dedupe; versions ("Import new version…") with the old version kept for citations.
- [x] **Extraction** — PDF.js (legacy build, lazy, worker) in a renderer queue that resumes after restart; printed page labels kept exactly; text formats extracted in Rust; cancel / retry; failures shown with the reason.
- [x] **Quality** — per-page ok / low_text / garbled; scans (≥ 60 % low-text pages) → `partial` + `scan_suspected`; garbled text stored but never indexed; manual-text workaround per page or whole document (labels preserved).
- [x] **Chunking + FTS5** — page-bound, 400–800 token chunks with limited overlap; injection-safe MATCH; course/active-version/enabled/not-deleted filters before ranking; exam-scope filter; title/topic/chapter boosts.
- [x] **Delete** — remove from course (soft, undo), stop using for answers, permanent delete (files + text removed, cited chunk ids kept → "Source unavailable").
- [x] **Source viewer** — global drawer; PDF page rendering, page navigation, extracted-text view; `openSource()` + `SourceChip` for reuse by Phase 6/7.
- [x] **AI provider layer** — enum dispatch (ChatGPT plan / Demo), retries only on retryable errors with backoff + jitter, cancellation, per-op timeouts, strict JSON schemas, versioned prompts, keychain token store, serialized proactive refresh with rotation, structured-output probe + fallback, status tracking (usage limit, not eligible, needs re-auth).
- [x] **Contracts** — validators for questions, evaluations, inventory, tasks, cheat entries; duplicate + near-duplicate detection; backend-computed scores (ready for Phase 6).
- [x] **Context builder** — preferences, course instructions, policy rules, course-scoped evidence (examinable first), bounded topic history, delimited untrusted data, "What will be sent" preview.
- [x] **Tutor** — conversations per course (optionally chapter-scoped), persisted streaming, Stop, interrupted/failed drafts, citation validation, abstention without materials under strict/exam scope, idempotent retry, sanitized Markdown, Demo / "Using ChatGPT plan · Manage usage", plan welcome modal, quota/offline/re-auth banners.
- [x] **Inventory proposer** — "Suggest topics" → proposed topics linked to evidence (Demo-labelled under the mock).
- [x] **Connections UI** — live sidebar status, ChatGPT card (connect / cancel / model / refresh / Manage usage / disconnect), onboarding step.

## Verified vs mocked vs pending

| Item | State |
|---|---|
| Rust unit/integration tests | 72 passing (`cargo test --lib`; 47 new) |
| Frontend | `tsc --noEmit` clean, `vitest` 8 passing, `vite build` OK |
| Design review #2 | P1 ×2 fixed; P2 fixed except P2-7 (timer setting, Phase 2 area) and in-page passage highlighting (viewer shows the cited passage strip instead, labelled as such); dark-mode set captured |
| Manual UI pass (Windows 11, debug build, synthetic PDFs) | Done — see TEST_PLAN §6 |
| Demo provider | Implemented; all output labelled Demo |
| ChatGPT provider HTTP shapes | Tested against a local fake server |
| **Live in-app ChatGPT sign-in, answer, json_schema support, revocation** | **Pending owner session** |
| macOS WKWebView (PDF.js legacy, drag-drop paths, keychain) | **Pending real-Mac smoke test** |

## Decisions

- [ADR-0008](../adr/0008-renderer-pdf-extraction.md) renderer-side PDF.js extraction (legacy build; same-origin `/pdfjs/` assets via a Vite plugin; QuickJS not shipped).
- [ADR-0009](../adr/0009-ai-provider-dispatch-structured-output.md) enum provider dispatch, demo provider only when not connected, structured-output fallback.
- Migration `0003_documents_ai.sql` (version 3, after main's `0002_planning.sql`): page quality detail, `structured_output`, `models_json`. Additive columns only; no new tables, so the course purge needs no new child-table deletes.

## Open issues / follow-ups

- OCR, PPTX/DOCX import remain P1 (guidance shown instead).
- Conversation summaries are bounded to the last 8 turns (no rolling summary yet).
- `document_import` accepts any user-chosen path (dialog/drag-drop) and validates it; there is no OS-level path allow-list (documented in SECURITY §9).
- Settings page section nav does not scroll-spy (pre-existing, not Phase 5).
- Scratch databases created on this branch before the renumbering are at `user_version = 4` and will be refused by the merged app (newer-schema guard); recreate them. No real database exists at that version.
- Course purge leaves an empty `files/<course_id>/` folder behind after deleting the course's managed files (cosmetic).
