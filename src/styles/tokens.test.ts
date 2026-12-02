import { describe, expect, it } from "vitest";
import tokensCss from "./tokens.css?raw";

/**
 * Guards the design tokens against drift (DESIGN_SYSTEM §2.6, §2.7, checklist item 5):
 * WCAG contrast pairs are recomputed from the actual CSS, and the explicit dark
 * block must stay identical to the prefers-color-scheme fallback block.
 */

function block(css: string, selectorStart: string): string {
  const i = css.indexOf(selectorStart);
  if (i < 0) throw new Error(`selector not found: ${selectorStart}`);
  const open = css.indexOf("{", i);
  let depth = 0;
  for (let j = open; j < css.length; j++) {
    if (css[j] === "{") depth++;
    else if (css[j] === "}") {
      depth--;
      if (depth === 0) return css.slice(open + 1, j);
    }
  }
  throw new Error("unbalanced block");
}

function vars(body: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const m of body.matchAll(/--([\w-]+)\s*:\s*([^;]+);/g)) out.set(m[1]!, m[2]!.trim());
  return out;
}

const light = vars(block(tokensCss, ":root {"));
const dark = vars(block(tokensCss, ':root[data-theme="dark"] {'));
const media = block(tokensCss, "@media (prefers-color-scheme: dark) {");
const darkFallback = vars(block(media, ':root:not([data-theme="light"]):not([data-theme="dark"]) {'));

function hexToRgb(hex: string): [number, number, number] {
  const h = hex.replace("#", "");
  const n = h.length === 3 ? h.split("").map((c) => c + c).join("") : h;
  return [parseInt(n.slice(0, 2), 16), parseInt(n.slice(2, 4), 16), parseInt(n.slice(4, 6), 16)];
}

function luminance([r, g, b]: [number, number, number]): number {
  const ch = (v: number) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
}

export function contrast(a: string, b: string): number {
  const la = luminance(hexToRgb(a));
  const lb = luminance(hexToRgb(b));
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function get(theme: Map<string, string>, name: string): string {
  const v = theme.get(name);
  if (!v || !v.startsWith("#")) throw new Error(`--${name} is not a hex colour: ${v}`);
  return v;
}

// [foreground, background, minimum ratio] — normal text 4.5, UI boundaries 3.0 (§2.6).
const TEXT_PAIRS: [string, string, number][] = [
  ["text-primary", "bg-window", 4.5],
  ["text-primary", "bg-surface", 4.5],
  ["text-primary", "bg-sidebar", 4.5],
  ["text-primary", "bg-inset", 4.5],
  ["text-secondary", "bg-window", 4.5],
  ["text-secondary", "bg-surface", 4.5],
  ["text-secondary", "bg-sidebar", 4.5],
  ["text-secondary", "bg-inset", 4.5],
  ["text-tertiary", "bg-window", 4.5],
  ["text-tertiary", "bg-surface", 4.5],
  ["text-tertiary", "bg-sidebar", 4.5],
  ["accent-text", "bg-window", 4.5],
  ["accent-text", "bg-surface", 4.5],
  ["accent-text", "accent-soft", 4.5],
  ["accent-fg", "accent", 4.5],
  ["accent-fg", "accent-hover", 4.5],
  ["border-strong", "bg-surface", 3],
  ["border-strong", "bg-window", 3],
  ["focus", "bg-surface", 3],
  ["status-not-tested-fg", "status-not-tested-bg", 4.5],
  ["status-relearn-fg", "status-relearn-bg", 4.5],
  ["status-redo-fg", "status-redo-bg", 4.5],
  ["status-revisit-fg", "status-revisit-bg", 4.5],
  ["status-mastered-fg", "status-mastered-bg", 4.5],
  ["danger-fg", "danger-bg", 4.5],
  ["warning-fg", "warning-bg", 4.5],
  ["success-fg", "success-bg", 4.5],
  ["info-fg", "info-bg", 4.5],
];

const DARK_EXTRA: [string, string, number][] = [
  ["text-primary", "bg-raised", 4.5],
  ["text-secondary", "bg-raised", 4.5],
  ["text-tertiary", "bg-raised", 4.5],
];

const COURSES = ["ink", "sky", "lagoon", "pine", "moss", "ochre", "clay", "rose", "plum", "slate"];

describe("design tokens", () => {
  it.each(TEXT_PAIRS)("light: %s on %s meets %s:1", (fg, bg, min) => {
    expect(contrast(get(light, fg), get(light, bg))).toBeGreaterThanOrEqual(min);
  });

  it.each([...TEXT_PAIRS, ...DARK_EXTRA])("dark: %s on %s meets %s:1", (fg, bg, min) => {
    const theme = new Map([...light, ...dark]);
    expect(contrast(get(theme, fg), get(theme, bg))).toBeGreaterThanOrEqual(min);
  });

  it("course colours are readable as text on surface and window in both themes", () => {
    for (const k of COURSES) {
      expect(contrast(get(light, `course-${k}`), get(light, "bg-surface"))).toBeGreaterThanOrEqual(4.5);
      expect(contrast(get(light, `course-${k}`), get(light, "bg-window"))).toBeGreaterThanOrEqual(4.5);
      const d = new Map([...light, ...dark]);
      expect(contrast(get(d, `course-${k}`), get(d, "bg-surface"))).toBeGreaterThanOrEqual(4.5);
      expect(contrast(get(d, `course-${k}`), get(d, "bg-window"))).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("the explicit dark theme and the system-dark fallback are identical", () => {
    expect([...darkFallback.entries()].sort()).toEqual([...dark.entries()].sort());
  });

  it("every dark override has a light counterpart", () => {
    for (const name of dark.keys()) expect(light.has(name), `--${name} missing in :root`).toBe(true);
  });

  it("honours reduced motion at the system and app level", () => {
    expect(tokensCss).toMatch(/@media \(prefers-reduced-motion: reduce\)/);
    expect(tokensCss).toMatch(/\[data-reduced-motion="true"\]/);
  });

  it("contrast() matches the WCAG reference values", () => {
    expect(contrast("#000000", "#FFFFFF")).toBeCloseTo(21, 5);
    expect(contrast("#FFFFFF", "#2C5BC9")).toBeCloseTo(6.09, 1);
  });
});
