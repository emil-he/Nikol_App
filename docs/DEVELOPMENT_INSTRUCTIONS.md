# Development instructions — StudySpace macOS

## Role

Act as a senior macOS software engineer, software architect, product designer, database engineer and AI integration specialist.

Your objective is to design and implement a production-quality native macOS application called StudySpace, following the requirements in PRODUCT_SPEC.md.

StudySpace combines an AI-powered academic tutor, course-specific knowledge workspaces, active recall, examination preparation, revision tracking, cheat sheets, Google Calendar synchronization, adaptive study planning and accurate study-time analytics.

This is intended to become a genuinely usable personal academic management application, not merely a UI demonstration.

## General development requirements

- Read the entire product specification before implementing features.
- Use Swift and SwiftUI for the native macOS application unless a documented technical limitation justifies an alternative.
- Follow a modular, local-first architecture.
- Keep business logic separate from interface code.
- Use persistent local storage with versioned database migrations.
- Store authentication credentials in macOS Keychain.
- Prefer maintainable, documented solutions over unnecessary complexity.
- Do not implement placeholder functionality and describe it as completed.
- Do not introduce unnecessary subscriptions, hosting costs or paid dependencies.
- Do not assume that an external integration works without verifying it.
- Make reasonable implementation decisions independently and record significant decisions.

<u>Design Change from the planning agent:</u>

Given that you are developing on Windows, I would build StudySpace using:

- **Tauri 2** — desktop application framework.
- **React + TypeScript** — user interface.
- **Rust** — backend and native functionality.
- **SQLite** — persistent local storage.
- **GitHub Actions** — cross-platform builds.
- **Codex or Claude Code** — development agent.

I would also change the original project specification to describe StudySpace as a **cross-platform, local-first desktop application with macOS as its primary target platform**, rather than a macOS-exclusive native Swift application.

## Critical technical validation

The first priority is validating official Sign in with ChatGPT integration for an eligible open-source macOS application.

Investigate whether the user's existing ChatGPT subscription can authorize AI inference requests through the officially supported integration.

Consult:

https://developers.openai.com/siwc/quickstart

https://developers.openai.com/cookbook/articles/sign-in-with-chatgpt

https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations

Implement a minimal authentication and inference proof of concept before committing to the AI architecture.

Never extract browser session cookies, impersonate official ChatGPT clients or use undocumented private endpoints.

If subscription-authorized inference is unavailable, document the blocker and use a mock AI provider so development of the local application can continue.

An ordinary paid API integration may be implemented as an optional provider, but must never be activated or incur charges without the user's explicit authorization.

Also validate Google Calendar desktop OAuth, Calendar API access and incremental synchronization.

## Architecture requirements

Design independent services for:

- Course and chapter management.
- Local persistence and file storage.
- Document processing and retrieval.
- AI provider integration.
- AI context assembly.
- Question generation and grading.
- Revision and mastery tracking.
- Cheat-sheet management.
- Study scheduling.
- Google Calendar synchronization.
- Assignment management.
- Time tracking.
- Analytics.
- Notifications.
- Import, export and backup.

Use protocols or equivalent interfaces so that external integrations can be mocked and tested independently.

The AI should propose academic content and appropriate actions. Deterministic application services must handle calendar calculations, duration calculations, scoring arithmetic, data validation and persistence.

## Academic workflow requirements

Each course must have an isolated workspace containing its own documents, chapters, topics, questions, conversations, study rounds, revision records and cheat sheets.

Implement a configurable six-round study methodology:

1. Definitions and concepts.
2. Comparisons.
3. Lists, rules and procedures.
4. Cases and examples.
5. Application scenarios.
6. Final mock examination.

Questions should be presented one at a time by default.

Grade submitted answers using source-grounded marking rubrics, award partial credit where appropriate, explain missing elements and distinguish independent answers from guided corrections.

Every question must support marking for future revision and adding content to a cheat sheet.

Track original attempts, guided attempts and independent retests separately.

Implement the following mastery statuses:

