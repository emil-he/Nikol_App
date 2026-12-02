# ADR-0001: Tauri 2 + React/TypeScript + Rust + SQLite

**Status:** Accepted (2026-12-01, owner-approved)

## Context
The original instructions asked for a native Swift/SwiftUI macOS app. Development happens on Windows, where Swift/SwiftUI and Xcode are unavailable, so a native macOS app could not be built or tested locally. The planning note in `docs/DEVELOPMENT_INSTRUCTIONS.md` and spec §2.1 recommend a cross-platform stack with macOS as the primary target.

## Decision
- Desktop: **Tauri 2** (stable 2.x; Tauri 3 is alpha and excluded).
- UI: **React + TypeScript (strict) + Vite + Tailwind v4**, Radix primitives (shadcn-style, hand-written), lucide icons.
- Backend: **Rust** — typed commands, services, pure domain engines, providers behind traits.
- Storage: **SQLite** (ADR-0003). Secrets in the OS vault via `keyring`.
- Builds: GitHub Actions for Windows and macOS.

## Consequences
- Windows development with real macOS artifacts from CI; macOS behavior must still be verified on a real Mac.
- Rust toolchain installed via rustup with owner approval.
- WebKit (macOS) vs WebView2 (Windows) rendering differences must be considered (ADR-0004).
- Native-only effects (true sidebar vibrancy) are approximated; see DESIGN_SYSTEM §5.2.
