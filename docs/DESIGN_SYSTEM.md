# StudySpace Design System — "Quiet Paper"

**Version:** 1.1 · **Date:** 2026-12-02 · **Owner:** Design direction (review gate for all UI work)
**Applies to:** every React view in `src/`, Tauri window config, tray/menu-bar surfaces.
**Source of truth for scope:** `PRODUCT_SPEC.md`. This document defines *how it looks and behaves*, never *what it does*. If the two conflict, the spec wins and this file is updated.

The direction in one sentence: **a well-lit reading room** — warm paper neutrals, graphite text, one ink-blue accent, serif type where you read and think, system sans everywhere else, and color reserved for meaning (course identity and mastery status). It should look like a native macOS app that happens to be written in React, not a SaaS dashboard in a window.

### Changelog

**v1.1 (2026-12-02)** folds in the corrections made during design reviews #1–#8 (Phases 0–8) and records what the implementation settled on.
- **Tokens:** course tints are `rgb(var(--course-rgb) / alpha)` composited over `--bg-surface` through the `bg-course-tint` utility (macOS 12 minimum rules out `color-mix()`); new `--course-<key>-rgb`, `--focus-halo`, `--inspector-w`, `--viewer-w`; `--meter-reading` lightened to `#6F6A62` / `#9A958B` (§2.2, §2.5, §2.7).
- **Platform:** `trafficLightPosition` corrected to `{ x: 18, y: 19 }` (pending real-Mac check); native menu bar, window `setTheme`, launch background, drag-region and close/quit semantics specified per platform; menu-bar extra shows `H:MM` with template icons (§5.2, §5.3, §6.12).
- **Layout:** one right-hand pane at a time (inspector *or* source viewer), always inline, never an overlay; toasts offset beside it (§5.1, §6.8, §6.14).
- **Honesty rules:** dates in the user's zone first; durations never `0 min` for non-zero time, never decimal hours or `1h14m`; feedback statuses name their level ("This question / Topic"); analytics tiles name their time scope; chapter rows show a mastery distribution bar instead of a single worst-status chip (§3.3, §6.11, §6.20, §6.21).
- **Components:** text-field focus halo; `appearance: none` selects with `ChevronsUpDown`; dashed "New course" card softened; toolbar never holds primary buttons; Examinable/Supporting is a segmented switch; proposed planner blocks are dashed in the course color with a preview strip; inline cheat-sheet preview instead of a popover editor; backup through a native save dialog; new specs for source viewer, tutor thread, materials, cheat sheets, connections, backup, chapter rail and Overview/analytics (§6.4–§6.21).
- **Icons:** `Unplug` = not connected; `Hourglass` = in progress; `Circle` = not started; `Play` is reserved for the timer; `ClipboardList` = assignment deadline (§7).
- **Real-Mac checks:** sections whose behaviour is verified on Windows only are marked **[Mac check pending]** — traffic lights, vibrancy, native menus, menu-bar extra, close/quit, WKWebView form controls, text substitutions and gestures. See §10.1.

**v1.0 (2026-12-01)** initial direction.

---

## 1. Design principles

1. **One thing at a time.** Every screen has a single primary task and at most one primary (accent) button. Practice shows one question. The timer shows one session. Secondary information is present but quiet (tertiary text, collapsed panels). If a screen needs two primary buttons, it is two screens or a split view.
2. **Honest numbers only.** Every number on screen is traceable to stored data: a count, a sum of seconds, a ratio with a stated denominator. No denominator means `N/A` with an explanation on hover/focus, never `0%`. No placeholder charts with plausible-looking fake data, no "productivity score", no predicted grade, no streaks. Demo/mock-provider output always carries a visible **Demo** chip. Durations are computed from integer seconds and rounded only at display.
3. **Words first, color second.** Every status (mastery, task state, sync state, conflict) is expressed as *icon + text label*; color reinforces it. A grayscale screenshot must still be fully understandable. Charts have a table view and accessible names.
4. **Calm by default, loud only when a decision is needed.** The color budget per view: neutrals everywhere, one accent action, course colors as small identity marks, red only for `relearn`, conflicts, destructive confirmation and real errors. No pulsing, bouncing or celebratory motion. Warnings (plan shortfall, uncertain timer gap) are inline banners that stay until resolved, not toasts that vanish.
5. **Native, not webby.** macOS idioms first: source-list sidebar, unified toolbar under the traffic lights, sheets/popovers rather than modal stacks, `cursor: default` on buttons (pointer only on true links), non-selectable chrome text, full keyboard operation with ⌘ shortcuts (Ctrl on Windows), system font, system accent never overrides ours (we keep brand consistency), respect the OS reduced-motion and contrast settings.
6. **Content is the hero, chrome recedes.** Questions, answers, feedback, cheat sheets and source excerpts get the best typography (serif, generous measure, line height). Navigation, toolbars and metadata use small, quiet sans type. Never put a gradient, glow, or decorative pattern behind content.
7. **Respect the learner's time and agency.** The timer is always visible but never nags. The app proposes (plans, tasks, cheat-sheet entries, grade corrections) and the user approves; proposal UI looks visibly different from committed state (dashed outline + "Proposed" label). Success is reported only after durable commit.

---

## 2. Color

### 2.1 Palette rationale

- **Neutrals are warm** (a hint of yellow-brown, like paper and graphite), not blue-gray. This is what makes it feel calm rather than corporate.
- **Accent is ink blue** (`#2C5BC9` light / `#7FA3F5` text & focus in dark). Blue was chosen because the three mastery hues (red, yellow, green) are already semantically claimed; ink blue does not collide with any of them and reads as "pen on paper", not "AI magic". No purple, no gradients.
- **Dark theme is warm graphite** (`#171716`), never pure black, never navy.
- **Course colors** are 10 muted, mid-saturation hues. They identify, they never signal status.

### 2.2 Token reference

Naming: `--bg-*` backgrounds, `--text-*` foregrounds, `--border-*` lines, `--accent-*` brand action, `--status-<mastery>-*` mastery, `--<semantic>-*` danger/warning/success/info, `--course-<key>` course identity.

| Role | Light | Dark | Use |
|---|---|---|---|
| `--bg-window` | `#F6F5F1` | `#171716` | App canvas behind content |
| `--bg-sidebar` | `#EEECE6` | `#1E1E1C` | Sidebar (opaque default; see 5.2 for vibrancy) |
| `--bg-surface` | `#FFFFFF` | `#1F1F1D` | Cards, panels, question card, inputs |
| `--bg-raised` | `#FFFFFF` | `#292927` | Popovers, menus, dialogs, toasts, timer pill (with shadow) |
| `--bg-inset` | `#F0EEE8` | `#131312` | Wells: quote blocks, code, meter tracks, segmented-control track |
| `--bg-hover` | `rgba(29,28,26,.05)` | `rgba(237,235,230,.06)` | Hover fill for rows/ghost buttons |
| `--bg-active` | `rgba(29,28,26,.08)` | `rgba(237,235,230,.10)` | Pressed fill |
| `--bg-selected` | `#E4E2DC` | `#2C2C2A` | Selected sidebar item / list row |
| `--bg-overlay` | `rgba(20,19,17,.32)` | `rgba(0,0,0,.55)` | Dialog scrim |
| `--text-primary` | `#1D1C1A` | `#EDEBE6` | Body, titles |
| `--text-secondary` | `#5A564F` | `#B3AEA5` | Supporting text, labels, inactive tabs |
| `--text-tertiary` | `#6F6A62` | `#9A958B` | Metadata, captions, placeholders, section headers |
| `--text-disabled` | `#A8A39A` | `#5E5A54` | Disabled only (exempt from AA) |
| `--text-inverse` | `#FFFFFF` | `#171716` | Text on inverted (primary-colored) fills |
| `--border-subtle` | `#ECE9E3` | `#262624` | Dividers inside cards, table rows |
| `--border-default` | `#DEDAD2` | `#33332F` | Card and panel outlines |
| `--border-strong` | `#8C867B` | `#7A766D` | Input outlines, checkbox/radio, segmented borders (meets 3:1) |
| `--accent` | `#2C5BC9` | `#3A64D0` | Primary button fill, selected tab underline, active toggles |
| `--accent-hover` | `#244DB0` | `#3359C4` | Primary hover |
| `--accent-active` | `#1F4398` | `#2C4FB0` | Primary pressed |
| `--accent-fg` | `#FFFFFF` | `#FFFFFF` | Text/icon on `--accent` |
| `--accent-text` | `#2A57C4` | `#8FB0F7` | Links, accent-colored text and icons on any background |
| `--accent-soft` | `#EAF0FC` | `#1E2638` | Selected chip, coverage highlight, "Proposed" fill |
| `--accent-soft-border` | `#C6D5F4` | `#2F4370` | Border for accent-soft surfaces |
| `--focus` | `#2C5BC9` | `#7FA3F5` | Focus ring (2px outline, 2px offset) on buttons, cards, tabs, rows |
| `--focus-halo` | `rgba(44,91,201,.35)` | `rgba(127,163,245,.45)` | Text-field focus: 3px halo, offset 0, together with a `--focus` border (see §6.4) |
| `--meter-track` / `--meter-reading` | `#E7E4DD` / `#6F6A62` | `#33332F` / `#9A958B` | Reading meter (v1.1: lightened from `--text-secondary`, it outweighed coverage and mastery) |

### 2.3 Mastery status colors

Status is always rendered as **icon + label** (chip), never a bare dot. Each status also differs in *shape/fill* so it survives color blindness: `not_tested` is dashed-outline, `mastered` is the only solid-filled chip.

| Status | Label (UI copy) | Icon (lucide) | Light fg / bg / border / solid | Dark fg / bg / border / solid | Chip style |
|---|---|---|---|---|---|
| `not_tested` | Not tested | `CircleDashed` | `#5A564F` / `#F0EEE8` / `#CFCAC0` / `#A8A39A` | `#B3AEA5` / `#262624` / `#4A4844` / `#6B675F` | Tinted, **dashed** 1px border |
| `relearn` | Relearn | `BookOpen` | `#A8261C` / `#FCEFED` / `#F0C2BC` / `#C8372D` | `#FF9E94` / `#3A1F1C` / `#6E302A` / `#F07A6E` | Tinted, solid border |
| `redo` | Redo | `RotateCw` | `#7E5300` / `#FBF3DE` / `#E8D29A` / `#B07D00` | `#F0C46A` / `#33290F` / `#6A5428` / `#E2B24A` | Tinted, solid border |
| `mastered_revisit` | Mastered · revisit | `CalendarCheck` | `#2B6A3D` / `#ECF5EE` / `#BAD9C2` / `#45915E` | `#8DD3A0` / `#1A2E21` / `#2F5A3B` / `#4FA56D` | Tinted, solid border |
| `mastered` | Mastered | `BadgeCheck` | `#FFFFFF` on `#2E7646` / border `#2E7646` / solid `#2E7646` | `#0E1D13` on `#6CC488` / border `#6CC488` / solid `#6CC488` | **Solid fill** |

`-solid` values are for graphics only (meter fills, distribution-bar segments, calendar markers), never for text. Supplementary statuses that are not mastery levels: **Ambiguous** topic assessment uses `not_tested` colors with `CircleHelp` icon and label "Ambiguous"; a **manual revision flag** is a separate chip (`Flag` icon, accent-soft colors, label "Flagged") and is never merged with the mastery chip.

### 2.4 Semantic colors

| Semantic | Icon | Light fg / bg / border / solid | Dark fg / bg / border / solid | Used for |
|---|---|---|---|---|
| `danger` | `OctagonAlert` | `#A8261C` / `#FCEFED` / `#F0C2BC` / `#B42318` | `#FF9E94` / `#3A1F1C` / `#6E302A` / `#C0392B` | Errors, destructive confirm, schedule conflicts |
| `warning` | `TriangleAlert` | `#7E5300` / `#FBF3DE` / `#E8D29A` / `#B07D00` | `#F0C46A` / `#33290F` / `#6A5428` / `#E2B24A` | Plan shortfall, stale calendar cache, uncertain timer gap, assisted-attempt warning |
| `success` | `CircleCheck` | `#2B6A3D` / `#ECF5EE` / `#BAD9C2` / `#2E7646` | `#8DD3A0` / `#1A2E21` / `#2F5A3B` / `#6CC488` | Saved/committed, connected, completed |
| `info` | `Info` | `#24529E` / `#EDF2FB` / `#C3D4F0` / `#2C5BC9` | `#9DBBF6` / `#1C2639` / `#30466F` / `#7FA3F5` | Neutral notices, low grader confidence, "what gets sent" disclosures |

`danger-solid` is the destructive-button fill (white text). Danger and relearn share a hue on purpose: both mean "this needs you"; they are distinguished by icon and label.

### 2.5 Course color palette

Users pick a **key**, not a hex. The DB stores the key (`course.color = "lagoon"`); the UI maps it to tokens so theme switching works and arbitrary hex values never break contrast. Every value below passes **4.5:1 as text** on `--bg-surface`, `--bg-window` and on its own tint, in both themes, so it can safely color the course code text.

| Key | Name | Light | Dark | Light ratio (surface / window / tint) | Dark ratio (surface / raised / tint) |
|---|---|---|---|---|---|
| `ink` | Ink | `#4558C8` | `#97A3F0` | 6.03 / 5.53 / 5.22 | 6.93 / 6.12 / 5.19 |
| `sky` | Sky | `#1D72AD` | `#6CB5E8` | 5.17 / 4.74 / 4.52 | 7.40 / 6.53 / 5.48 |
| `lagoon` | Lagoon | `#0F7480` | `#4FC0C9` | 5.48 / 5.03 / 4.77 | 7.64 / 6.74 / 5.61 |
| `pine` | Pine | `#2D6E52` | `#6FC39E` | 6.06 / 5.56 / 5.25 | 7.84 / 6.92 / 5.74 |
| `moss` | Moss | `#5A7024` | `#A9C46A` | 5.56 / 5.10 / 4.87 | 8.48 / 7.49 / 6.10 |
| `ochre` | Ochre | `#956200` | `#DDAA45` | 5.22 / 4.78 / 4.56 | 7.79 / 6.88 / 5.72 |
| `clay` | Clay | `#B04A2A` | `#EE8F6E` | 5.44 / 4.99 / 4.73 | 6.91 / 6.10 / 5.20 |
| `rose` | Rose | `#B33A64` | `#EE8BAF` | 5.67 / 5.19 / 4.88 | 7.03 / 6.21 / 5.29 |
| `plum` | Plum | `#7A4A9C` | `#BC9BDD` | 6.39 / 5.86 / 5.54 | 6.97 / 6.16 / 5.20 |
| `slate` | Slate | `#4E6175` | `#9DB0C4` | 6.38 / 5.85 / 5.54 | 7.42 / 6.55 / 5.47 |

Tint = course color at **10% alpha in light, 16% in dark, always composited over `--bg-surface`**. Implementation (v1.1, because the macOS 12 minimum rules out `color-mix()`): each key also has an `--course-<key>-rgb` triplet, `[data-course]` sets `--course-tint: rgb(var(--course-rgb) / var(--course-tint-amount))`, and every tinted background uses the `bg-course-tint` utility, which paints the tint *over an opaque surface*: `background: linear-gradient(var(--course-tint), var(--course-tint)) var(--bg-surface)`. Never put the bare translucent tint on another background: over `--bg-window` six of ten course colors drop below 4.5:1 as text (sky 4.16, ochre 4.20, clay 4.36, lagoon 4.39, moss 4.48, rose 4.49) and over `--bg-selected` as low as 3.54. The ratios in the table assume the composited tint. Default for a new course: next unused key in table order. Archived courses render their color through `--course-slate` regardless of key, plus an "Archived" chip.

Rule: course color appears only as (a) the course code text, (b) a 6px dot, (c) a 3px left bar on planner blocks/list rows, (d) the card header tint. Never as a full-saturation fill behind body text, never on buttons.

### 2.6 WCAG AA contrast — computed ratios

Computed with the WCAG 2.x relative-luminance formula (sRGB, alpha flattened). AA requires 4.5:1 for normal text, 3:1 for large text (≥24px, or ≥18.66px bold) and for UI component boundaries/graphics.

**Light theme text**

| Foreground | on window `#F6F5F1` | on sidebar `#EEECE6` | on surface `#FFFFFF` | on inset `#F0EEE8` | Result |
|---|---|---|---|---|---|
| primary `#1D1C1A` | 15.61 | 14.41 | 17.03 | 14.68 | AAA |
| secondary `#5A564F` | 6.69 | 6.17 | 7.29 | 6.29 | AA (AAA on surface) |
| tertiary `#6F6A62` | 4.92 | 4.54 | 5.37 | 4.62 | AA — the tightest pair is sidebar (4.54); do not place tertiary text on anything darker than `--bg-sidebar` |
| accent-text `#2A57C4` | 5.91 | 5.45 | 6.44 | 5.55 | AA |
| border-strong `#8C867B` (non-text) | 3.31 | 3.06 | 3.61 | 3.11 | ≥3:1 for component boundaries |

**Dark theme text**

| Foreground | on window `#171716` | on sidebar `#1E1E1C` | on surface `#1F1F1D` | on raised `#292927` | on inset `#131312` | Result |
|---|---|---|---|---|---|---|
| primary `#EDEBE6` | 15.06 | 14.02 | 13.86 | 12.23 | 15.60 | AAA |
| secondary `#B3AEA5` | 8.13 | 7.57 | 7.48 | 6.60 | 8.42 | AAA |
| tertiary `#9A958B` | 6.02 | 5.60 | 5.54 | 4.89 | 6.24 | AA |
| accent-text `#8FB0F7` | 8.30 | 7.73 | 7.64 | 6.75 | 8.61 | AAA |
| border-strong `#7A766D` (non-text) | 3.96 | 3.69 | 3.65 | 3.22 | — | ≥3:1 |

**Buttons, focus, selection**