- Not tested.
- Relearn.
- Redo.
- Mastered — revisit.
- Mastered.

Mastery must be based on demonstrated understanding rather than time spent studying.

The AI must respect user-selected source restrictions. For examinations based strictly on lecture slides, supplementary documents may be used to explain examinable concepts but must not introduce unrelated examination questions.

Preserve valid source references, including document identifiers and page or slide numbers.

## Scheduling requirements

Create a deterministic scheduling engine capable of allocating study tasks across multiple courses.

Consider deadlines, assessment weights, current mastery, remaining workload, estimated task durations, recurring commitments, available study hours, revision requirements and personal scheduling preferences.

Protect sleep, breaks, commuting time and locked commitments.

Detect impossible workloads and report remaining capacity or shortfalls instead of silently producing unrealistic schedules.

Automatically identify when calendar changes or academic progress require replanning.

Never modify completed sessions or historical records during replanning.

Provide a clear explanation and preview of proposed scheduling changes.

Use a dedicated application-owned Google Calendar if optional calendar writing is implemented. Never modify unrelated external calendar events.

## Time tracking requirements

Implement a global stopwatch with start, pause, resume, stop, save and recovery functionality.

Use persistent timestamps and pause intervals rather than relying on UI counter increments.

Allow manual and retroactive entries.

Associate sessions with courses, chapters, topics, assignments and activity types.

Support splitting study sessions across multiple topics without counting the same time twice.

Provide daily, weekly, monthly, semester and custom-range analytics.

Implement planned-versus-actual study hours, course distribution, chapter distribution and activity distribution.

Include menu bar timer controls.

## Development process

Do not attempt to implement the entire application in one uncontrolled pass.

Before implementation:

1. Review the product specification.
2. Inspect the repository and development environment.
3. Validate critical external integrations.
4. Identify technical risks and dependencies.
5. Create the architecture and database design.
6. Create a phased implementation backlog.
7. Document acceptance criteria and test requirements.

Implement the project incrementally according to the approved development phases.

For every phase:

1. Define the scope.
2. Implement the functionality.
3. Run the appropriate build commands.
4. Run unit tests and integration tests.
5. Resolve discovered failures.
6. Update the development documentation.
7. Record completed work and outstanding issues.
8. Commit coherent changes to version control.

Do not move to dependent features when foundational functionality is broken.

If credentials, platform access or another prerequisite is unavailable, document the blocker, implement a testable abstraction and continue with independent features.

## Required project documentation

Maintain the following files throughout development:

- PRODUCT_SPEC.md — product requirements.
- ARCHITECTURE.md — technical design.
- DATABASE_SCHEMA.md — persistence design and migrations.
- AI_INTEGRATION.md — authentication and AI architecture.
- SCHEDULING_ENGINE.md — scheduling constraints and algorithms.
- SECURITY.md — authentication, privacy and threat considerations.
- TEST_PLAN.md — testing strategy and acceptance criteria.
- DEVELOPMENT_PROGRESS.md — completed features, blockers and next steps.
- README.md — build, configuration and installation instructions.
- AGENTS.md — repository-wide coding agent instructions.

Maintain CLAUDE.md if Claude Code is used, referencing the shared project instructions rather than duplicating conflicting requirements.

## Quality standards

The application must be usable in both light and dark modes.

Support keyboard navigation, accessible controls and appropriate macOS interface conventions.

Avoid destructive operations without appropriate confirmation and recovery mechanisms.

All important data must survive application restarts.

All credentials and private data must be handled securely.

Never fabricate test results, successful integrations, source references or completed functionality.

Distinguish between implemented features, verified features, mocked integrations and future work.

## Initial assignment

Begin with Phase 0 only.

Produce the proposed architecture, external integration feasibility results, initial database design, development backlog, risk register and acceptance criteria.

Where the environment permits, implement and run the minimal ChatGPT authentication and Google Calendar proof-of-concept experiments.

Do not begin building the full user interface until the critical architectural decisions have been documented.

After completing Phase 0, summarize the verified findings, unresolved blockers and recommended implementation order before proceeding to Phase 1.