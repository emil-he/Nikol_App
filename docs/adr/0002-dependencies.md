# ADR-0002: Approved dependencies

**Status:** Accepted (2026-12-01). The owner requires approval before any tool or library is installed. Only the items below may be used; anything else needs a new approval and an update here.

## Tools (system)

| Tool | Status | Notes |
|---|---|---|
| rustup + stable Rust (MSVC) | Approved 2026-12-01 | Installed: 1.100.1 |
| Playwright browsers | **Deferred** | Needs separate approval (~500 MB download) |
| GitHub CLI (`gh`) | Not installed | Not required |

## Frontend (npm) — batch 1
React, React DOM, TypeScript, Vite, @vitejs/plugin-react, Tailwind CSS + @tailwindcss/vite, Radix UI (`radix-ui`), lucide-react, Zustand, TanStack Query, React Router, Recharts, FullCalendar (free MIT core only), TipTap (`@tiptap/react`, `@tiptap/starter-kit`, `@tiptap/pm`), KaTeX, pdfjs-dist, DOMPurify, `@tauri-apps/api`, `@tauri-apps/cli`, `@tauri-apps/plugin-{dialog,notification,opener}`. Tests: Vitest, @testing-library/react (+ jest-dom, user-event), jsdom. Type packages for the above (`@types/react`, `@types/react-dom`, `@types/dompurify`).

## Frontend — batch 2 (utilities)
clsx, tailwind-merge, class-variance-authority, FullCalendar daygrid/timegrid/interaction (MIT), `@tiptap/extension-link`, `@tiptap/extension-mathematics`, date-fns.

**FullCalendar was approved but removed** (version mismatch between `@fullcalendar/react` 7 and the 6.x view plugins, plus the design's bespoke block types) in favor of a custom planner grid — see [ADR-0005](0005-custom-planner-calendar.md).

## Rust (cargo) — batch 1
tauri 2 (features `tray-icon`, `image-png`), tauri-build 2, `tauri-plugin-{dialog,notification,single-instance,opener}` 2, rusqlite (`bundled`, `backup`, `functions`; FTS5 via bundled SQLite), tokio, reqwest (`rustls`, `json`, `stream`, `form`, `query`), serde (+derive), keyring (`apple-native`, `windows-native`, `sync-secret-service`, `crypto-rust`), chrono (+serde), chrono-tz, uuid (`v4`, `v7`, `serde`), sha2, thiserror.

## Rust — batch 2 (utilities)
serde_json, base64, rand, url, futures-util, jsonwebtoken, zip, tracing, tracing-subscriber (`env-filter`), tempfile (dev-only).

## Consequences
- Versions are pinned by lockfiles (`package-lock.json`, `src-tauri/Cargo.lock`); cargo resolved versions compatible with `rust-version = 1.80` (e.g. rusqlite 0.40.2, keyring 3.6.3, jsonwebtoken 9.3.1).
- Transitive dependencies of approved packages are acceptable.
- No paid services, subscriptions or remote CDNs.