| Pair | Ratio |
|---|---|
| Light primary: white on `#2C5BC9` / hover `#244DB0` | 6.09 / 7.60 |
| Dark primary: white on `#3A64D0` / hover `#3359C4` | 5.37 / 6.24 |
| Light destructive: white on `#B42318` | 6.57 |
| Dark destructive: white on `#C0392B` | 5.44 |
| Focus ring light `#2C5BC9` vs surface / window | 6.09 / 5.58 |
| Focus ring dark `#7FA3F5` vs surface / raised | 6.65 / 5.87 |
| Accent-text on accent-soft (light `#2A57C4`/`#EAF0FC`; dark `#8FB0F7`/`#1E2638`) | 5.64 / 7.00 |
| Tertiary on accent-soft (light) | 4.69 |
| Sidebar selected light `#E4E2DC`: primary / secondary / accent-text | 13.14 / 5.63 / 4.97 |
| Sidebar selected dark `#2C2C2A`: primary / secondary / accent-text | 11.74 / 6.34 / 6.48 |
| Meter: reading fill vs track, light `#6F6A62`/`#E7E4DD` / dark `#9A958B`/`#33332F` | 4.23 / 4.26 |
| Text-field focus: `--focus` border vs surface (the halo is supplementary, not counted) | 6.09 light / 6.65 dark |
| External-busy block text light `#5A564F` on `#ECEAE4` / dark `#B3AEA5` on `#252523` | 6.06 / 6.96 |

**Status and semantic chips (fg on own bg; fg on surface)**

| Token | Light fg/bg | Light fg/surface | Dark fg/bg | Dark fg/surface |
|---|---|---|---|---|
| not_tested | 6.29 | 7.29 | 6.87 | 7.48 |
| relearn / danger | 6.32 | 7.10 | 7.59 | 8.31 |
| redo / warning | 6.07 | 6.72 | 8.74 | 10.07 |
| mastered_revisit / success | 5.84 | 6.50 | 8.21 | 9.40 |
| mastered (solid chip) | 5.53 (white on `#2E7646`) | — | 8.21 (`#0E1D13` on `#6CC488`) | — |
| info | 6.74 | 7.57 | 7.85 | 8.55 |

**Graphic solids vs surface (3:1 target for meaningful graphics)**: light relearn 5.20, redo 3.63, mastered_revisit 3.84, mastered 5.53; dark relearn 6.06, redo 8.41, mastered_revisit 5.45, mastered 7.77. `not_tested` solid (2.51 light / 2.93 dark) is intentionally below 3:1 because it represents absence; it is always paired with a dashed pattern and a text label/count, so information does not depend on it.

Known exemptions: `--text-disabled`, `--border-subtle`, `--border-default` (decorative separation; the component is identified by its content or by `--border-strong`). Re-run contrast checks whenever a token changes; add an automated test (e.g. a Vitest that parses the CSS tokens and asserts these pairs) so drift is caught in CI.

### 2.7 Ready-to-paste CSS tokens

Put this in `src/styles/tokens.css` and import it before Tailwind's layers. The dark block is intentionally duplicated inside the media query (CSS cannot share a rule between a selector and a media query); keep both copies identical — a unit test should diff them.

