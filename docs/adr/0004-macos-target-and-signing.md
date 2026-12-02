# ADR-0004: macOS target, signing and WebKit baseline

**Status:** Accepted (2026-12-01, owner decisions)

## Context
The owner chose a universal build for macOS 12+ and no Apple Developer membership for now.

## Decision
- **Universal binary** (`universal-apple-darwin` = aarch64 + x86_64), `bundle.macOS.minimumSystemVersion = "12.0"`.
- **Ad-hoc signing** (`APPLE_SIGNING_IDENTITY="-"` in CI), not notarized. README documents first-launch approval and the `xattr` alternative.
- WebKit baseline = macOS 12 (a Safari 15-era WKWebView may be present). Therefore:
  - Course tints use `rgb(var(--course-rgb) / alpha)` instead of `color-mix()` (Safari 16.2+); visually identical on `--bg-surface`.
  - Vite build target `safari15` / `chrome111`.
  - Avoid CSS/JS features newer than Safari 15 unless polyfilled.
- Window: `titleBarStyle: "Overlay"`, `hiddenTitle`, `trafficLightPosition {x: 18, y: 19}` (present in the installed Tauri 2.13 config schema); Windows keeps the native title bar.

## Consequences
- Gatekeeper warns on first launch; users approve once.
- Signed/notarized builds later require an Apple Developer ID and CI secrets — a separate owner decision.
- macOS 12 rendering must be checked on real hardware when available.
