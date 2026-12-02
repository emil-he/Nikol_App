# ADR-0008: PDF text extraction in the renderer with PDF.js (legacy build)

**Status:** Accepted · 2026-12-02 · Phase 5

## Context
Spec §2.1 recommends PDF.js for rendering/extraction. No Rust PDF crate is on the approved dependency list (ADR-0002), and PDF.js is already needed to render cited pages in the source viewer. The app supports macOS 12, whose WebKit may be Safari 15/16; the modern `pdfjs-dist` v6 build uses `Promise.withResolvers` (Safari 17.4+).

## Decision
- The backend validates, hashes and stores files; PDFs are queued (`extraction_status = 'queued'`). A single renderer-side queue (`features/documents/ExtractionWorker.tsx`, mounted once in `App.tsx`) reads the stored bytes via `document_read_bytes` (raw `tauri::ipc::Response`), extracts per-page text and printed page labels (`getPageLabels`, physical number only as fallback) with PDF.js in a Web Worker, and sends pages to `document_ingest_pages`. The backend chunks, assesses quality, indexes (FTS5) and activates the version in one transaction.
- Use the **legacy** build (`pdfjs-dist/legacy/build/pdf.mjs`), loaded lazily (code-split).
- PDF.js runtime assets (wasm image decoders for scanned pages, standard fonts) are served/emitted at same-origin `/pdfjs/{wasm,standard_fonts}/` by a small Vite plugin in `vite.config.ts`; the QuickJS scripting engine is **not** shipped (PDF scripting is never enabled). The existing CSP already allows this (`worker-src 'self' blob:`, `script-src 'self' 'wasm-unsafe-eval'`) — no CSP change.
- Plain text / Markdown is extracted in Rust.

## Consequences
- Extraction resumes after a restart (queued/extracting versions are picked up again); cancel and retry are supported; malformed/password-protected PDFs fail visibly.
- Scans are detected (≥ 60 % of pages with < 40 visible characters) and marked `partial` + `scan_suspected`; the UI offers manual text entry. OCR remains P1.
- The renderer handles untrusted PDF bytes. PDF.js runs in a worker with eval disabled by design in v6, no scripting, no network.
- A future Rust-side extractor could replace this without changing the ingest contract.