Theme resolution: the app writes `data-theme="light" | "dark"` on `<html>` from the user setting (Light / Dark / System → resolved via `matchMedia('(prefers-color-scheme: dark)')` and Tauri's window `theme` events). The media-query block is the pre-hydration / no-attribute fallback so there is never a white flash.

```css
/* ==========================================================================
   StudySpace tokens — "Quiet Paper"  v1.1
   ========================================================================== */

:root {
  color-scheme: light;

  /* ---- Typography ---- */
  --font-sans: -apple-system, BlinkMacSystemFont, "Segoe UI Variable Text", "Segoe UI", system-ui, "Helvetica Neue", Arial, sans-serif;
  --font-display: -apple-system, BlinkMacSystemFont, "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif;
  --font-serif: "New York", ui-serif, "Iowan Old Style", Charter, Georgia, Cambria, "Times New Roman", serif;
  --font-mono: ui-monospace, "SF Mono", "Cascadia Mono", "Cascadia Code", Consolas, Menlo, monospace;

  /* ---- Backgrounds ---- */
  --bg-window: #F6F5F1;
  --bg-sidebar: #EEECE6;
  --bg-surface: #FFFFFF;
  --bg-raised: #FFFFFF;
  --bg-inset: #F0EEE8;
  --bg-hover: rgba(29, 28, 26, 0.05);
  --bg-active: rgba(29, 28, 26, 0.08);
  --bg-selected: #E4E2DC;
  --bg-overlay: rgba(20, 19, 17, 0.32);

  /* ---- Text ---- */
  --text-primary: #1D1C1A;
  --text-secondary: #5A564F;
  --text-tertiary: #6F6A62;
  --text-disabled: #A8A39A;
  --text-inverse: #FFFFFF;

  /* ---- Borders ---- */
  --border-subtle: #ECE9E3;
  --border-default: #DEDAD2;
  --border-strong: #8C867B;

  /* ---- Accent ---- */
  --accent: #2C5BC9;
  --accent-hover: #244DB0;
  --accent-active: #1F4398;
  --accent-fg: #FFFFFF;
  --accent-text: #2A57C4;
  --accent-soft: #EAF0FC;
  --accent-soft-border: #C6D5F4;
  --focus: #2C5BC9;
  --focus-halo: rgba(44, 91, 201, 0.35);   /* text-field focus, offset 0 */

  /* ---- Mastery status ---- */
  --status-not-tested-fg: #5A564F;  --status-not-tested-bg: #F0EEE8;  --status-not-tested-border: #CFCAC0;  --status-not-tested-solid: #A8A39A;
  --status-relearn-fg: #A8261C;     --status-relearn-bg: #FCEFED;     --status-relearn-border: #F0C2BC;     --status-relearn-solid: #C8372D;
  --status-redo-fg: #7E5300;        --status-redo-bg: #FBF3DE;        --status-redo-border: #E8D29A;        --status-redo-solid: #B07D00;
  --status-revisit-fg: #2B6A3D;     --status-revisit-bg: #ECF5EE;     --status-revisit-border: #BAD9C2;     --status-revisit-solid: #45915E;
  --status-mastered-fg: #FFFFFF;    --status-mastered-bg: #2E7646;    --status-mastered-border: #2E7646;    --status-mastered-solid: #2E7646;

  /* ---- Semantic ---- */
  --danger-fg: #A8261C;   --danger-bg: #FCEFED;   --danger-border: #F0C2BC;   --danger-solid: #B42318;
  --warning-fg: #7E5300;  --warning-bg: #FBF3DE;  --warning-border: #E8D29A;  --warning-solid: #B07D00;
  --success-fg: #2B6A3D;  --success-bg: #ECF5EE;  --success-border: #BAD9C2;  --success-solid: #2E7646;
  --info-fg: #24529E;     --info-bg: #EDF2FB;     --info-border: #C3D4F0;     --info-solid: #2C5BC9;

  /* ---- Meters (course card / analytics) ---- */
  --meter-track: #E7E4DD;
  --meter-reading: #6F6A62;
  --meter-coverage: #2C5BC9;
  --meter-mastery: #2E7646;

  /* ---- Planner ---- */
  --block-busy-bg: #ECEAE4;
  --block-busy-stripe: rgba(29, 28, 26, 0.07);
  --planner-now: #C8372D;            /* current-time line; always paired with a "Now" label */
  --planner-gridline: #ECE9E3;
  --planner-offhours: #F2F0EB;

  /* ---- Course colors ---- */
  --course-ink: #4558C8;
  --course-sky: #1D72AD;
  --course-lagoon: #0F7480;
  --course-pine: #2D6E52;
  --course-moss: #5A7024;
  --course-ochre: #956200;
  --course-clay: #B04A2A;
  --course-rose: #B33A64;
  --course-plum: #7A4A9C;
  --course-slate: #4E6175;
  /* rgb triplets for alpha tints (macOS 12 WebKit has no color-mix) */
  --course-ink-rgb: 69 88 200;
  --course-sky-rgb: 29 114 173;
  --course-lagoon-rgb: 15 116 128;
  --course-pine-rgb: 45 110 82;
  --course-moss-rgb: 90 112 36;
  --course-ochre-rgb: 149 98 0;
  --course-clay-rgb: 176 74 42;
  --course-rose-rgb: 179 58 100;
  --course-plum-rgb: 122 74 156;
  --course-slate-rgb: 78 97 117;
  --course-tint-amount: 0.10;

  /* ---- Radii ---- */
  --radius-xs: 4px;
  --radius-sm: 6px;
  --radius-md: 8px;
  --radius-lg: 12px;
  --radius-xl: 16px;
  --radius-pill: 999px;

  /* ---- Elevation ---- */
  --shadow-0: none;
  --shadow-1: 0 1px 2px rgba(31, 27, 20, 0.06), 0 1px 1px rgba(31, 27, 20, 0.04);
  --shadow-2: 0 2px 4px rgba(31, 27, 20, 0.05), 0 8px 20px -4px rgba(31, 27, 20, 0.10);
  --shadow-3: 0 2px 6px rgba(31, 27, 20, 0.06), 0 12px 32px -8px rgba(31, 27, 20, 0.20);
  --shadow-4: 0 4px 12px rgba(31, 27, 20, 0.08), 0 24px 64px -12px rgba(31, 27, 20, 0.28);

  /* ---- Motion ---- */
  --dur-instant: 80ms;
  --dur-fast: 140ms;
  --dur-base: 200ms;
  --dur-slow: 280ms;
  --ease-standard: cubic-bezier(0.2, 0, 0, 1);
  --ease-enter: cubic-bezier(0.05, 0.7, 0.1, 1);
  --ease-exit: cubic-bezier(0.3, 0, 0.8, 0.15);

  /* ---- Layout ---- */
  --sidebar-width: 232px;
  --sidebar-min: 200px;
  --sidebar-max: 320px;
  --toolbar-height: 52px;
  --traffic-light-inset: 78px;       /* horizontal space reserved for macOS window controls */
  --content-max-reading: 720px;
  --content-max-form: 640px;
  --content-max-wide: 1200px;
  --page-gutter: 32px;
  --inspector-w: 0px;                 /* set to 400px on <html> while a Page inspector is mounted */
  --viewer-w: 520px;                  /* source-viewer pane, user-resizable 420–720px, persisted */
}

/* Explicit dark theme */
:root[data-theme="dark"] {
  color-scheme: dark;

  --bg-window: #171716;
  --bg-sidebar: #1E1E1C;
  --bg-surface: #1F1F1D;
  --bg-raised: #292927;
  --bg-inset: #131312;
  --bg-hover: rgba(237, 235, 230, 0.06);
  --bg-active: rgba(237, 235, 230, 0.10);
  --bg-selected: #2C2C2A;
  --bg-overlay: rgba(0, 0, 0, 0.55);

  --text-primary: #EDEBE6;
  --text-secondary: #B3AEA5;
  --text-tertiary: #9A958B;
  --text-disabled: #5E5A54;
  --text-inverse: #171716;

  --border-subtle: #262624;
  --border-default: #33332F;
  --border-strong: #7A766D;

  --accent: #3A64D0;
  --accent-hover: #3359C4;
  --accent-active: #2C4FB0;
  --accent-fg: #FFFFFF;
  --accent-text: #8FB0F7;
  --accent-soft: #1E2638;
  --accent-soft-border: #2F4370;
  --focus: #7FA3F5;
  --focus-halo: rgba(127, 163, 245, 0.45);

  --status-not-tested-fg: #B3AEA5;  --status-not-tested-bg: #262624;  --status-not-tested-border: #4A4844;  --status-not-tested-solid: #6B675F;
  --status-relearn-fg: #FF9E94;     --status-relearn-bg: #3A1F1C;     --status-relearn-border: #6E302A;     --status-relearn-solid: #F07A6E;
  --status-redo-fg: #F0C46A;        --status-redo-bg: #33290F;        --status-redo-border: #6A5428;        --status-redo-solid: #E2B24A;
  --status-revisit-fg: #8DD3A0;     --status-revisit-bg: #1A2E21;     --status-revisit-border: #2F5A3B;     --status-revisit-solid: #4FA56D;
  --status-mastered-fg: #0E1D13;    --status-mastered-bg: #6CC488;    --status-mastered-border: #6CC488;    --status-mastered-solid: #6CC488;

  --danger-fg: #FF9E94;   --danger-bg: #3A1F1C;   --danger-border: #6E302A;   --danger-solid: #C0392B;
  --warning-fg: #F0C46A;  --warning-bg: #33290F;  --warning-border: #6A5428;  --warning-solid: #E2B24A;
  --success-fg: #8DD3A0;  --success-bg: #1A2E21;  --success-border: #2F5A3B;  --success-solid: #6CC488;
  --info-fg: #9DBBF6;     --info-bg: #1C2639;     --info-border: #30466F;     --info-solid: #7FA3F5;

  --meter-track: #33332F;
  --meter-reading: #9A958B;
  --meter-coverage: #7FA3F5;
  --meter-mastery: #6CC488;

  --block-busy-bg: #252523;
  --block-busy-stripe: rgba(237, 235, 230, 0.05);
  --planner-now: #F07A6E;
  --planner-gridline: #262624;
  --planner-offhours: #1A1A19;

  --course-ink: #97A3F0;
  --course-sky: #6CB5E8;
  --course-lagoon: #4FC0C9;
  --course-pine: #6FC39E;
  --course-moss: #A9C46A;
  --course-ochre: #DDAA45;
  --course-clay: #EE8F6E;
  --course-rose: #EE8BAF;
  --course-plum: #BC9BDD;
  --course-slate: #9DB0C4;
  --course-ink-rgb: 151 163 240;
  --course-sky-rgb: 108 181 232;
  --course-lagoon-rgb: 79 192 201;
  --course-pine-rgb: 111 195 158;
  --course-moss-rgb: 169 196 106;
  --course-ochre-rgb: 221 170 69;
  --course-clay-rgb: 238 143 110;
  --course-rose-rgb: 238 139 175;
  --course-plum-rgb: 188 155 221;
  --course-slate-rgb: 157 176 196;
  --course-tint-amount: 0.16;

  --shadow-1: 0 1px 2px rgba(0, 0, 0, 0.40);
  --shadow-2: inset 0 1px 0 rgba(255, 255, 255, 0.04), 0 8px 20px -4px rgba(0, 0, 0, 0.50);
  --shadow-3: inset 0 1px 0 rgba(255, 255, 255, 0.05), 0 12px 32px -8px rgba(0, 0, 0, 0.60);
  --shadow-4: inset 0 1px 0 rgba(255, 255, 255, 0.06), 0 24px 64px -12px rgba(0, 0, 0, 0.70);
}

/* System fallback when no explicit theme attribute is set (keep identical to the block above) */
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]):not([data-theme="dark"]) {
    color-scheme: dark;

    --bg-window: #171716;
    --bg-sidebar: #1E1E1C;
    --bg-surface: #1F1F1D;
    --bg-raised: #292927;
    --bg-inset: #131312;
    --bg-hover: rgba(237, 235, 230, 0.06);
    --bg-active: rgba(237, 235, 230, 0.10);
    --bg-selected: #2C2C2A;
    --bg-overlay: rgba(0, 0, 0, 0.55);

    --text-primary: #EDEBE6;
    --text-secondary: #B3AEA5;
    --text-tertiary: #9A958B;
    --text-disabled: #5E5A54;
    --text-inverse: #171716;

    --border-subtle: #262624;
    --border-default: #33332F;
    --border-strong: #7A766D;

    --accent: #3A64D0;
    --accent-hover: #3359C4;
    --accent-active: #2C4FB0;
    --accent-fg: #FFFFFF;
    --accent-text: #8FB0F7;
    --accent-soft: #1E2638;
    --accent-soft-border: #2F4370;
    --focus: #7FA3F5;
    --focus-halo: rgba(127, 163, 245, 0.45);

    --status-not-tested-fg: #B3AEA5;  --status-not-tested-bg: #262624;  --status-not-tested-border: #4A4844;  --status-not-tested-solid: #6B675F;
    --status-relearn-fg: #FF9E94;     --status-relearn-bg: #3A1F1C;     --status-relearn-border: #6E302A;     --status-relearn-solid: #F07A6E;
    --status-redo-fg: #F0C46A;        --status-redo-bg: #33290F;        --status-redo-border: #6A5428;        --status-redo-solid: #E2B24A;
    --status-revisit-fg: #8DD3A0;     --status-revisit-bg: #1A2E21;     --status-revisit-border: #2F5A3B;     --status-revisit-solid: #4FA56D;
    --status-mastered-fg: #0E1D13;    --status-mastered-bg: #6CC488;    --status-mastered-border: #6CC488;    --status-mastered-solid: #6CC488;

    --danger-fg: #FF9E94;   --danger-bg: #3A1F1C;   --danger-border: #6E302A;   --danger-solid: #C0392B;
    --warning-fg: #F0C46A;  --warning-bg: #33290F;  --warning-border: #6A5428;  --warning-solid: #E2B24A;
    --success-fg: #8DD3A0;  --success-bg: #1A2E21;  --success-border: #2F5A3B;  --success-solid: #6CC488;
    --info-fg: #9DBBF6;     --info-bg: #1C2639;     --info-border: #30466F;     --info-solid: #7FA3F5;

    --meter-track: #33332F;
    --meter-reading: #9A958B;
    --meter-coverage: #7FA3F5;
    --meter-mastery: #6CC488;

    --block-busy-bg: #252523;
    --block-busy-stripe: rgba(237, 235, 230, 0.05);
    --planner-now: #F07A6E;
    --planner-gridline: #262624;
    --planner-offhours: #1A1A19;

    --course-ink: #97A3F0;
    --course-sky: #6CB5E8;
    --course-lagoon: #4FC0C9;
    --course-pine: #6FC39E;
    --course-moss: #A9C46A;
    --course-ochre: #DDAA45;
    --course-clay: #EE8F6E;
    --course-rose: #EE8BAF;
    --course-plum: #BC9BDD;
    --course-slate: #9DB0C4;
    --course-ink-rgb: 151 163 240;
    --course-sky-rgb: 108 181 232;
    --course-lagoon-rgb: 79 192 201;
    --course-pine-rgb: 111 195 158;
    --course-moss-rgb: 169 196 106;
    --course-ochre-rgb: 221 170 69;
    --course-clay-rgb: 238 143 110;
    --course-rose-rgb: 238 139 175;
    --course-plum-rgb: 188 155 221;
    --course-slate-rgb: 157 176 196;
    --course-tint-amount: 0.16;

    --shadow-1: 0 1px 2px rgba(0, 0, 0, 0.40);
    --shadow-2: inset 0 1px 0 rgba(255, 255, 255, 0.04), 0 8px 20px -4px rgba(0, 0, 0, 0.50);
    --shadow-3: inset 0 1px 0 rgba(255, 255, 255, 0.05), 0 12px 32px -8px rgba(0, 0, 0, 0.60);
    --shadow-4: inset 0 1px 0 rgba(255, 255, 255, 0.06), 0 24px 64px -12px rgba(0, 0, 0, 0.70);
  }
}

/* ---- Course scoping helper: set data-course="<key>" on any container ---- */
[data-course="ink"]    { --course: var(--course-ink);    --course-rgb: var(--course-ink-rgb); }
[data-course="sky"]    { --course: var(--course-sky);    --course-rgb: var(--course-sky-rgb); }
[data-course="lagoon"] { --course: var(--course-lagoon); --course-rgb: var(--course-lagoon-rgb); }
[data-course="pine"]   { --course: var(--course-pine);   --course-rgb: var(--course-pine-rgb); }
[data-course="moss"]   { --course: var(--course-moss);   --course-rgb: var(--course-moss-rgb); }
[data-course="ochre"]  { --course: var(--course-ochre);  --course-rgb: var(--course-ochre-rgb); }
[data-course="clay"]   { --course: var(--course-clay);   --course-rgb: var(--course-clay-rgb); }
[data-course="rose"]   { --course: var(--course-rose);   --course-rgb: var(--course-rose-rgb); }
[data-course="plum"]   { --course: var(--course-plum);   --course-rgb: var(--course-plum-rgb); }
[data-course="slate"], [data-archived="true"] { --course: var(--course-slate); --course-rgb: var(--course-slate-rgb); }
[data-course] {
  --course-tint: rgb(var(--course-rgb) / var(--course-tint-amount));   /* translucent: never use bare */
  --course-tint-border: rgb(var(--course-rgb) / 0.28);
}
/* Tailwind v4 utility (index.css): the tint always composited over an opaque surface */
@utility bg-course-tint {
  background: linear-gradient(var(--course-tint), var(--course-tint)) var(--bg-surface);
}

:root[data-platform="windows"] { --traffic-light-inset: 0px; }

/* ---- Global base ---- */
html { font-size: 16px; }                     /* Settings > Text size scales this: 15px / 16px / 18px */
body {
  font-family: var(--font-sans);
  font-size: 0.875rem;                         /* 14px body */
  line-height: 1.5714;                         /* 22px */
  color: var(--text-primary);
  background: var(--bg-window);
  -webkit-font-smoothing: antialiased;
  text-rendering: optimizeLegibility;
  font-feature-settings: "kern" 1;
}
:focus { outline: none; }
:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.tnum, time, [data-numeric] { font-variant-numeric: tabular-nums; }
button, [role="tab"], [role="menuitem"] { cursor: default; }
.chrome { -webkit-user-select: none; user-select: none; }   /* sidebar, toolbar, tabs */
::selection { background: var(--accent-soft); color: var(--text-primary); }

@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 1ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 1ms !important;
    scroll-behavior: auto !important;
  }
}
@media (prefers-contrast: more) {
  :root { --border-default: var(--border-strong); --border-subtle: var(--border-default); }
}
```

v1.1: the macOS minimum is 12.0, whose WebKit may lack `color-mix()`, so no token or component may depend on it. Tints use the rgb-triplet + `bg-course-tint` pattern above. The canonical copy of this block is `src/styles/tokens.css`; if the two diverge, fix the code to match this document or update this document in the same change.

**shadcn/ui alias layer** (so generated primitives pick up the system without edits). Add after the tokens, and change the shadcn Tailwind config to use `var(--x)` directly rather than `hsl(var(--x))`:

```css
:root, :root[data-theme="dark"] {
  --background: var(--bg-window);
  --foreground: var(--text-primary);
  --card: var(--bg-surface);
  --card-foreground: var(--text-primary);
  --popover: var(--bg-raised);
  --popover-foreground: var(--text-primary);
  --primary: var(--accent);
  --primary-foreground: var(--accent-fg);
  --secondary: var(--bg-surface);
  --secondary-foreground: var(--text-primary);
  --muted: var(--bg-inset);
  --muted-foreground: var(--text-secondary);
  --destructive: var(--danger-solid);
  --destructive-foreground: #FFFFFF;
  --border: var(--border-default);
  --input: var(--border-strong);
  --ring: var(--focus);
  --radius: var(--radius-md);
}
```

### 2.8 Tailwind mapping

Tailwind v3 (`tailwind.config.ts`). Theme switching is done by tokens, so **do not use `dark:` variants** for colors; if a one-off is unavoidable, use the selector variant below.

```ts
import type { Config } from "tailwindcss";

const v = (name: string) => `var(--${name})`;
const status = (k: string) => ({ fg: v(`status-${k}-fg`), bg: v(`status-${k}-bg`), border: v(`status-${k}-border`), solid: v(`status-${k}-solid`) });
const sem = (k: string) => ({ fg: v(`${k}-fg`), bg: v(`${k}-bg`), border: v(`${k}-border`), solid: v(`${k}-solid`) });

export default {
  darkMode: ["selector", '[data-theme="dark"]'],
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        window: v("bg-window"),
        sidebar: v("bg-sidebar"),
        surface: v("bg-surface"),
        raised: v("bg-raised"),
        inset: v("bg-inset"),
        hover: v("bg-hover"),
        pressed: v("bg-active"),
        selected: v("bg-selected"),
        overlay: v("bg-overlay"),
        fg: {
          DEFAULT: v("text-primary"),
          primary: v("text-primary"),
          secondary: v("text-secondary"),
          tertiary: v("text-tertiary"),
          disabled: v("text-disabled"),
          inverse: v("text-inverse"),
        },
        line: { subtle: v("border-subtle"), DEFAULT: v("border-default"), strong: v("border-strong") },
        accent: {
          DEFAULT: v("accent"), hover: v("accent-hover"), active: v("accent-active"),
          fg: v("accent-fg"), text: v("accent-text"), soft: v("accent-soft"), "soft-border": v("accent-soft-border"),
        },
        focus: v("focus"),
        status: {
          "not-tested": status("not-tested"),
          relearn: status("relearn"),
          redo: status("redo"),
          revisit: status("revisit"),
          mastered: status("mastered"),
        },
        danger: sem("danger"), warning: sem("warning"), success: sem("success"), info: sem("info"),
        meter: { track: v("meter-track"), reading: v("meter-reading"), coverage: v("meter-coverage"), mastery: v("meter-mastery") },
        course: {
          DEFAULT: v("course"), tint: v("course-tint"), "tint-border": v("course-tint-border"),
          ink: v("course-ink"), sky: v("course-sky"), lagoon: v("course-lagoon"), pine: v("course-pine"),
          moss: v("course-moss"), ochre: v("course-ochre"), clay: v("course-clay"), rose: v("course-rose"),
          plum: v("course-plum"), slate: v("course-slate"),
        },
      },
      fontFamily: {
        sans: v("font-sans"),
        display: v("font-display"),
        serif: v("font-serif"),
        mono: v("font-mono"),
      },
      fontSize: {
        // name: [size, { lineHeight, letterSpacing, fontWeight }]
        "display":  ["2rem",      { lineHeight: "2.375rem", letterSpacing: "-0.02em",  fontWeight: "600" }], // 32/38
        "title-1":  ["1.5rem",    { lineHeight: "1.875rem", letterSpacing: "-0.015em", fontWeight: "600" }], // 24/30
        "title-2":  ["1.1875rem", { lineHeight: "1.625rem", letterSpacing: "-0.01em",  fontWeight: "600" }], // 19/26
        "title-3":  ["1rem",      { lineHeight: "1.375rem", letterSpacing: "-0.005em", fontWeight: "600" }], // 16/22
        "body-lg":  ["0.9375rem", { lineHeight: "1.5rem",   letterSpacing: "0",        fontWeight: "400" }], // 15/24
        "body":     ["0.875rem",  { lineHeight: "1.375rem", letterSpacing: "0",        fontWeight: "400" }], // 14/22
        "callout":  ["0.8125rem", { lineHeight: "1.125rem", letterSpacing: "0",        fontWeight: "400" }], // 13/18
        "caption":  ["0.75rem",   { lineHeight: "1rem",     letterSpacing: "0.005em",  fontWeight: "500" }], // 12/16
        "micro":    ["0.6875rem", { lineHeight: "0.875rem", letterSpacing: "0.02em",   fontWeight: "600" }], // 11/14
        "question": ["1.25rem",   { lineHeight: "1.875rem", letterSpacing: "-0.005em", fontWeight: "400" }], // 20/30 serif
        "reading":  ["1rem",      { lineHeight: "1.625rem", letterSpacing: "0",        fontWeight: "400" }], // 16/26 serif
        "stat":     ["1.75rem",   { lineHeight: "2rem",     letterSpacing: "-0.02em",  fontWeight: "600" }], // 28/32 tnum
        "timer":    ["4.5rem",    { lineHeight: "1",        letterSpacing: "-0.03em",  fontWeight: "300" }], // 72/72 tnum
      },
      borderRadius: { xs: v("radius-xs"), sm: v("radius-sm"), md: v("radius-md"), lg: v("radius-lg"), xl: v("radius-xl"), pill: v("radius-pill") },
      boxShadow: { 0: v("shadow-0"), 1: v("shadow-1"), 2: v("shadow-2"), 3: v("shadow-3"), 4: v("shadow-4") },
      transitionDuration: { instant: "80ms", fast: "140ms", base: "200ms", slow: "280ms" },
      transitionTimingFunction: { standard: v("ease-standard"), enter: v("ease-enter"), exit: v("ease-exit") },
      maxWidth: { reading: v("content-max-reading"), form: v("content-max-form"), wide: v("content-max-wide") },
      width: { sidebar: v("sidebar-width") },
      height: { toolbar: v("toolbar-height") },
      spacing: { gutter: v("page-gutter"), "traffic-lights": v("traffic-light-inset") },
    },
  },
  plugins: [],
} satisfies Config;
```

Opacity modifiers (`bg-accent/50`) do not work with hex CSS variables in v3; use the dedicated tokens (`bg-accent-soft`, `bg-hover`) instead. **Tailwind v4** equivalent: put the same names in `@theme inline { --color-surface: var(--bg-surface); --color-fg-secondary: var(--text-secondary); … --font-sans: var(--font-sans); --radius-md: var(--radius-md); }` — v4 resolves `/50` modifiers via `color-mix`, so they work there.

**v1.1, as implemented:** the app uses Tailwind v4 (`src/styles/index.css`, `@theme inline`) with the default palette removed (`--color-*: initial`), so only design-system colors exist. Because `/50`-style modifiers compile to `color-mix()`, which the macOS 12 WebKit may lack, **do not use opacity modifiers on token colors**; use the dedicated tokens. Tinted course backgrounds use the `@utility bg-course-tint` (§2.5), which composites over surface; never `bg-[var(--course-tint)]` or any other use of the bare translucent variable as a background. (If a `--color-course-tint` theme mapping also exists, the `@utility` must win; keep a component test that asserts the computed background is opaque.) The dark variant is `@custom-variant dark (&:where([data-theme="dark"], [data-theme="dark"] *))`; as before, prefer tokens over `dark:`.

---

## 3. Typography

### 3.1 Families

| Role | Stack | Resolves to (macOS / Windows) | Use |
|---|---|---|---|
| Sans (UI) | `--font-sans` | SF Pro Text / Segoe UI Variable Text | Everything by default |
| Display | `--font-display` | SF Pro Display (auto optical size via -apple-system) / Segoe UI Variable Display | `display`, `title-1`, big timer, stats |
| Serif (reading) | `--font-serif` | New York / Georgia (Cambria fallback) | Question prompts, correct answers in feedback, cheat-sheet bodies, tutor long-form answers, source excerpts |
| Mono | `--font-mono` | SF Mono / Cascadia Mono | Inline code, keyboard shortcut hints, IDs in diagnostics only |

No web font downloads, ever (CSP and offline-first). Do not reference "SF Pro" by name as the first entry: WebKit only exposes it via `-apple-system`/`system-ui`.

**Why the serif:** the spec's core loop is *reading and recalling*. Setting the question prompt and the model answer in a book serif (New York) marks the line between "the app's chrome" and "the material you are studying", slows the eye slightly and feels like an exam paper. Answers the *user* types stay in sans (it is their scratch work). On Windows the serif falls back to Georgia, which is excellent at 16–20px.

### 3.2 Type scale

| Token | Size / line height | Weight | Tracking | Family | Use |
|---|---|---|---|---|---|
| `display` | 32 / 38 | 600 | -0.02em | display | Page hero (Overview date), empty Timer screen |
| `title-1` | 24 / 30 | 600 | -0.015em | display | Page titles ("Courses", course name in workspace) |
| `title-2` | 19 / 26 | 600 | -0.01em | sans | Section headers inside a page, dialog titles |
| `title-3` | 16 / 22 | 600 | -0.005em | sans | Card titles, panel headers |
| `question` | 20 / 30 | 400 | -0.005em | **serif** | Practice question prompt |
| `reading` | 16 / 26 | 400 | 0 | **serif** | Cheat-sheet body, feedback correct answer, tutor messages, excerpts. Max measure 68ch |
| `body-lg` | 15 / 24 | 400 | 0 | sans | Answer textarea, onboarding copy |
| `body` | 14 / 22 | 400 | 0 | sans | Default UI body |
| `callout` | 13 / 18 | 400 (500 for labels) | 0 | sans | Sidebar items, buttons, tabs, table cells, form labels |
| `caption` | 12 / 16 | 500 | +0.005em | sans | Metadata, chip text, meter labels, timestamps |
| `micro` | 11 / 14 | 600 | +0.02em | sans | Sidebar section headers, calendar hour labels. Sentence case, **not uppercase** |
| `stat` | 28 / 32 | 600 | -0.02em | display, `tabular-nums` | Dashboard figures (hours, counts) |
| `timer` | 72 / 72 | 300 | -0.03em | display, `tabular-nums` | Big timer |

Weights: only 400, 500, 600 (plus 300 for the big timer). Never 700+ in UI; bold inside reading text is 600.

### 3.3 Numerals

- `font-variant-numeric: tabular-nums` on: timer (big and pill), every duration, every count in tables/badges/sidebar, scores (`3 / 5 pts`), percentages, calendar times, analytics axes. Use the `.tnum` class or `data-numeric` attribute.
- Durations: `1 h 05 min` in prose, cards and tables; `1:05:42` in timers. Exactly one prose format (v1.1): never `1h14m`, never decimals of hours (`0.3 h`, `1.08 h`) in UI copy (write "about 20 min of review"); hour axes on charts may use `1 h`, `2 h` ticks. Round to the nearest minute for display. A non-zero duration under a minute is `< 1 min`, never `0 min` (`0 min` means exactly zero); the edit panel shows exact seconds (`Counts as 9 s`).
- Percentages: integers (`38%`); show `N/A` (with tooltip explaining the missing denominator) instead of `0%` when the denominator is zero. Distribution tables use largest-remainder rounding so rows sum to exactly 100%.
- Counts: real plurals (`1 source`, `2 sources`), never `item(s)`.

### 3.4 Dates, times and time zones (v1.1)

- **One formatter.** Every date, time and range goes through `lib/format.ts` (Intl with the user's locale and the OS 12/24h setting). No hand-built date strings. Formats: date `{weekday:'short', month:'short', day:'numeric'}` (`Thu, Dec 10` in en-US, `Thu 10 Dec` in en-GB); long date only in the Overview header; ranges with `Intl.DateTimeFormat.formatRange` (`9:00–11:00 a.m.`, `Nov 30 – Dec 6, 2026`). Compact ranges in narrow calendar columns: `9–11`, `11:10–1:10`.
- **User's zone first.** All times display in the Settings time zone. When an item was entered in a different zone, its original zone follows as secondary text: `Due Mon, Dec 7 · 10:35 p.m. (Tue 3:35 a.m. UTC)` in `text-fg-tertiary`. Never show a date only in the source zone — it can land on a different calendar day than the planner shows.
- **Date-only deadlines** read `end of day (23:59)` with the configured cutoff, never a clock time produced by a zone conversion.
- **Relative suffixes** only after an absolute date: `Thu 10 Dec · in 9 days`, `Synced just now · 11:28 p.m.` (date added only when not today).
- **Time-zone footnotes** (`Times in America/Toronto`) are `text-caption text-fg-tertiary` with a tertiary `Info` icon — not info-blue, which reads as a link.
- **Fixtures** for screenshots and tests use round local times (09:00, or date-only), so reviews don't chase artefacts like `1:19 a.m.`.

---

## 4. Spacing, radii, elevation, borders, motion

### 4.1 Spacing

4px grid; use Tailwind's default numeric scale (1 = 4px). Allowed steps: **2, 4, 6, 8, 12, 16, 20, 24, 32, 40, 48, 64**.

| Context | Value |
|---|---|
| Icon-to-label gap | 6px (buttons, chips), 8px (sidebar, list rows) |
| Control internal padding | 8px (sm), 12px (md), 16px (lg) horizontal |
| Card padding | 20px (course card 16px) |
| Gap between cards in grid | 16px |
| Section spacing within a page | 32px; between page title and first section 24px |
| Page gutter | 32px; 24px when window < 1024px wide |
| Stack of form fields | 16px; label-to-input 6px; help text below input 4px |

### 4.2 Radii

| Token | Value | Use |
|---|---|---|
| `xs` | 4px | Checkboxes, kbd hints, calendar blocks < 30 min |
| `sm` | 6px | Sidebar items, chips/badges, small buttons, menu items, calendar blocks |
| `md` | 8px | Buttons, inputs, segmented controls, toasts |
| `lg` | 12px | Cards, panels, popovers, question card |
| `xl` | 16px | Dialogs |
| `pill` | 999px | Timer pill and filter chips only |

Nested radii: inner radius = outer radius − padding (e.g., an inset well inside a 12px card with 4px padding uses 8px).

### 4.3 Elevation

| Level | Light | Dark | Use |
|---|---|---|---|
| 0 | none, `border-default` | none, `border-default` | Cards at rest, panels, sidebar |
| 1 | `shadow-1` | `shadow-1` | Secondary buttons, segmented selected thumb, timer pill |
| 2 | `shadow-2` | `shadow-2` + raised bg | Card hover, dropdown menus, tooltips |
| 3 | `shadow-3` | `shadow-3` + raised bg | Popovers (timer details, add-to-cheat-sheet), toasts |
| 4 | `shadow-4` | `shadow-4` + raised bg | Dialogs only |

Dark mode communicates elevation primarily through **lighter backgrounds** (`surface` → `raised`) and the 1px top inner highlight baked into the shadow tokens; shadows alone are invisible on dark.

### 4.4 Borders

- Every card and panel: 1px `border-default`. Cards are *outlined*, not shadowed, at rest — this is a large part of the calm look.
- Dividers inside components: 1px `border-subtle`.
- Interactive boundaries that must be found without other cues (inputs, checkboxes, radio, segmented control outline): `border-strong`.
- No double borders: a card inside a panel drops its border and uses `bg-inset` instead. v1.1: no bordered card inside a bordered card, ever (Settings sections hold rows separated by `border-t border-line-subtle`, not nested cards), and never more than two containers deep.
- Dashed 1px borders mean one of two things only: *not tested* (status chip) or *proposed / not yet committed* (plan preview blocks, AI-proposed tasks, draft cheat entries). Never decorative.

### 4.5 Motion

| Token | Duration | Easing | Use |
|---|---|---|---|
| `instant` | 80ms | standard | Button press, checkbox, toggle |
| `fast` | 140ms | standard | Hover color/border, tab underline, chip selection |
| `base` | 200ms | enter / exit | Popover, menu, tooltip (opacity + 4px translate), toast in |
| `slow` | 280ms | enter / exit | Dialog, side panel (replan preview, inspector), sidebar collapse |

Rules:
- Animate only `opacity`, `transform`, `background-color`, `border-color`, `color`. Never animate `height` of large regions or layout properties.
- Exit is ~70% of enter duration.
- Card hover: border to `border-strong`, `shadow-2`, `translateY(-1px)`, 140ms.
- The timer's digits never animate (no rolling counters). The running indicator is a static filled dot; at most a 2s opacity "breathe" between 100% and 60% — disabled under reduced motion.
- No confetti, no number count-up animations on stats (they misrepresent data as "growing"), no skeleton shimmer (use a static `bg-inset` block with a 1.6s opacity pulse 100→70%, off under reduced motion).
- **Reduced motion** (`prefers-reduced-motion: reduce` or Settings > Accessibility > Reduce motion, which sets `data-reduced-motion="true"` and the same rules): all transforms removed; overlays appear with opacity only at ≤ 100ms; no breathing, pulsing or auto-scrolling; calendar drag shows final position without spring.

---

## 5. Layout

### 5.1 App shell

```
+--------------------------+--------------------------------------------------------------+
| (traffic lights)  [<|]   |  Page title           [toolbar actions]   (timer pill)  (?)  |  <- 52px toolbar, drag region
|                          +--------------------------------------------------------------+
|  Sidebar                 |                                                              |
|  232px (200-320)         |  Content area (bg-window), scrolls independently            |
|  bg-sidebar              |  max-width per page type, centered, 32px gutters            |
|                          |                                                              |
|  ...nav...               |                                                              |
|                          |                                                              |
|  ----------------------  |                                                              |
|  Connection status       |                                                              |
+--------------------------+--------------------------------------------------------------+
```

- **Minimum window:** 960 × 640. Default: 1280 × 820. Restore last size/position.
- **Sidebar:** 232px default, user-resizable 200–320px by dragging its right edge (6px hit area, `col-resize` cursor), collapsible with ⌃⌘S (macOS) / Ctrl+Shift+S (Windows) and the toolbar `PanelLeft` button. Collapsed = 0px (no icon rail; the toolbar keeps navigation reachable via ⌘1–⌘9). Width and collapsed state persist.
- **Toolbar:** 52px, spans the content column only, background `bg-window`, 1px `border-subtle` bottom only after content scrolls under it (scroll-linked). Left padding equals the page gutter (`pl-[var(--page-gutter)]`) so the title aligns with content. Contains: sidebar toggle (when collapsed), page title (`title-3`, or breadcrumb `Courses › FIN 301`), page-specific actions (right-aligned, **ghost/secondary or icon buttons only — never a filled primary**; the page's primary action lives in the page header or filter row), the **timer pill**, then a `CircleHelp`/shortcuts button. Icon-only toolbar buttons always have a Tooltip with the shortcut (`Undo plan change (⌘Z)`, `Export calendar (.ics)`).
- **Drag region:** `data-tauri-drag-region` applies only to the element that carries it, not its children. The header and the title slot carry it; non-interactive title content gets `pointer-events-none` so clicks fall through to the drag region; breadcrumb links stay interactive. **[Mac check pending]**: dragging by the title text and double-click-to-zoom.
- **Right-hand pane (v1.1):** at most **one** right pane at a time — a Page inspector (400px, `--inspector-w`) *or* the source viewer (`--viewer-w`, §6.14). Both are inline flex siblings that make the content column reflow; neither is a fixed overlay. Opening the viewer temporarily replaces an open inspector, which restores (with its state) when the viewer closes. If the content column would fall below 520px, the sidebar auto-collapses and restores on close if the collapse was automatic. While any inspector is mounted, set `--inspector-w` on `<html>` (toasts use it, §6.8).
- Content scrolls; sidebar scrolls independently; the toolbar and sidebar footer never scroll. Inner scroll containers (calendar grid, threads) use `overscroll-behavior: contain`.

### 5.2 Title bar and platform handling

**macOS** (primary) — **[Mac check pending]** for everything in this block; implemented and verified on Windows builds only:
- `tauri.conf.json` window: `"titleBarStyle": "Overlay"`, `"hiddenTitle": true`, `"decorations": true`, `"trafficLightPosition": { "x": 18, "y": 19 }`. v1.1 correction: v1.0 said `y: 26`, but tao treats `y` as the top inset of the buttons, so 26 would put their centre near 33px, below the toolbar's 26px centre. `y ≈ 19` (= 52/2 − 7) should centre them. **Acceptance on a real Mac:** the light centres line up with the centre of the sidebar's `PanelLeft` button and the toolbar title; adjust ±2px and record the final value here. If the option is unsupported, keep the default position and shrink `--toolbar-height` to 44px.
- **Native window theme:** whenever the resolved theme changes, call `getCurrentWindow().setTheme('light' | 'dark' | null)` (`null` = Match system) next to the code that writes `data-theme`, so the title bar, traffic-light area, native select menus, date pickers, scrollbars and context menus follow the app, not only the OS. Set the window background (`backgroundColor` window option where the pinned Tauri supports it, otherwise at runtime) to `#F6F5F1` / `#171716` for the resolved theme so launch never flashes white.
- **Menu bar:** build a custom `Menu` (keep the predefined Edit and Window items so ⌘C/⌘V/⌘A work in text fields): app menu with **Settings… ⌘,** and **Quit StudySpace ⌘Q**; View › Toggle Sidebar ⌃⌘S; Go › Overview…Cheat Sheets ⌘1–⌘8; Study › Start/Pause Timer ⌘⇧T, Mark for Revision ⌘⇧R, Add to Cheat Sheet ⌘⇧C. Menu items emit events to the frontend; every shortcut in the app is discoverable here.
- **Close vs quit (v1.1):** on macOS, closing the window (red button, ⌘W) **never quits and never prompts**: `prevent_close` + hide, the app stays in the Dock and the menu-bar extra, and `RunEvent::Reopen` (Dock click) shows the window again. Quitting is ⌘Q / "Quit StudySpace" (`RunEvent::ExitRequested`). Only if a timer is active does quit ask, once: "Quit StudySpace? The timer is running. If you quit, you'll be asked about the time StudySpace wasn't running when you reopen it." — Cancel / Pause & Quit / Quit. The Settings › Timer option "When you close the window while a timer is running" is hidden on macOS (or reworded "When you quit while a timer is running").
- **Context menus:** `preventDefault` on `contextmenu` for `.chrome`, cards and rows; course cards, chapter rows, topic rows, planner blocks and cheat-sheet entries get a Radix ContextMenu with the same items as their overflow menu. Text inputs keep the native menu (spelling, Look Up).
- **Bring to front:** when an OAuth loopback redirect lands, call `window.set_focus()` (and `unminimize`) and show a confirming toast; on macOS the browser otherwise stays in front.
- The sidebar's top 52px is empty except the traffic lights (reserve `--traffic-light-inset` = 78px from the left) and a right-aligned `PanelLeft` collapse button. When the sidebar is collapsed, the toolbar gets `padding-left: var(--traffic-light-inset)`.
- **Translucency, honestly** **[Mac check pending — vibrancy not adopted]:** CSS `backdrop-filter` blurs only webview content, not the desktop behind the window. Default sidebar is therefore **opaque `bg-sidebar`** (a warm tint one step darker than the window) — it reads as a source list without pretending. Optional enhancement behind an ADR: Tauri `windowEffects` with the macOS `sidebar` material plus a transparent window, which then sets `[data-vibrancy="on"]` and `--bg-sidebar: transparent`. Only adopt it if it does not require `macOSPrivateApi` for the chosen distribution path and passes contrast checks over arbitrary wallpapers (it often does not for tertiary text — test before enabling).
- Use `backdrop-filter: saturate(180%) blur(20px)` with `bg-window` at 80% alpha only for **sticky headers over scrolled content** (toolbar on scroll, sticky table headers), where it is real.
- **Keyboard labels:** every displayed shortcut goes through `shortcutLabel()` — `⌘↵`, `⌥ + arrow keys`, `⌘⇧R` on macOS; `Ctrl+Enter`, `Alt + arrow keys` on Windows. No hard-coded "Ctrl" or "Alt" strings in copy.

**Windows:**
- Keep the **native title bar** (`decorations: true`, default style) to preserve Snap Layouts, accessibility and correct caption buttons. The 52px app toolbar sits below it; no traffic-light inset (`--traffic-light-inset: 0`, set via `[data-platform="windows"]`). `setTheme` (above) makes the native title bar follow the app theme; an optional caption-color match via DWM is ADR territory.
- Closing the window while a timer runs asks once: keep running in the tray or quit, with "Remember my choice" (Settings › Timer). Without an active timer, close quits.
- Optional later: Mica via `windowEffects` (Windows 11) — ADR required, same contrast caveats.
- Shortcuts display `Ctrl` instead of `⌘`; never show both.

Set `data-platform="macos" | "windows"` on `<html>` at startup for these differences; no other platform branching in components.

### 5.3 Persistent compact timer pill

- **Location:** right end of the toolbar, before the help button, on every route (it lives in the shell, not in pages). Not in the sidebar (it would disappear when collapsed) and never floating over content.
- Also mirrored in the macOS menu bar extra / Windows tray (spec 12; details in §6.12).
- Connection status (ChatGPT, Google Calendar) lives in the **sidebar footer**; when the sidebar is collapsed, a single status icon appears in the toolbar next to the timer pill (`Plug` icon; `CircleAlert` overlay in warning color if any service needs attention), opening the same status popover.

### 5.4 Content widths

| Page type | Max width | Examples |
|---|---|---|
| Reading / focus | 720px (question column 680px) | Practice question, feedback, cheat-sheet list and editor, tutor thread |
| Forms | 640px | Settings, onboarding, course settings |
| Wide | 1200px | Overview, Course library, course Overview tab, Revision table, Analytics, Timer history |
| Fluid | full content width | Planner calendar, document viewer with source pane |

Content is centered within the content column. Do not stretch cards to fill ultra-wide windows; let whitespace grow. v1.1: cheat-sheet lists moved from wide to reading (at 1200px the 68ch body left half of every card empty); only their filter row may span wide.

### 5.5 Density

- **Comfortable (default):** list/table rows 40px, sidebar items 30px, buttons md 32px, inputs 32px.
- **Compact (Settings > Appearance):** rows 32px, sidebar items 28px, card padding −4px, section spacing 24px. Type sizes do not change with density; Text size is a separate setting (html font-size 15 / 16 / 18px).

---

## 6. Component specs

All components: visible focus ring (`outline: 2px solid var(--focus); outline-offset: 2px`), keyboard operable, accessible name, disabled state uses `--text-disabled` and removes hover. States are listed as *rest / hover / pressed / selected / disabled* where relevant.

### 6.1 Sidebar

- Container: `bg-sidebar`, 1px `border-subtle` right edge, padding 8px horizontally, top 52px reserved (see 5.2).
- **Section header:** `micro` (11/14, 600), `text-tertiary`, padding 12px 8px 4px. Sections: (none) Overview · Courses · Planner · Assignments · Timer · Analytics, then **Study**: Revision · Cheat Sheets, then **Pinned courses** (up to 6, user-pinned), then Settings pinned at the bottom above the status footer.
- **Nav item:** height 30px (28 compact), radius `sm`, padding 0 8px, gap 8px.
  - Icon: lucide 16px, stroke 1.75, `text-secondary`.
  - Label: `callout` 13/18, 400, `text-primary`, single line, ellipsis.
  - Trailing count (optional): `caption`, `text-tertiary`, `tabular-nums` (e.g., Revision due count, Assignments due this week). Only real counts; hide at 0.
  - Hover: `bg-hover`. Pressed: `bg-active`.
  - Selected: `bg-selected`, label weight 500, icon `accent-text`. `aria-current="page"`.
- **Pinned course item:** 6px course-color dot in place of icon (with `--course` from `data-course`), label = course code + title truncated (`FIN 301 Corporate Finance`).
- **Status footer:** 1px `border-subtle` top, padding 8px. Two rows, 26px each, `caption`:
  - `[Bot] ChatGPT · Connected` (success icon `CircleCheck` 12px) / `Not connected` (tertiary, **`Unplug`** — v1.1; `CircleDashed` is reserved for Not tested) / `Demo mode` (tertiary, `FlaskConical`) / `Needs sign-in` (warning, `KeyRound`) / `Usage limit reached` (warning) / `Offline` (tertiary, `WifiOff`).
  - `[CalendarDays] Calendar · Synced 4 min ago` (label "Calendar", not "Google Calendar", with `whitespace-nowrap` so the status never wraps) / `Synced 3 h ago` (warning icon once stale — same threshold as the planner's stale banner) / `Offline · cached` (warning) / `Needs sign-in` (warning, `KeyRound`) / `Not connected` (`Unplug`).
  - Click opens a status popover with details and Connect/Reconnect actions. Never show green "Connected" before the backend confirms.

### 6.2 Course card

Grid: `grid-template-columns: repeat(auto-fill, minmax(264px, 1fr))`, gap 16px, inside the 1200px container (4 columns at full width). Card min-height 212px. `data-course="<key>"` on the card root.

```
+------------------------------------------+
| (course tint header, 52px)               |
| * FIN 301                    Spring 2027 |   code: caption 600, color var(--course); semester: caption tertiary
+------------------------------------------+
| Corporate Finance and                    |   title-3, 2 lines max, ellipsis
| Valuation                                |
|                                          |
| [CalendarClock] Midterm · Thu 12 Dec     |   caption secondary; "· in 9 days" tertiary
|                                          |
| [BookOpen]   Reading   ======----  7/12  |   meter rows: caption label, 4px meter, tnum value
| [ListChecks] Coverage  ===-------   38%  |
| [BadgeCheck] Mastery   =---------   12%  |
|------------------------------------------|
| 12 chapters                         [...] |  caption tertiary; overflow menu (ghost icon button)
+------------------------------------------+
```

- Surface `bg-surface`, 1px `border-default`, radius `lg`, overflow hidden. Header band: `bg-course-tint` (composited, §2.5), 1px `--course-tint-border` bottom, padding 12px 16px, 6px course dot + code in `var(--course)` (`caption`, 600, +0.02em).
- Body padding 16px; title `title-3`; next assessment line 12px below.
- **Three separate indicators**, each its own row (never combined into one ring or score): icon 14px `text-tertiary`, label `caption text-secondary` (72px column), 4px meter (radius `pill`, track `--meter-track`, fill `--meter-reading` / `--meter-coverage` / `--meter-mastery`), value `caption tnum text-primary` right-aligned (40px column).
  - Reading = chapters marked read / total chapters → shows `7/12`.
  - Coverage = assessed in-scope topics / confirmed in-scope topics → `%`.
  - Mastery = mastered in-scope topics / confirmed in-scope topics → `%`.
  - No denominator (no chapters, or no confirmed topic inventory): empty track, value `N/A` in `text-tertiary`, tooltip "No confirmed topics yet — confirm the topic inventory to track coverage".
  - Each meter is `role="meter"` with `aria-valuenow/min/max` and `aria-label="Coverage 38 percent, 19 of 50 topics"`.
- No next assessment: line reads "No upcoming assessment" in `text-tertiary` with a `CalendarPlus` ghost link "Add".
- Footer: 1px `border-subtle` top, padding 8px 16px; `N chapters` and an overflow `MoreHorizontal` menu (Open, Edit, Change color, Pin to sidebar, Archive). Overflow button visible at rest (no hover-only affordances).
- Hover: `border-strong`, `shadow-2`, `translateY(-1px)`. Whole card is one focusable link; the overflow menu is a separate tab stop.
- Archived: header tint uses slate, an `Archive` chip "Archived", meters at 100% opacity (data is still true).
- **Create card (v1.1, softened):** same size, dashed 1px `border-line` (not `border-strong`), transparent background, centered `Plus` 20px + "New course" `callout 500 text-secondary`; hover `border-line-strong` + `bg-hover`. Always the last item. At v1.0 strength it was the heaviest element on the screen.
- Library filter row: search input (240px), sort select (Recent · Next deadline · Code · Title), "Show archived" checkbox, and the primary "New course" right-aligned **in this row, not in the window toolbar**.

### 6.3 Buttons

| Variant | Rest | Hover | Pressed | Use |
|---|---|---|---|---|
| Primary | `bg-accent`, `text-accent-fg`, no border | `accent-hover` | `accent-active` | The single main action per view |
| Secondary | `bg-surface`, 1px `border-default`, `text-primary`, `shadow-1` (light only) | `border-strong` | `bg-active` overlay | Other actions |
| Ghost | transparent, `text-secondary` | `bg-hover`, `text-primary` | `bg-active` | Toolbars, inline actions, icon buttons |
| Destructive | `bg-danger-solid`, white | darken 8% (`filter: brightness(.92)`) | brightness(.85) | **Only** inside a confirmation dialog |
| Destructive-ghost | transparent, `text-danger-fg` | `bg-danger-bg` | — | Menu items / inline "Delete" that then opens confirmation |
| Link | `text-accent-text`, underline on hover, `cursor: pointer` | underline | — | Navigation inside text |

| Size | Height | Padding x | Text | Icon | Radius |
|---|---|---|---|---|---|
| sm | 28px | 10px | 13/18 500 | 14px | `sm` |
| md (default) | 32px | 12px | 13/18 500 | 16px | `md` |
| lg | 40px | 16px | 15/24 500 | 18px | `md` |
| icon | 28 / 32 / 40 square | — | — | 16 / 16 / 18 | `md` |

- Icon + label gap 6px; icon leads, **except forward navigation** ("Continue", "Next question"), where an `ArrowRight` trails (`iconPosition="end"`). Icon-only buttons require `aria-label` and a Tooltip with the shortcut.
- **Placement (v1.1):** never a filled primary in the window toolbar (§5.1). A page's primary sits in its header row (e.g. workspace "Practice" beside the course title) or its filter row ("New course", "New assignment", "New entry").
- **Disabled with a reason:** a disabled button the user might expect to work gets a Tooltip saying why ("Select items, or there's nothing due"); otherwise hide it. Never render rows of identical dead buttons (e.g. a disabled "Start" on every round without questions).
- Loading: replace the leading icon with a 14px spinner (`Loader2`, rotating; static under reduced motion), keep the label, lock width, `aria-busy="true"`. Never change the label to "Saving..." and then "Saved!"; success is communicated by the resulting state.
- Keyboard hint: primary buttons in focused flows show the shortcut in a `kbd` (`mono 11px`, `bg-inset`, radius `xs`, 2px 4px) e.g. **Submit `⌘↵`**. Inside a primary button the kbd is a translucent white chip on the accent; when the button is disabled the kbd becomes `bg-transparent text-fg-disabled` (v1.1: it kept its fill and became illegible). Labels come from `shortcutLabel()`.

### 6.4 Inputs

- Text input / select trigger: height 32px (sm 28, lg 40), `bg-surface`, 1px `border-strong`, radius `md`, padding 0 10px, `body` text, placeholder `text-tertiary`.
- Hover: border `text-secondary` color. **Focus (v1.1):** text inputs, textareas, selects and the rich-text editor use a macOS-style halo, not the offset outline: `focus:border-[var(--focus)]` plus `outline: 3px solid var(--focus-halo); outline-offset: 0`. (Text controls always match `:focus-visible`, so the v1.0 2px-offset outline produced a heavy double ring on every click.) Buttons, cards, tabs and rows keep the 2px outline with 2px offset.
- Invalid: border `danger-solid`, message below in `caption text-danger-fg` with `OctagonAlert` 12px; `aria-invalid`, `aria-describedby`.
- Label above, `callout 500 text-primary`, 6px gap; optional "Optional" suffix in `text-tertiary`. Help text `caption text-tertiary`, 4px below.
- Textarea (answers, notes): min-height 160px, auto-grow to 480px then scroll, `body-lg` 15/24, padding 12px 14px, radius `lg` in the practice screen. Character/word count bottom-right `caption tnum text-tertiary`. Draft autosave status "Draft saved" appears only after the backend confirms persistence.
- Checkbox 16px radius `xs`, radio 16px; checked fill `accent`. Switch 28×16 for settings only.
- Search input: leading `Search` 14px icon, clear button `X` when non-empty, `⌘F` focuses it. `type="search"` gets `appearance-none`, `[&::-webkit-search-decoration]:appearance-none` and a hidden native cancel button.
- **Select (v1.1) [Mac check pending]:** keep the native `<select>` (so the dropdown is the real OS menu) but add `appearance-none` and an absolutely positioned lucide `ChevronsUpDown` 14px `text-fg-tertiary pointer-events-none right-2`. Without it WKWebView renders an Aqua popup button that ignores height, radius, padding and dark tokens.
- **Checkbox [Mac check pending]:** native with `accent-color: var(--accent)` (Safari 15.4+; an older macOS 12 WebKit shows the system checkbox, acceptable). Don't add border/radius classes to a native box — they do nothing. Use Radix Checkbox only where an exact look matters.
- **Date and time fields (v1.1):** no native `<input type="date">` / `datetime-local` (they render `yyyy-mm-dd` / `2026-11-30 02:00 PM`, mixing ISO dates with 12-hour time, and an unstyled segmented field in WebKit). Use segmented Date and Time fields (e.g. react-aria DateField/TimeField) styled with the text-control class, in the app's date format and the OS 12/24h setting, with the zone as help text ("Times in America/Toronto"). Date-only deadlines state the cutoff ("Date-only deadlines are due at end of day (23:59, America/Toronto)"). See §3.4 for display rules.
- **Text substitutions [Mac check pending]:** WKWebView applies macOS smart quotes, smart dashes, autocorrect and auto-capitalization. Set `spellcheck="false" autocorrect="off" autocapitalize="off"` (plus `data-gramm="false"`) on LaTeX fields, `<code>` marks, OAuth client-ID fields and Calculation-type answers. Keep spellcheck on for prose.
- **Time zone and appearance pickers:** the zone select shows a friendly label ("Toronto — Eastern Time (UTC−05:00)") with the IANA ID in help text; Appearance is a segmented control (Light / Dark / Match system), not a select.
- **Inline validation:** validate a known format before enabling Save (e.g. an OAuth client ID ends in `.apps.googleusercontent.com`). Copyable values (scopes, paths) get a ghost `Copy` icon button with a "Copied" Tooltip.
- **Two-option settings** (Examinable | Supporting, Date only | Date and time) use the small segmented control as a `role="radiogroup"` (§6.5), never a chip or toggle button whose label flips.

### 6.5 Tabs and segmented controls

- **Tabs** (course workspace: Overview · Chapters & Materials · Tutor · Practice · Revision · Cheat Sheets · Analytics · Settings): underline style, height 40px, items padding 0 12px, `callout 500 text-secondary`; hover `text-primary`; selected `text-primary` + 2px `accent` underline flush with a 1px `border-subtle` baseline. Underline slides between tabs at `fast` (no slide under reduced motion). Overflow: horizontal scroll with fade edges, no wrapping. Arrow keys move focus, Enter/Space activates (Radix Tabs, `activationMode="manual"`). ⌘1–⌘8 switch tabs inside a course workspace only when focus is in the workspace.
- **Segmented control** (Planner Day/Week/Month/Agenda, Analytics range, Practice mode filters, reading state Unread/Reading/Read): track `bg-inset` with 1px `border-default`, radius `md`, height 28px, 2px inner padding; selected segment `bg-surface` + `shadow-1`, radius `sm`, `callout 500 text-primary`; others `text-secondary`. Width is intrinsic (`inline-flex w-auto`), never stretched to the container. Small variant (h-6, `caption`) for in-row switches such as **Examinable | Supporting** (§6.16). As a value control it is a `role="radiogroup"` with an `aria-label` ("Role in exam scope").
- Tab lists get `-ml-3` so the first label aligns with the content edge; fade edges appear only when the strip actually overflows.

### 6.6 Badges and status chips

- **Status chip:** height 22px, radius `sm`, padding 0 8px, gap 4px, icon 12px stroke 2, text `caption` (12/16 500). Colors from `--status-*`. Always icon + label. `not_tested` has a dashed border; `mastered` is solid-filled. Compact variant (tables at < 120px column): icon only, allowed **only** where a column header names the status. v1.1: its accessible name is `<span className="sr-only">{label}</span>` inside the chip (an `aria-label` on a bare `<span>` is ignored by VoiceOver/Narrator) and its tooltip is the Tooltip component, not `title`.
- **Status levels (v1.1):** wherever a status could belong to a question or to a topic, say which: "This question: Redo · Topic: Redo". A question answered only with help shows `LifeBuoy` **"Assisted only"**, never "Not tested".
- **Work-state chips** (rounds, assignments, tasks): Not started `Circle` (solid neutral border), In progress `Hourglass`, Done `CircleCheck`, Scheduled `CalendarClock`. `Play` is reserved for the running timer and `CircleDashed` for Not tested.
- **Weights** always carry their noun: "Weight 25%" or "25% of grade". A bare `25%` next to progress reads as completion.
- **Neutral badge / count:** height 20px, radius `sm`, `bg-inset`, `caption tnum text-secondary`.
- **Course chip:** `bg-course-tint` (composited), 1px `--course-tint-border`, 6px dot + code in `var(--course)`, `caption 600`. Used for course scope on practice, planner inspector, timer attribution. When every row in a list belongs to the same course, show the course once in the header instead of on each row.
- **Provenance chips** (`caption`, neutral badge styling with icon): `Generated` (`Bot`) for AI output, `Edited` (`PenLine`), `Proposed` (dashed accent-soft border, `CircleDotDashed`), **`Demo`** (warning colors, `FlaskConical`) for mock-provider output — mandatory and not dismissible. Attempt type chips: `Independent` (`User`), `Assisted` (`LifeBuoy`, warning colors), `Retest` (`RotateCw`). v1.1: when a whole batch shares a provenance (e.g. 5 demo topic proposals), show the chip **once** in the batch header, not on every row. Provenance accumulates (`Demo` + `Edited`); it is never replaced.
- **Flag chip:** `Flag` icon + "Flagged", accent-soft colors. Independent of mastery chip; both may appear side by side.

### 6.7 Empty states

Anatomy (centered in the content region, max-width 400px, top offset ~20vh):
1. Icon tile 40×40, radius `lg`, `bg-inset`, 1px `border-subtle`, lucide icon 20px `text-tertiary`.
2. Title `title-3`, 12px below.
3. One or two sentences `body text-secondary`, 4px below: what this area does and what is needed to fill it.
4. One primary action (+ optional secondary link), 16px below.

| Screen | Icon | Title | Body | Action |
|---|---|---|---|---|
| Course library | `Library` | No courses yet | Add a course to collect its materials, practice questions and deadlines in one place. | New course · *Try the example course* (link) |
| Overview (first run) | `Sunrise` | Your day will appear here | Once you add a course and a deadline, today's plan, reviews and study time show up here. | Add a course |
| Overview hours chart (no sessions) | `Timer` | No study time logged this week | Start the timer from anywhere — sessions show up here. | Start timer |
| Materials (course) | `FileUp` | No materials in this course | Drop PDFs, slides or notes here. Files are copied into StudySpace and stay on this computer. | Import files |
| Materials (chapter selected) | `FileUp` | No materials for this chapter yet | Same body; copy must match the card's scope. | Import files |
| Practice | `MessageCircleQuestion` | No rounds yet | Practice needs a confirmed topic list. Review the suggested topics first. | Review topics |
| Revision | `Flag` | Nothing due for revision | Questions you flag, or that need another attempt, will be queued here. | — (no fake CTA) |
| Cheat sheets | `NotebookPen` | No entries yet | Use "Add to cheat sheet" on any question, or write an entry yourself. | New entry |
| Planner | `CalendarRange` | Nothing to plan yet | Add an assessment or assignment with a deadline, then generate a plan you can review before it's applied. | Add a deadline or task |
| Today's plan (Overview, suggestions waiting) | — (inline, no tile) | Nothing planned today. | — | Secondary "Review 39 suggested tasks" (opens Planner with the suggestions inspector). Said once; no separate banner on Overview. |
| Analytics | `ChartNoAxesColumn` | Not enough data yet | Charts appear after your first saved study session or graded attempt. | — |

Error state uses the same anatomy with `OctagonAlert` in `danger-fg`, the error message from the IPC `{code,message}` in plain language, a `Retry` secondary button when `retryable`, and a "Copy details" ghost button exposing the `correlationId`.

**Error copy is mapped from the IPC code (v1.1), never generic:** `auth_required` → "Sign in to ChatGPT to …" + Connect / Reconnect; `offline` → "Couldn't reach … Check your connection."; `quota_exhausted` → "… asked StudySpace to slow down — retrying at 11:45 p.m."; `provider_error` → "… had a problem — retrying automatically"; `cancelled` → "Cancelled. Nothing was changed." Every failure that touches user work states what was kept ("No grade was recorded; your answer is saved."). Advice must be true in the current mode (no "Connect ChatGPT" for a demo-mode failure that has nothing to do with sign-in). Copy is US English throughout ("Practice", "color"; not "Practise").

### 6.8 Toasts

- Position: bottom-right of the **content column**, 16px from its edges, never over a right pane: the Toaster viewport uses `bottom: 16px; right: calc(var(--inspector-w, 0px) + 16px)` (the viewer pane sets the same variable to its width). Width 360px, stack max 3 (newer on top), `bg-raised`, 1px `border-default`, `shadow-3`, radius `md`, padding 12px 14px.
- **Errors about the object an inspector is showing go inside that inspector, not in a toast** (v1.1). Example: a rejected planner drag snaps the block back and shows an inline danger note at the top of the inspector: "Couldn't move this block: that time overlaps another 'Problem set 4' block (Wed 11:10 a.m.–1:10 p.m.). Nothing changed."
- Content: 16px semantic icon + `callout` message (one line, ≤ 60 chars) + optional single action (ghost sm, e.g. **Undo**) + close `X`.
- Duration: 4s for success/info; **errors and anything with Undo persist until dismissed or 10s**, pausing on hover/focus. `role="status"` (info/success) or `role="alert"` (error).
- Use toasts only to confirm completed background actions ("Session saved · 1 h 52 min", "Added to cheat sheet" + **View**, "Plan applied" + **Undo**). Never for warnings that require a decision (use an inline banner), never for validation errors (inline), never before the backend confirms the commit, and never when the result already appears in place (e.g. no "5 topics suggested" toast when the proposals render right there).
- Inline **banner** (the toast's sibling for persistent conditions): full content width, radius `md`, semantic bg/border, icon + title + description + actions; used for plan shortfall, stale calendar, calendar sign-in expired, uncertain timer gap, AI usage limit. One condition = one banner = one retry action; the row it describes shows only the last-known state beneath it (no duplicated message or second retry button).

### 6.9 Dialogs (sparingly)

Allowed only for: destructive confirmation (with dependent-record preview), timer gap resolution on launch, unsaved-change discard, OAuth hand-off explanation. Everything else is a popover, an inline panel, or a right-side inspector panel (400px, `bg-surface`, 1px left `border-default`, no scrim) — e.g., replan preview, block details, session edit.

- Width 480px (md) / 640px (lg); radius `xl`; `bg-raised`; `shadow-4`; scrim `bg-overlay`; padding 24px; title `title-2`; body `body text-secondary`; footer buttons right-aligned, 8px gap, Cancel (secondary) left of the action; destructive action uses the Destructive variant and names the object ("Delete 'FIN 301' permanently").
- Opens with opacity + scale 0.98→1 at `slow`/enter; focus moves to the first meaningful control (Cancel for destructive dialogs); Esc closes; focus returns to the invoking element.
- **Choice-dependent action (v1.1):** when a dialog offers options (radio cards), the action button reflects the selected option. Disconnect Google Calendar: "Keep cached events" → primary "Disconnect" (reversible); "Delete cached events" → Destructive "Disconnect and delete". Add one honest consequence line ("Your current plan isn't changed. The next plan will no longer avoid these busy times.").
- **Completion dialogs that require a follow-up step** (e.g. Backup restored → Reload) have no close X and no Esc; the only exit performs the step, and the copy describes the state truthfully ("Restore complete. Reload to open the restored data.").
- **Never put a rich editor in a Popover or Dialog.** Popovers dismiss on outside click/Esc and lose edits. Editors are inline (§6.17). If a floating editor is unavoidable, block outside-click and Esc dismissal while dirty.

### 6.10 Practice question screen

Focused mode: when a round is active, the sidebar auto-collapses (restorable; remembers the user's choice), the content uses the 680px column.

Structure, top to bottom:
1. **Scope bar** (sticky under the toolbar, 44px, `bg-window`, 1px `border-subtle` bottom): course chip + `Ch 12 · Round 3 — Lists & rules` (`callout text-secondary`) + source-policy chip (`ShieldCheck` "Strict sources" / `Layers` "Exam scope" / `Globe` "General — outside knowledge labeled"). Right side: round progress text `Question 4 of 12` (`caption tnum`) and a segmented progress strip (12 segments, 4px tall, 2px gaps; answered segments `text-secondary` fill, current segment `accent`, unanswered `meter-track`), then `Pause round` (ghost, `Pause`) and `Exit` (ghost, `X`). Below the strip in `caption text-tertiary`: `Attempted 3 · Independent 3`.
2. **Question card**: `bg-surface`, 1px `border-default`, radius `lg`, padding 28px 32px.
   - Meta row (`caption text-tertiary`): type chip (`Written answer` / `Multiple choice` / `Case` / `Calculation`), `4 pts`, source label `FileText Lecture 12 slides · p. 14` (reveals no answer), topic name. Right: `Lightbulb` ghost sm "Hint" with tooltip "Using a hint makes this attempt assisted".
   - **Hint confirmation (v1.1):** the first click does not reveal; it expands an inline row under the meta line: "Show a hint? This attempt will count as assisted." — **Show hint** / Cancel, plus "Don't ask again this round". The revealed hint sits in a `bg-inset` block with `Lightbulb` and is followed by the warning line "This attempt will count as assisted." Hints never contain the answer.
   - Prompt: `question` style (serif 20/30, **weight 400** — headings inside the card must not inherit 600), `text-primary`, max 68ch. KaTeX inline math inherits size. Don't repeat the source label inside the prompt text.
   - MCQ options: full-width rows 48px min, radius `md`, 1px `border-default`, `body-lg`, leading letter key (`A`–`E`, `mono caption` in a 22px `bg-inset` square) — keyboard 1–5/A–E selects; selected: `accent-soft` bg, `accent` border, `CircleDot` icon. Before submission there is no correct/incorrect coloring.
   - Written answer: textarea per 6.4 (radius `lg`, `bg-surface`, `border-strong`), placeholder "Write your answer in your own words…".
3. **Action bar** (a slot pinned to the bottom of the content area, outside the scroll container, 64px, `bg-window` at 90% + backdrop blur, 1px `border-subtle` top), split in two groups:
   - Left — **always visible, in every state** (presenting, draft, evaluating, evaluated, follow-up, history): secondary sm buttons with labels, never icon-only:
     - `Flag` **Mark for revision** (toggle; pressed state = accent-soft bg, `Flag` filled, label "Marked for revision", `aria-pressed`). Shortcut ⌘⇧R.
     - `NotebookPen` **Add to cheat sheet** (before feedback: the small choice popover in item 4; after feedback: the inline preview of §6.17; after saving the label becomes "In cheat sheet" with `Check`, and clicking it opens the entry). Shortcut ⌘⇧C.
   - Right — state-dependent: `Skip` (ghost), `I don't know` (ghost; confirms that it records a zero), **Submit `⌘↵`** (primary, disabled until a non-empty answer/selection). After evaluation: `Answer follow-up` (secondary) / **Next question `⌘↵`** (primary).
4. **Add to cheat sheet before feedback** — popover (320px, `shadow-3`): two radio options: (a) "Save the question only — the answer will be added after you submit" (default), (b) "Reveal the answer and save it now" with a `TriangleAlert` warning line in `warning-fg`: "This attempt will count as assisted." Then **Save** primary sm. A cheat-entry preview (editable, `reading` serif) appears before saving any AI-generated text.
5. **Evaluating** state: answer becomes read-only (`bg-inset`), a calm inline status row "Grading against 4 rubric points…" with a static `Loader2` (no spinner under reduced motion) and `Cancel` ghost.
6. **Grading failed (v1.1):** inline danger banner with code-specific copy (§6.7) and "No grade was recorded; your answer is saved."; never shows a zero.
   - **If the attempt is durable** (`pendingAttempt` exists): the answer stays **read-only** (`bg-inset`, `aria-readonly`), Submit / I don't know / Skip are hidden, and **Retry `⌘↵`** becomes the primary in the action bar (same request ID, grades the stored answer). A ghost "Edit and resubmit" explicitly abandons the failed request ("Your saved answer will be replaced") and creates a new one. The text on screen must always be the text that gets graded.
   - **If no attempt was created** (submit itself failed): the answer stays editable and Submit stays.

Interaction rules: one question at a time; no answer, correct choice or rubric content in the DOM before submission (not merely hidden with CSS). Draft persists; on resume the cursor returns to the exact question with draft restored and a quiet `info` line "Resumed where you left off".

### 6.11 Feedback panel (after evaluation)

Renders below the read-only answer inside the same column; the page scrolls to its top (instant under reduced motion) and focus moves to the score heading.

```
+--------------------------------------------------------------+
| 3 / 5 pts  [User Independent · first]                         |  stat (tnum, items-baseline) + attempt chip
| This question: (Redo) · Topic WACC: (Redo)                     |  status levels named (v1.1)
| Grader confidence: low — consider disputing  (info, only if low)
|--------------------------------------------------------------|
| Rubric                                                        |  title-3
| [CircleCheck] Defines WACC as blended cost of capital   2 / 2 |
|      "...the average cost of debt and equity..."  (inset quote, from YOUR answer)
|      Correct and complete.                                    |
| [CircleMinus] Mentions tax shield on debt               1 / 2 |
|      "...debt is cheaper..."                                  |
|      You said debt is cheaper but not why (interest is tax-deductible).
| [CircleX]     Weights at market value                   0 / 1 |
|      Not mentioned.                                           |
|--------------------------------------------------------------|
| Correct answer                (serif reading text)            |
| In simple terms               (body-lg)                       |
| Example                       (body-lg, inset)                |
| Sources: [FileText Lecture 12 slides p.14] [FileText Ch.12 p.388]
|--------------------------------------------------------------|
| Suggested next: one follow-up on market-value weights         |
| [Answer follow-up]  [Skip]                    [Dispute grade] |
+--------------------------------------------------------------+
```

- Container: `bg-surface`, 1px `border-default`, radius `lg`, padding 24px 28px, sections separated by 1px `border-subtle` with 20px vertical spacing.
- Score: `stat` 28/32 tnum, "pts" in `title-3 text-secondary`. The score is computed by the backend from awarded points — the UI never recomputes or rounds differently.
- Attempt-type chip (`Independent · first`, `Independent · retest`, `Assisted`, `Immediate correction`) beside the score; "/ 5 pts" sits on the stat's baseline.
- **Status levels (v1.1):** a caption row names each level: "This question: [Redo] · Topic 'WACC — definition and components': [Redo]", using the topic's resulting status from the backend. For an **assisted** attempt show no mastery chip — show the Assisted chip and the note "Assisted attempts don't change mastery. Topic stays Redo." Never show "Not tested" to someone who just answered.
- Rubric row: 20px icon — `CircleCheck` (`success-fg`) **Awarded**, `CircleMinus` (`warning-fg`) **Partial**, `CircleX` (`danger-fg`) **Missing** — with the word visually hidden or shown in `caption` for screen readers and color-blind users (render the word in `caption text-tertiary` after the points: `2 / 2 · Awarded`). Expected element `body 500`; points right-aligned `callout tnum`; evidence quote from the user's answer in an inset block (`bg-inset`, 2px left border `border-strong`, `body text-secondary`, italic not allowed — use quotes); explanation `body text-secondary`.
- Missing elements: bulleted `body` list if the model returned any outside the rubric rows.
- Correct answer in `reading` serif; "In simple terms" and "Example" honor user preferences (no tables, examples beneath definitions). **Omit a section the provider didn't return** — never fill it with meta text ("Demo question generated from…" is not an explanation). Demo provenance appears once, under the score line ("Demo grading compares key words with the rubric; it is not a real assessment."), not repeated on every rubric row; meta rubric items ("Uses the course's own terms") are excluded from the correct-answer text.
- Source chips: neutral badge with `FileText` + label; click opens the source pane at that page; unresolvable source shows `FileX` + "Source unavailable" (never hidden).
- Dispute grade: ghost button opens an inline form (reason textarea + corrected points per rubric row) — appends an override record; the panel then shows "Grade corrected by you · 4 / 5" with the original visible on expand.

### 6.12 Timer

**Big display** (Timer/History page header, and "focus" view):
- Digits `timer` token (72px, weight 300, tnum, -0.03em). Format `H:MM:SS` (`0:42:18`, `1:07:42`); seconds rendered at 60% opacity of the same color. Running: `text-primary`. Paused: `text-secondary` + `warning` chip "Paused" with `Pause` icon. Stopped-pending-save: digits frozen + inline save form.
- Above digits: session title (`title-2`, editable inline) and attribution chips (course chip, chapter, activity type chip). Switching course elsewhere never changes these — attribution changes only here.
- Below: controls row, lg buttons: **Pause** (primary) / **Resume** (primary), **Stop** (secondary, `Square`), overflow (Discard → confirmation, Edit start time). Start state: **Start** (primary, `Play`) with optional title/course pre-fill fields above.
- Status line under digits, `caption text-tertiary`: `Started 11:30 · paused 15 min`. Repaint at most every 1s from backend timestamps.
- **Uncertain gap** (after sleep/crash): warning banner above the timer, "StudySpace wasn't running between 13:02 and 14:47 — include this time?" with **Exclude** (default, secondary) / Include / Edit…. Persistent until answered. While undecided, the pill shows a 12px `TriangleAlert` in `warning-fg` (aria-label "Timer needs review") and the same banner appears on Overview. The history row carries an "Uncertain time" chip; after Include/Edit the row shows "Edited" with a Tooltip saying what changed ("Included 2 h of uncertain time · 10:35 p.m.").
- Primary actions in the timer card are all `lg` (Start, Pause, Resume, Save session). The stopped state shows "Stopped — review and save. Pauses are not counted.", the save form, a destructive-ghost "Discard…" left and **Save session** right.

**Compact pill** (toolbar, every route):
- Height 28px, radius `pill`, `bg-raised`, 1px `border-default`, `shadow-1`, padding 0 4px 0 10px, gap 8px.
- Idle: bordered pill (`border-line bg-raised`, same footprint as running so nothing shifts) with `Timer` 14px + "Start timer" `callout 500 text-secondary`; click opens the Timer or the start popover — no auto-start. Unsaved (stopped, pending save): `Square` icon + digits + "Unsaved" in `warning-fg`.
- Running: 8px filled dot in `var(--course)` of the attributed course (or `text-secondary` if uncategorized) + elapsed `H:MM:SS` `callout 500 tnum text-primary` + course code `caption text-tertiary` (hidden below 1100px window width) + 22px icon button `Pause` inside the pill (always visible).
- Paused: `Pause` icon 12px in `warning-fg` replaces the dot, digits `text-secondary`, inner button becomes `Play`.
- Click (outside the inner button) opens a popover (320px): title, attribution, start time, Pause/Resume, Stop, "Open Timer". `aria-label="Timer running, 1 hour 7 minutes, Corporate Finance"`; live updates are **not** announced every second (use `aria-live="off"`; announce only state changes).
- Width is fixed per state via tabular numerals so the toolbar never jitters.

**History list** (below big display): grouped by local day; day header `callout 600` + day total `tnum` right; rows 40px: time range `tnum` (`whitespace-nowrap`, `formatRange`), title (`min-w-[10rem]`, never truncated to a letter), course chip, activity, duration right-aligned `tnum`; edited sessions show `PenLine` "Edited". Below ~560px container width (inspector open) chips move to a second line and Activity hides. Active sessions show a chip in the duration column — **Running** (`Play`, accent-soft), **Paused** (`Pause`, warning), **Unsaved** (`CircleAlert`, warning) — never lower-case link-blue words. Split sessions show segments as indented sub-rows; **if the segments don't sum to the net duration, a final sub-row "↳ Unallocated · 15 min" (`text-fg-tertiary`) makes the total add up** (same in the edit panel, where segments replace the single Chapter field as a read-only "Split" list with "Edit split"). Durations under a minute read `< 1 min`.

**Manual entry and edit panels:** default a manual range that cannot overlap the running session (End = min(now, active session start), Start = End − 60 min); run the overlap check live (debounced) so the overlap notice appears before submit. Remembered attribution is labelled "(last used)"; otherwise default to "Other" — never silently pre-attribute.

**Menu-bar extra (macOS) / tray (Windows) — [Mac check pending]:**
- Monochrome **template** image (`icon_as_template(true)`); a second template image (stopwatch with pause bars) when paused. Never an emoji such as "⏸" in the title — it can render in color.
- Title shows elapsed **`H:MM`**, updated at minute boundaries by a **Rust-side** ticker (webview timers are throttled when the window is hidden). The menu-bar font has proportional digits, so a 1 Hz `H:MM:SS` title would jitter neighbouring items; seconds are an opt-in setting ("Show seconds in menu bar").
- Menu: a disabled status line first ("Running · 1:05 · FIN 301 — Ch 12"), then only the applicable actions (Start, or Pause/Resume and Stop…), separator, Open StudySpace, Quit StudySpace ⌘Q. Start from the menu starts Uncategorized unless the status line shows the attribution it will use.
- Windows tray has no title: elapsed time and state go in the tooltip.
- Close/quit semantics: §5.2.

### 6.13 Planner calendar blocks

Week view: 7 day columns, hour rows 48px (comfortable) / 40px (compact), hour gutter in locale hours (`8 a.m.` / `08:00`), gridlines `--planner-gridline`, off-hours (outside availability windows) `--planner-offhours`, sleep hours collapsed into a 24px band labeled "Sleep 23:30–07:00" (expandable). Current time: 1px `--planner-now` line with a "Now" label pill in the hour gutter. Today's header: accent dot + accent text ("• Tue 1"), never wrapping. Blocks have radius `sm` (`xs` if < 30 min), 2px gap from column edges, text `caption`; < 30 min blocks show title only.

**Block content (v1.1):** each day column is a `@container`. Course code on its own line (`text-micro font-semibold text-course`), hidden below 110px column width (the 3px bar and tint carry identity; full text in Tooltip and aria-label). Title wraps with `line-clamp` = floor((height − 8) / 16) lines — never truncated to one line while the block has room. Time line directly under the title (no `justify-between`) only when the block is ≥ 56px, compact `formatRange` (`9–11`, `11:10–1:10`). While an inspector is open, days with no study window and no items collapse to 40px columns.

**Deadline strip:** a sticky strip under the day-header row holds one chip per deadline (icon, course code, title, time or "end of day"), so late-evening deadlines are visible without scrolling. The in-grid line is drawn only when the time falls inside the visible hours. Assessments use `Flag` + `danger` colors, assignments `ClipboardList` + `warning` colors; the type is also in the aria-label (never color alone). Month view uses the same icons.

**Selection vs focus:** a selected block gets `border-accent` + `shadow-2`; the 2px outline is reserved for `:focus-visible`. During drag, the grid sets `user-select: none` and chips `-webkit-user-drag: none` **[Mac check pending]**. Shortcuts: ⌘← / ⌘→ previous/next period, ⌘T today; ⌥ + arrows moves a focused block, ⌥⇧ + arrows resizes (labels via `shortcutLabel`).

| Block type | Fill | Border / edge | Icon + label | Text | Interaction |
|---|---|---|---|---|---|
| **Study (planned)** | `bg-course-tint` | 3px left bar `var(--course)`, 1px `--course-tint-border` | course code + task title, time `tnum` | `text-primary` / secondary | Drag/resize, context menu |
| **Locked** | as Study | **1.5px solid `var(--course)`** all sides | `Lock` 12px top-right + "Locked" in tooltip/aria | as Study | Not draggable by scheduler; user can unlock |
| **Completed** | `bg-inset` | 1px `border-default`, 3px left bar `var(--course)` at 50% | `CircleCheck` 12px `success-fg` + "Done" | `text-secondary` | Read-only; links to logged session |
| **In progress** | as Study | 3px left bar + 1px `accent` outline | `Play` 12px + "Now" (the one place `Play` appears outside the timer: it *is* the timer) | `text-primary` | Opens timer |
| **Conflict** | `danger-bg` with 45° stripes (`repeating-linear-gradient` of `danger-border` 1px every 6px) | 1.5px `danger-solid` | `TriangleAlert` 12px + "Conflict" | `text-primary` | Click opens inspector explaining what overlaps and options; never auto-moved |
| **External busy** (Google) | `--block-busy-bg` with 45° `--block-busy-stripe` | none | `CalendarDays` 12px + event title, or "Busy" if privacy mode | `text-secondary` | Not draggable, not editable; tooltip shows calendar name |
| **Proposed** (replan preview, v1.1) | `bg-surface` | 1.5px **dashed `var(--course)`** (course identity stays visible) | `CircleDotDashed` in `text-course` + title; the word "Proposed" only in aria-label | `text-primary` | Shown only in preview. Unchanged committed blocks render at `opacity-60` during preview |
| **Moved-from ghost** | transparent | 1px dashed `border-default` | `MoveRight` 12px + title, **no strikethrough**; aria "Moved to Thu 3 Dec 9:00 a.m." | `text-tertiary` | Hover/selecting its proposed block outlines the ghost (`outline-dashed outline-accent`) |
| **Removed ghost** | transparent | 1px dashed `border-default` | `Minus` 12px + title with `line-through`; aria "Removed" | `text-tertiary` | Strikethrough means removal only |
| **Skipped / missed** | transparent | 1px dashed `border-default` | `SkipForward` + "Skipped" | `text-tertiary` with no strikethrough | Carry-forward prompt at end of day |
| **Deadline marker** | — | 2px horizontal line `danger-solid` (assessment) / `warning-solid` (assignment) across the day column, 2px `bg-surface` padding above/below | `Flag` (assessment) / `ClipboardList` (assignment) + "Midterm 09:00" pill; also in the deadline strip | `caption 600` | Click opens assessment |

Every block's accessible name includes type, title, course and time ("Locked study block, Chapter 12 Round 3, FIN 301, Tuesday 14:00 to 15:30"). Busy events that open details are `role="button"` with `tabIndex={0}`; otherwise they are not clickable. Feasibility: a warning banner above the calendar reports shortfall in hours with the affected deadlines ("8 h short before Midterm on Thu 12 Dec") and links to the unscheduled list; never hide unscheduled work.

**Replan preview (v1.1):** a sticky info strip above the grid — "Previewing a new plan · 16 added · 0 moved · 0 removed — nothing changes until you apply" — plus the diff list in the inspector with **Apply changes** / Discard. Group the diff by day ("Wed 2 Dec · 8 blocks · 6 h"); show a reason only when it differs from the group default; clicking a diff row navigates the grid to that week and selects the block. The empty-plan banner and the toolbar use the same verb ("Generate plan"); the banner hides while the suggestions or preview inspector is open.

**Calendar staleness:** "Calendar last synced Tue 1 Dec 8:30 p.m. — busy times may be out of date" with **Sync now** (or **Reconnect** when sign-in expired); one verb, "Sync now", everywhere.

### 6.14 Source viewer (v1.1)

One global viewer, opened by tutor citations, feedback source chips, materials rows and topic evidence. It is an **inline right pane**, not an overlay: mounted in `AppShell` as a flex sibling of `<main>` (`relative flex h-full shrink-0 flex-col border-l border-line bg-surface`, no shadow, width `var(--viewer-w)` default 520px, resizable 420–720px with the sidebar's separator pattern, persisted). The content column reflows, so the answer and the cited page are readable side by side — the whole point of the viewer. One-right-pane rule and auto-collapse of the sidebar: §5.1.

- Header: `FileText` + document name (`title-3`), close `X`; second row: previous/next page, "Page i (1 of 5)" (display label first, index in parentheses; `aria-live="polite"` on change), zoom (Fit width default, Actual size, ⌘+ / ⌘− / ⌘0), "Extracted text" toggle (`aria-pressed`), "Open in default app" ghost icon.
- **Cited passage strip** under the header when opened from a citation: "Cited passage · S2", the quoted text in `prose-reading text-fg-secondary`, and "Highlighted on page". The chunk's text range is highlighted in the PDF.js text layer with `bg-accent-soft` and a 2px accent outline on its first line. If the range can't be located (poor extraction), an info note says so — never silently show the page as if it matched.
- Page canvas stays white in dark mode (never inverted), on a `bg-inset` surround. Render at `devicePixelRatio` and re-render when it changes (window moved between Retina and 1x displays) **[Mac check pending]**. Trackpad pinch (`gesturechange`) maps to viewer zoom; ⌘F searches the extracted text **[Mac check pending]**.
- Esc closes; focus returns to the citation or chip that opened it.

### 6.15 Tutor thread and citations (v1.1)

- **No bubbles, both sides left-aligned** (a study log, not a chat app).
- **User turn:** a quiet block `rounded-lg bg-inset px-4 py-3`, text `body-lg font-medium`, label row "You · 11:36 p.m." (`caption text-fg-tertiary`, `User` icon). `mt-8` before each user turn.
- **Tutor turn:** borderless `prose-reading` serif, label row "Tutor · 11:36 p.m." + provenance chip (`Demo`), `mt-4` after its question so question + answer read as one unit.
- **Inline citations** `[S1]` are real `<button>`s (rendered as React nodes from a citation token, not spans inside `dangerouslySetInnerHTML`): `rounded-xs bg-inset px-1 font-sans text-caption text-fg-secondary`, aria-label "Source 1: finance lecture 05, page ii", click opens the viewer at the passage. Hover/focus on `[S1]` highlights the S1 source chip and vice versa (`ring-1 ring-accent`).
- Source chips row under the answer; "No course sources were cited in this answer." info note when there are none.
- Header: course chip, source-policy chip (Tooltip: "Answers use only enabled course materials; anything else is refused" + link to course settings), scope (a select for a new conversation, static text once started), `Demo tutor` chip, "What will be sent". The header gets `bg-surface` and a scroll-linked bottom border so content never shows cut off beneath it.
- Composer: textarea + Send with `⌘↵` (newline on ↵).
- **Add to cheat sheet from an answer:** opens the inline preview directly (§6.17); no interstitial popover. The tip lives in the preview header: "Saving the whole answer. Select text first to save part of it."

### 6.16 Materials list (v1.1)

Row anatomy (each row `py-3`, divided by `border-subtle`):
1. `FileText` + name (`body font-medium`) · status chip pushed right (`Ready` `CircleCheck` neutral, `Scan — needs text` warning, `Extracting 3/12 pages` with determinate progress, `Failed` danger) · overflow menu.
2. Meta, single line, truncated: `PDF · 5 pages · 2 KB · NPV and other rules`.
3. Controls row: Category select (sm) · **Role** small segmented control `[Examinable | Supporting]` (`role="radiogroup"`, `aria-label="Role in exam scope"`, Tooltip "Examinable: defines what questions can test · Supporting: may explain, never sets exam scope") · "Chapters" ghost button.

- New imports default to **Supporting** unless the category is "Exam slides" or "Past exam"; a one-time info note explains "Mark files as Examinable to let them set exam scope." (An import sheet that asks for Category and Role is an acceptable alternative.) Making a file examinable is never a silent default.
- Scan detection callout (warning, inside the row): what happened in numbers ("3 of 3 pages have no readable text, so they aren't used for answers or questions") + **Add text**. Only real links are accent-colored.
- Drop target: the Materials card is hit-tested against Tauri `onDragDropEvent` positions (HTML5 drop doesn't fire with `dragDropEnabled`); while over it: `border-2 border-dashed border-accent bg-accent-soft` and "Drop to import into NPV and other rules".
- **Topic proposals** sit in one dashed accent-soft section above confirmed topics: header "5 proposed · [Demo] — review before they count", **Reject all** / **Confirm all 5**; rows with `Check` / `X` icon buttons that have Tooltips ("Confirm topic" / "Reject topic") as well as aria-labels; "1 source" with a real plural, opening the viewer.

### 6.17 Cheat sheets (v1.1)

- **Width:** list and editor in the reading tier (720px, centered); filter row may span wide.
- **Entry card:** title `title-3`, category + provenance chips (`Definition`, `Generated`, `Demo`, `Edited`, `Proposed`), body `prose-reading`, footer with topic + mastery chip. Pin is an icon toggle visible at rest (`Pin` outline / filled), `aria-pressed`, Tooltip "Pin to top" / "Unpin". Focus outline only on `:focus-visible`.
- **Inline editing in place:** editing an existing entry opens the editor in that entry's position; a new entry opens at the top. Toolbar (B, I, H3, lists, quote, code, link, Σ formula, undo/redo) — every button has a Tooltip with its shortcut via `shortcutLabel` (Bold ⌘B, Italic ⌘I, Bulleted ⌘⇧8, Numbered ⌘⇧7, Link ⌘K, Undo ⌘Z, Redo ⌘⇧Z) and `aria-pressed` for marks; toolbar `border-b border-line-subtle`. ⌘↵ / ⌘S save. Esc cancels only when clean; when dirty, an inline "Discard changes? [Discard] [Keep editing]" row (no dialog); the same guard on route/view/course change. One editor at a time. ⌘Z inside the editor stays with the editor (stop propagation; never triggers planner undo).
- **Inline preview from tutor/feedback:** the preview is the same EntryEditor card rendered **inline under the source answer**, replacing its "Add to cheat sheet" button while open — never a Popover containing an editor.
- **Proposal titles** are cut at a word boundary, ≤ 60 characters, with "…", and never end in ":"; prefer a provider-supplied short title.
- **Duplicates:** inline banner "A matching entry already exists" with **Show existing** (disclosure showing the existing entry), Cancel / Keep both / **Merge**. Merge opens the merged result in the editor for review (added parts `bg-accent-soft`) before anything is saved — never a silent overwrite of an edited entry.
- **Question placeholder** (saved before feedback): title = the question; the blockquote repeats the question only if the title was renamed; chip `Hourglass` "Answer after you submit"; optional `caption` link "Open question in Practice →". No italic filler sentence.
- **Reorder:** only within a single sheet with no search/filter; elsewhere "Move up/down" stay in the menu, disabled, with Tooltip "Choose a single sheet and clear search to reorder". ⌥⌘↑/↓ on a focused card; a `GripVertical` handle on the focused card only.
- **Exam review view** is genuinely compact: `columns-2 gap-4` at ≥ 1024px content width, `break-inside-avoid`, card padding 12px 16px, body 15/24, no chips or footers; print-friendly.
- **Formulas:** offer "Inline formula" and "Display formula" (`\dfrac`/block); the helper wraps multi-letter names (`WACC`) in `\text{}`.
- Zero-count course pills are dimmed (`text-fg-tertiary`) but stay clickable.

### 6.18 Connections (v1.1)

- Settings › Connections is one section with **rows divided by `border-t border-line-subtle`** — no bordered cards inside it (§4.4).
- **ChatGPT row copy** must not promise eligibility: "If your ChatGPT plan is eligible, StudySpace can use it for the tutor, topic suggestions, question generation and grading, with no API key or separate billing. Eligibility is checked after you sign in." Button label and asset follow OpenAI's Sign in with ChatGPT guidelines, unmodified. Never circular copy ("Available in Settings › Connections" on that page).
- **Google Calendar, not configured:** explanation + inline client-ID setup (not a sheet: users switch to the browser for minutes and a sheet loses input). `console.cloud.google.com` is a real link opening the system browser (`ExternalLink` 12px); scopes have Copy buttons; client ID validated inline; after saving it collapses to "OAuth client 1234… · Change".
- **Connected account row:** email (`body font-medium`) with the status line beneath ("✓ Synced just now · 11:28 p.m."); right side a ghost sm **Refresh** (`RefreshCw`) and an overflow `MoreHorizontal` with Change OAuth client…, Setup steps, separator, **Disconnect…** (destructive-ghost). Below: "Busy times from today to 8 Feb · 37 events from 1 calendar" (`caption text-fg-tertiary`).
- **Calendars list:** one row per calendar — checkbox, name, optional "Primary" badge, a one-line policy summary on the right ("Tentative = busy · All-day ignored · Titles kept") and a `ChevronRight` disclosure (`aria-expanded`). Expanded: the three switches in an inset panel indented under the name. Collapsed by default; auto-expands the first time a calendar is enabled. Calendars that fail or lack permission show an inline caption instead of vanishing.
- **States:** offline (one banner, "Try again"); **sign-in expired** (warning banner, `KeyRound`, "Google sign-in expired — reconnect to keep busy times up to date", body "Google ends sign-ins after 7 days while your OAuth app is in Testing mode.", primary **Reconnect**); rate-limited and provider errors with their own copy (§6.7). While OAuth is pending: "Waiting for your browser…" with Cancel.

### 6.19 Backup and restore (v1.1)

- "Where your data lives": path in mono (`font-normal`, `break-all`) with **Copy** and **Show in Finder / Show in Explorer**, plus the honest encryption note (FileVault / BitLocker).
- **Back up now** opens the native save dialog (dialog plugin; NSSavePanel on macOS **[Mac check pending]**), default `Documents/StudySpace Backups/StudySpace-2026-12-01.ssbackup`, remembering the last folder. A backup written inside the data folder is not a backup. After saving: "Last backup Tue 1 Dec 11:46 p.m. · StudySpace-2026-12-01.ssbackup" + Show in Finder/Explorer; toast "Backup saved · 668 KB" (no "0 files"). `.ssbackup` is a registered extension so Finder shows the app icon.
- **Restore** uses the native open panel (and accepts a file dropped on the card). The confirmation dialog shows a Contents table (In backup / Now) and flags loss: rows where Now > In backup get a `−2` suffix in `text-warning-fg` with `TriangleAlert` and a summary line ("You'll lose 2 cheat-sheet entries added since this backup."); uncounted values read "not counted", not "—". Destructive button names the action ("Replace current data with this backup"); a pre-restore copy is always saved first.
- **Restore complete** dialog: no X, no Esc; "Restore complete. Reload to open the restored data."; "Previous data saved · Show in Finder/Explorer" instead of a long path; single button **Reload StudySpace**.

### 6.20 Chapter rail (v1.1)

Replaces the v1.0 single status chip per chapter, which reported the *worst* topic (and mapped "some mastered, some untested" to `mastered_revisit`, a level the chapter hadn't reached).

- Row: number (`tnum text-fg-tertiary`) · name (truncate) · **mini distribution bar** (48×6px, radius pill, 1px gaps, segments in the `-solid` status colors in the order relearn, redo, revisit, mastered, not-tested hatched) · caption `2/5 tested` (`tnum text-fg-tertiary`). `role="img"`, aria-label "5 topics: 1 relearn, 1 redo, 3 not tested". No confirmed topics → `No topics`.
- Backend returns per-status counts per chapter, not a single summary string. If a single chip is ever needed, it reads "Weakest: Redo", and "Mastered" only when every confirmed in-scope topic is mastered.
- Reorder arrows appear only on the selected row and on `:focus-within`; ⌥⌘↑/↓, "Move up/down" in the row's context/overflow menu, and a `GripVertical` drag handle on the selected row.
- The reading-state segmented control sits beside the chapter title; its explanation ("Reading progress is tracked separately from mastery.") goes under the title in `caption`, not on the same row.

### 6.21 Overview and analytics rules (v1.1)

- **Today's plan:** Start (secondary, `Play`) only on the **current** block — or the next upcoming one when none is current; if the timer is already running on it, "Running". Past rows show Done (`CircleCheck`) or Missed (`SkipForward`, tertiary); other rows are links to the block in the Planner (overflow: "Start timer now"). Titles wrap to 2 lines; course shown as dot + code. Header shows "6 h planned · 0 min done" once a plan exists.
- **Suggestions:** announced once per screen. Overview: no banner — the Today's plan empty state carries "Review N suggested tasks". Planner: banner, hidden while the suggestions inspector is open.
- **Suggested-tasks inspector:** one dashed container per assessment; chapter sub-headers with a tri-state checkbox and totals ("Ch 2 Time value of money · 2 tasks · 1 h 20 min"); rows read-only by default (checkbox · title text · minutes `tnum` · meta caption in tertiary), edited inline via title click or `Pencil`; optional filter chips by activity. Sticky footer states feasibility against capacity: "29 h 40 min of about 54 h available before Midterm (Fri 11 Dec)", or a warning ("≈ 8 h short") — before anything is added.
- **Card grid** uses `items-start`; cards never stretch to a neighbour's height with empty space.
- **Charts:** y-domain max = max(1 h, ceil(max value + 0.5 h)); planned shown as dashed outline bars once plans exist; a legend under every multi-series chart (course swatches, Uncategorized hatch, "Planned" dashed swatch, "Logged" filled swatch) plus a Tooltip per bar; stacked segments separated by a 1px `--bg-surface` stroke; dark-mode bars at `fillOpacity 0.85`. Uncategorized is the same hatch pattern in every chart.
- **Learning tiles name their scope:** period-scoped tiles say so ("Questions · this week", "First independent accuracy · this week"); standing measures say "to date" ("Topic coverage · to date"). If any statuses came from manual or prior-progress entry, the caption says so ("36 of 88 assessed · 30 set manually"). Fixtures never create mastery without attempts unless labelled manual.
- **Revision backlog buckets are mutually exclusive and sum to the total:** Overdue (more than 1 day) · Due today · Next 7 days · Later · No due date, with **Open** as a `font-medium` total row under `border-t`. Review effort is "about 60 min (10 min per item — an estimate, not a plan)".
- **Revision table:** headers "First indep." / "Latest indep." with Tooltip "Independent attempts only; assisted attempts are excluded"; N/A cells Tooltip "No independent attempt yet"; item titles sans `body font-medium line-clamp-2` (serif is for the practice prompt only) with chips inline after the meta line; sparkline `role="img"` with aria-label "Independent scores: 75%, then 0%" and visible points; "No due date" rather than "Any time"; summary counts must match the rows.
- **Practice tab:** "What will be sent" once per page (next to the demo banner), not per row. Rows without questions show only "Generate questions"; rows with questions show Start/Resume, with "More questions" in the overflow.
- **Example course:** banner "Example course — figures here come from the synthetic example course and are kept out of your overall analytics." with a ghost "Remove example course"; empty subtitle lines (no semester/professor) are hidden; zero-count legend chips dimmed (`opacity-60`).

---

## 7. Iconography and illustration

- **lucide-react only.** Default size 16px in UI, 14px in dense rows/meters, 12px in chips, 20px in empty-state tiles, 18px in lg buttons. Stroke width **1.75** at 16px+, **2** at 12–14px. Color inherits `currentColor`; icons are `text-secondary` by default, `text-tertiary` in metadata, semantic color only when they carry status.
- Icons are always paired with a text label except in toolbars and icon buttons, which then require an `aria-label` and tooltip.
- Fixed semantic mapping (do not reuse these icons for other meanings): `CircleDashed` not tested · `BookOpen` relearn / reading · `RotateCw` redo / retest · `CalendarCheck` mastered-revisit · `BadgeCheck` mastered · `Flag` revision flag / assessment deadline · `ClipboardList` assignment deadline · `NotebookPen` cheat sheet · `Lock` locked · `TriangleAlert` warning/conflict · `OctagonAlert` error/danger · `Bot` AI-generated · `FlaskConical` demo · `Timer` timer · `Play` running timer only · `FileText` source.
- v1.1 additions: `Unplug` not connected · `KeyRound` sign-in expired · `Circle` not started · `Hourglass` in progress · `CircleCheck` done · `LifeBuoy` assisted / assisted only · `MoveRight` moved-from ghost · `Minus` removed ghost · `ChevronsUpDown` select trigger · `ExternalLink` opens the browser · `GripVertical` reorder handle. The practice button carries no icon (a `MessageCircleQuestion` beside the help `CircleHelp` read as two "?" buttons).
- Course identity is a colored dot and the course code — **no emoji, no per-course icons, no generated thumbnails** (this is our deliberate departure from NotebookLM's emoji cards).
- **No illustrations.** No stock art, no 3D blobs, no mascots, no AI-generated imagery. Empty states use the single lucide icon in an inset tile (6.7). The calm comes from type and space, not pictures.
- **No AI sparkle iconography** (`Sparkles`, `WandSparkles`) — AI features are labeled by what they do ("Generate questions", "Grade answer") with ordinary verbs and the `Bot` provenance chip.
- App icon (separate deliverable): a simple open-book or page-with-margin glyph in ink blue on warm paper; must not resemble NotebookLM, ChatGPT or Google marks.

---

## 8. Don'ts

1. No purple/indigo-to-pink gradients, glassmorphism cards, glows, neon accents or "AI aurora" backgrounds. No gradients at all except the planner hatch stripes.
2. No fake, sample or "illustrative" numbers in real views. No `0%` where the denominator is missing — use `N/A`. No count-up animations.
3. No status shown by color alone, and no red/yellow/green for anything that is not mastery or a semantic state (no green "good day" bars).
4. No combined "readiness score" ring merging reading, coverage and mastery; keep them three separate indicators.
5. No modal stacks, no modals for non-destructive flows, no toasts for decisions or errors that need action.
6. No hover-only controls (Mark for revision, overflow menus, timer pause must be visible at rest).
7. No pure black (`#000`) backgrounds or pure white text in dark mode; no blue-gray "SaaS" neutrals.
8. No web fonts, remote images, CDN icon sets or brand assets of NotebookLM, Google or OpenAI (use the official "Sign in with ChatGPT" / Google button assets only where their guidelines require them, unmodified, in settings/onboarding).
9. No streaks, badges, confetti, guilt copy ("You're falling behind!") or exclamation marks in system copy.
10. No uppercase letter-spaced section labels, no text below 11px, no weights above 600, no centered body paragraphs longer than two lines.
11. No raw ISO timestamps, UUIDs or error codes as primary text (correlation IDs go behind "Copy details").
12. No layout shift from live data (timer, sync status, counters) — reserve width with tabular numerals.
13. No bordered cards inside bordered cards; no more than two container levels.
14. No rich-text editor inside a Popover or Dialog; no form controls that lose input on outside click.
15. No filled primary buttons in the window toolbar; no rows of identical disabled buttons.
16. No per-row repetition of page-level information ("What will be sent", Demo chips, "Scheduled remaining work", course chips when every row has the same course).
17. No `color-mix()` or opacity modifiers on token colors while the macOS minimum is 12; no bare translucent tints as backgrounds.
18. No dates shown only in a source time zone, no `0 min` for non-zero time, no decimal hours or `1h14m` in copy, no `item(s)`.
19. No colour-only distinctions for deadline types, ghosts or selection; no strikethrough except for removal.
20. No promises the app can't verify ("Use your ChatGPT Plus plan") and no advice that's wrong in the current mode.

---

## 9. Key screen sketches

Wireframes are structural (not to scale). `[Icon]` = lucide icon, `( )` = chip, `[ Button ]` = button, `===--` = meter.

v1.1 note: these v1.0 sketches still show the layout intent. Where they conflict with §5–§6 — e.g. the single chapter status chips in 9.3 (now distribution bars, §6.20), the proposed-block legend in 9.6 (now dashed in the course color, §6.13), the timer history's Running label in 9.5 (now a chip, §6.12) — the component specs win.

### 9.1 Overview dashboard (wide, 1200px)

```
+------------------------+--------------------------------------------------------------------------------+
| o o o             [<|] |  Overview                                   [* 0:42:18 FIN301 ||]  [?]         |
|                        +--------------------------------------------------------------------------------+
|  [Home] Overview       |                                                                                |
|  [Lib]  Courses        |  Tuesday, 1 December                                        (display, 32px)   |
|  [Cal]  Planner        |  3 h 20 min available today  ·  2 h 10 min planned  ·  0 h 42 min logged      |
|  [List] Assignments  3 |                                                                                |
|  [Timer] Timer         |  +--[TriangleAlert]-- Plan is 8 h short before Midterm (Thu 12 Dec) -------+  |
|  [Chart] Analytics     |  |  Not enough free time for 4 tasks.  [ Review plan ]  [ See unscheduled ] |  |
|                        |  +--------------------------------------------------------------------------+  |
|  Study                 |                                                                                |
|  [Flag] Revision    14 |  +-- Today's plan ---------------------------+  +-- Deadlines ---------------+ |
|  [Pen]  Cheat Sheets   |  | 09:00-10:30  * FIN301 Ch12 R3 recall rules |  | Thu 12 Dec  Midterm  FIN301| |
|                        |  |              (Lock) Locked     [ Start ]   |  |   in 9 days                | |
|  Pinned courses        |  | 11:00-12:00  * LAW210 Read ch.7  (Done)    |  | Mon 16 Dec  Essay draft    | |
|  * FIN 301 Corporate.. |  | 14:00-15:30  * FIN301 Revision: 6 items    |  |   LAW210 · 3 h 30 left     | |
|  * LAW 210 Contract .. |  | 17:00-18:00  [Cal] Busy (Google)           |  | Fri 20 Dec  Quiz 3 STA110  | |
|                        |  +--------------------------------------------+  +----------------------------+ |
|                        |                                                                                |
|                        |  +-- Due for revision ----------------------+  +-- Study time this week ------+ |
|                        |  | 14 items · 5 overdue                     |  | 6 h 40 min   (stat)          | |
|                        |  | (BookOpen Relearn) WACC weights   FIN301 |  | M  T  W  T  F  S  S          | |
|                        |  | (RotateCw Redo) Offer vs invitation LAW  |  | #  #  .  .  .  .  .  (bars)  | |
|  ----------------------|  | (Flag Flagged) Q12 Duty of care   LAW210 |  | [ View as table ]            | |
|  [Bot] ChatGPT · Conn. |  | [ Start review round ]                   |  | Planned 9 h · Actual 6 h 40  | |
|  [Cal] Google · 4m ago |  +------------------------------------------+  +------------------------------+ |
| [Gear] Settings        |                                                                                |
+------------------------+--------------------------------------------------------------------------------+
```

Grid: 12 columns, 24px gutter; panels are 6+6 (wide) and stack below 1024px. The feasibility banner appears only when a shortfall exists.

### 9.2 Course library

```
+------------------------+--------------------------------------------------------------------------------+
| o o o             [<|] |  Courses                                   [* 0:42:18 FIN301 ||]  [?]          |
|                        +--------------------------------------------------------------------------------+
|  ...                   |  [Search courses...      ]   Sort [Next deadline v]   [ ] Show archived        |
|  [Lib]  Courses   <sel>|                                                          [ + New course ]      |
|                        |                                                                                |
|                        |  +--------------------+ +--------------------+ +--------------------+ +-------+ |
|                        |  |* FIN 301  Spr 2027 | |* LAW 210  Spr 2027 | |* STA 110  Spr 2027 | |       | |
|                        |  |--------------------| |--------------------| |--------------------| |  [+]  | |
|                        |  |Corporate Finance   | |Contract Law        | |Intro Statistics    | |  New  | |
|                        |  |and Valuation       | |                    | |                    | |course | |
|                        |  |[Cal] Midterm·12 Dec| |[Cal] Essay · 16 Dec| |No upcoming assess. | |       | |
|                        |  |Reading  ====-- 7/12| |Reading  ==---- 3/10| |Reading  ------ 0/8 | |(dashed| |
|                        |  |Coverage ==---  38% | |Coverage =----  12% | |Coverage        N/A | | card) | |
|                        |  |Mastery  =----  12% | |Mastery  -----   0% | |Mastery         N/A | |       | |
|                        |  |12 chapters    [...] | |10 chapters   [...] | |8 chapters    [...] | |       | |
|                        |  +--------------------+ +--------------------+ +--------------------+ +-------+ |
+------------------------+--------------------------------------------------------------------------------+
```

### 9.3 Course workspace (Overview tab)

```
+------------------------+--------------------------------------------------------------------------------+
| o o o             [<|] |  Courses > FIN 301                         [* 0:42:18 FIN301 ||]  [?]          |
|                        +--------------------------------------------------------------------------------+
|  ...                   |  * FIN 301   Corporate Finance and Valuation          (title-1)   [ Practice ]  |
|                        |  Spring 2027 · Prof. Example · Target 8.0                                     |
|                        |  Overview  Chapters & Materials  Tutor  Practice  Revision  Cheat Sheets  ... |
|                        |  ========                                                                      |
|                        | +-- Chapters (240px) ------+ +-- Overview ---------------------------------+ |
|                        | | 1 Intro          (Mast.) | | Next: Midterm · Thu 12 Dec 09:00 · ch. 1-6   | |
|                        | | 2 Time value     (Revis.)| |                                               | |
|                        | | 3 Bonds          (Redo)  | |  Reading 7/12   Coverage 38%   Mastery 12%   | |
|                        | | 4 Stocks       (Relearn) | |  (three stat tiles, each with denominator)    | |
|                        | | 5 NPV rules   (Not test.)| |                                               | |
|                        | |   Round 1  done 8/8      | |  Mastery by topic (50 confirmed in scope)     | |
|                        | |   Round 2  4/10  <-      | |  [####|######|###|##|.................]       | |
|                        | | 6 WACC        (Not test.)| |  Relearn 4 · Redo 6 · Revisit 3 · Mastered 6 | |
|                        | | ...                      | |  · Not tested 31        [ View as table ]     | |
|                        | | [+ Add chapter]          | |                                               | |
|                        | +--------------------------+ |  Continue: Ch 5 Round 2, question 5 of 10    | |
|                        |                              |  [ Resume round ]                             | |
|                        |                              +-----------------------------------------------+ |
+------------------------+--------------------------------------------------------------------------------+
```

The chapter rail is part of the workspace (not the app sidebar); each chapter row shows a status chip (icon + short label) and expands to rounds/topics.

### 9.4 Practice question screen (focused; sidebar auto-collapsed)

```
+---------------------------------------------------------------------------------------------------------+
| o o o  [|>]  FIN 301 > Practice                                   [* 0:42:18 FIN301 ||]  [?]             |
+---------------------------------------------------------------------------------------------------------+
|  (* FIN 301) Ch 5 · Round 2 — Comparisons   (ShieldCheck Strict sources)                                |
|                       Question 5 of 10  [##|##|##|##|@@|  |  |  |  |  ]   [|| Pause round] [X Exit]     |
|                       Attempted 4 · Independent 4                                                        |
+---------------------------------------------------------------------------------------------------------+
|                 +--------------------------------------------------------------------+                  |
|                 | (Written answer)  4 pts  [FileText] Lecture 5 slides · p. 9       [Lightbulb Hint]   |
|                 |                                                                    |                  |
|                 |  Compare the NPV rule and the IRR rule. When can they give          |  (serif 20/30)  |
|                 |  conflicting rankings for mutually exclusive projects?              |                  |
|                 |                                                                    |                  |
|                 |  +--------------------------------------------------------------+  |                  |
|                 |  | Write your answer in your own words...                       |  |                  |
|                 |  |                                                              |  |                  |
|                 |  |                                                              |  |                  |
|                 |  |                                               132 words      |  |                  |
|                 |  +--------------------------------------------------------------+  |                  |
|                 |  Draft saved                                                       |                  |
|                 +--------------------------------------------------------------------+                  |
|                                                                                                         |
+---------------------------------------------------------------------------------------------------------+
|  [Flag Mark for revision] [NotebookPen Add to cheat sheet]      [Skip] [I don't know] [ Submit  ⌘↵ ]   |
+---------------------------------------------------------------------------------------------------------+
```

After submission the same column shows the read-only answer followed by the feedback panel (6.11); the bottom bar keeps the two left actions and swaps the right group to `[Answer follow-up] [ Next question ⌘↵ ]`.

### 9.5 Timer / History

```
+------------------------+--------------------------------------------------------------------------------+
| o o o             [<|] |  Timer                                      [* 0:42:18 FIN301 ||]  [?]          |
|                        +--------------------------------------------------------------------------------+
|  ...                   |                                                                                |
|  [Timer] Timer   <sel> |              Ch 12 Round 3 — recall rules                (title-2, editable)  |
|                        |              (* FIN 301)  (Ch 12)  (Active recall)                             |
|                        |                                                                                |
|                        |                        0:42:18                         (72px, light, tnum)     |
|                        |                                                                                |
|                        |              Started 11:30 · paused 15 min                                     |
|                        |              [ || Pause ]  [ [] Stop ]  [...]                                  |
|                        |                                                                                |
|                        |  ------------------------------------------------------------------------------|
|                        |  History        [Day|Week|Month]  < 25 Nov - 1 Dec >        [ + Add manually ] |
|                        |                                                                                |
|                        |  Today                                                         0 h 42 min      |
|                        |   11:30-now     Ch 12 Round 3 — recall rules   (* FIN301) Recall   running     |
|                        |  Mon 30 Nov                                                    3 h 05 min      |
|                        |   09:10-10:40   Read chapter 7                 (* LAW210) Reading  1 h 30 min  |
|                        |   14:00-16:20   Essay outline  [PenLine Edited](* LAW210) Writing  2 h 05 min  |
|                        |      -> Ch 3 research   60 min                                                 |
|                        |      -> Writing         65 min                                                 |
|                        |                                                                                |
|                        |  Hours by course (this week)   [####### FIN301 4h10][#### LAW210 2h30]         |
|                        |  Uncategorized 0 h 20 min                         [ View as table ]            |
+------------------------+--------------------------------------------------------------------------------+
```

### 9.6 Planner — week view

```
+------------------------+--------------------------------------------------------------------------------+
| o o o             [<|] |  Planner      [< Today >]  30 Nov - 6 Dec  [Day|Week|Month|Agenda]            |
|                        |                                [ Replan ]   [* 0:42:18 FIN301 ||]  [?]         |
|                        +--------------------------------------------------------------------------------+
|                        |  [TriangleAlert] 8 h short before Midterm (Thu 12 Dec). 4 tasks unscheduled.  |
|                        |                                         [ See unscheduled ]  [ Adjust scope ] |
|                        |  ------+-----------+-----------+-----------+-----------+---------+------------ |
|                        |        | Mon 30    | Tue 1     | Wed 2     | Thu 3     | Fri 4   | Sat 5 ...  |
|                        |  Sleep 23:30-07:00 (collapsed band)                                           |
|                        |  08:00 |           |           |           |           |         |            |
|                        |  09:00 |#FIN301 Ch12| #FIN301 R3|           |/Busy//////|         |            |
|                        |        |# Read  [v] | # [Lock]  |           |/Lecture///|         |            |
|                        |  10:00 |  Done      | #         |           |///////////|         |            |
|                        |  11:00 |           |----Now----|           |           |         |            |
|                        |  12:00 |           |           |!!!!!!!!!!!|           |         |            |
|                        |  13:00 |           |           |! Conflict!|           |         |            |
|                        |        |           |           |! LAW210 + |           |         |            |
|                        |        |           |           |! Meeting  |           |         |            |
|                        |  14:00 |           | #LAW210   |           | :Proposed:|         |            |
|                        |        |           | # Essay   |           | :STA110  :|         |            |
|                        |  ... Deadline marker:  ---- [Flag] Midterm 09:00 ----  (on Thu 12 in next week) |
|                        |                                                                                |
|                        |  Legend: # study (course bar)  [Lock] locked  [v] done  /// external busy    |
|                        |          !!! conflict  ::: proposed                                           |
+------------------------+--------------------------------------------------------------------------------+
```

Clicking a block opens the right-side inspector (400px, no scrim): task, course, completion criteria, estimate vs remaining, lock toggle, Start timer, Skip, Mark complete. Replan opens the preview in the same inspector with the moved/added/removed list and **Apply** / **Discard**.

---

## 10. Review checklist (used when screens are submitted for design review)

1. Uses tokens only — no raw hex, no Tailwind default palette classes (`bg-gray-100`, `text-blue-600`).
2. One primary button per view; destructive actions confirmed with the object named.
3. Every status has icon + text; grayscale screenshot still makes sense.
4. Every number is real, has a stated denominator or unit, uses tabular numerals, and shows `N/A` where undefined.
5. Light, dark and system themes checked; contrast pairs unchanged or re-verified.
6. Keyboard-only pass: visible focus everywhere, logical order, Esc closes overlays, focus returns.
7. Reduced motion respected; nothing jitters while the timer runs.
8. Empty, loading, error and offline states designed — not blank panels.
9. Correct width tier (reading 720 / form 640 / wide 1200 / fluid) and density respected.
10. macOS overlay title bar spacing and Windows native title bar both verified (screenshots of both).
11. Dates and times through the shared formatter, in the user's zone first (§3.4); durations in the one prose format; real plurals.
12. Statuses name their level where ambiguous (question vs topic); tiles name their time scope; counts on one screen reconcile with each other.
13. At most one right pane, inline; toasts never over it; errors about the inspected object shown in the inspector.
14. No nested bordered cards; no editor in a popover; no primary in the toolbar; page-level info not repeated per row.
15. Shortcut labels from `shortcutLabel()`; Mac-specific behaviour either verified on a real Mac or listed under §10.1.

### 10.1 Real-Mac verification (v1.1)

Everything below is implemented and checked on Windows 11 builds only; Windows cannot validate macOS behaviour (spec §18). Each item needs a screenshot or note from a real Mac (Apple Silicon first) before macOS release readiness is claimed; record the result and date here.

| Area | Section | What to verify | Status |
|---|---|---|---|
| Traffic lights | §5.2 | `trafficLightPosition {18, 19}` centres the lights on the 52px toolbar / sidebar `PanelLeft`; 78px inset clears them with the sidebar collapsed | Pending |
| Window drag & zoom | §5.1 | Dragging by toolbar and title text; double-click follows the system "zoom/minimize" preference | Pending |
| Vibrancy | §5.2 | Not adopted (opaque sidebar). Only revisit with an ADR, no `macOSPrivateApi`, and contrast checks over light and dark wallpapers | Not adopted |
| Native theme | §5.2 | `setTheme` drives title bar, select menus, scrollbars, context menus; no white flash on launch in dark mode | Pending |
| Native menus | §5.2 | App menu (Settings… ⌘,, Quit ⌘Q), Edit (⌘C/⌘V/⌘A in all fields), View, Go, Study, Window; items reach the frontend | Pending |
| Close / quit | §5.2 | Red button and ⌘W hide without prompting; Dock click reopens; ⌘Q with a running timer asks once (Cancel / Pause & Quit / Quit) | Pending |
| Menu-bar extra | §6.12 | Template icon (and paused variant) adapts to light/dark/tinted menu bars; `H:MM` title updates from Rust while the window is hidden; no neighbour jitter | Pending |
| WKWebView controls | §6.4 | `appearance-none` selects with `ChevronsUpDown`; search fields; checkboxes on macOS 12 WebKit; segmented Date/Time fields | Pending |
| Text substitutions | §6.4, §6.17 | Smart quotes/dashes/autocorrect off in LaTeX, code, client-ID and calculation fields; on in prose | Pending |
| Gestures & PDF | §6.14 | Pinch-zoom in the viewer; Retina re-render on display change; ⌘F searches extracted text | Pending |
| Drag in planner | §6.13 | No text selection or native drag image during block drag | Pending |
| Save/open panels | §6.19 | NSSavePanel/NSOpenPanel for backups; `.ssbackup` shows the app icon in Finder | Pending |
| OAuth return | §5.2, §6.18 | App comes to the front after the loopback redirect | Pending |
| Keyboard labels | §5.2 | ⌘/⌥/⇧ glyphs everywhere; ⌘↵ works inside textareas | Pending |
