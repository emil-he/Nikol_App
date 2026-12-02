# CLAUDE.md

Follow [AGENTS.md](AGENTS.md) — it is the shared instruction set for all coding agents. Product scope lives in [docs/PRODUCT_SPEC.md](docs/PRODUCT_SPEC.md), visual rules in [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md), current state in [docs/DEVELOPMENT_PROGRESS.md](docs/DEVELOPMENT_PROGRESS.md). Do not duplicate or override them here.

## Claude Code specifics

- **Environment:** development happens on Windows 11. Shells: PowerShell and Git Bash. Rust tools are in `~/.cargo/bin` (prepend to `PATH` in Git Bash: `export PATH="$HOME/.cargo/bin:$PATH"`).
- **Visual review:** run `npm run tauri dev`, then capture the window with
  `powershell -ExecutionPolicy Bypass -File scripts/screenshot-window.ps1 -Out <path>.png` and inspect the PNG. Windows cannot validate macOS rendering; macOS behavior is verified via CI builds and real-Mac smoke tests.
- **Design gate:** a design-review agent reviews UI work against [docs/DESIGN_SYSTEM.md §10](docs/DESIGN_SYSTEM.md#10-review-checklist-used-when-screens-are-submitted-for-design-review) before a screen is considered done.
- **Approvals:** ask the owner before installing any tool or dependency not in [docs/adr/0002-dependencies.md](docs/adr/0002-dependencies.md), before live sign-ins, and before pushing.
