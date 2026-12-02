# ADR-0005: Custom planner calendar grid instead of FullCalendar

**Status:** Accepted (2026-12-01)

## Context
FullCalendar was approved (spec §2.1 "FullCalendar or equivalent"). On install, `@fullcalendar/react` 7.1.5 bundled `@fullcalendar/core` 7 while the latest daygrid/timegrid/interaction plugins are 6.1.22, producing two cores. The design system (§6.13) also needs bespoke blocks: collapsed sleep band, conflict hatching, proposed/ghost blocks, locked borders, deadline markers, and an accessible name per block.

## Decision
Build a custom React week/day/agenda grid in `src/features/planner/` (CSS grid, absolutely positioned blocks, pointer drag/resize with keyboard alternatives). FullCalendar packages were uninstalled.

## Consequences
- Full control over tokens, accessibility and reduced motion; smaller bundle.
- We own drag/resize, overlap layout and DST-aware hour rows; needs component tests.
- Month view is simplified (day cells with counts) rather than a full event-flow layout.
