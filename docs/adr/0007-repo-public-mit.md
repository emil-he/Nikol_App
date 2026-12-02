# ADR-0007: Public repository under the MIT license

**Status:** Accepted (2026-12-01, owner decision)

## Context
OpenAI's ChatGPT plan usage is offered to open-source and locally run projects; GitHub-hosted macOS runners are free only for public repositories. Spec §6.1 requires publication and licensing to be the owner's explicit decision.

## Decision
The repository `github.com/emil-he/Nikol_App` will be **public** under the **MIT License** (`LICENSE`, "Copyright (c) 2026 emil-he"). Pushing happens only when the owner says so.

## Consequences
- Source code is public; user data never is (local-first; no secrets or real data in the repo; fixtures are synthetic).
- Free macOS CI minutes.
- "StudySpace" is a working name, not a cleared trademark.
