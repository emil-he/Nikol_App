/** Platform-aware shortcut labels: ⌘ on macOS, Ctrl on Windows — never both. */
export function isMac(): boolean {
  return document.documentElement.dataset.platform === "macos";
}

export function modKey(): string {
  return isMac() ? "⌘" : "Ctrl+";
}

/** Render a shortcut like "mod+shift+r" → "⌘⇧R" / "Ctrl+Shift+R". */
export function shortcutLabel(spec: string): string {
  const mac = isMac();
  return spec
    .split("+")
    .map((k) => {
      switch (k) {
        case "mod":
          return mac ? "⌘" : "Ctrl";
        case "shift":
          return mac ? "⇧" : "Shift";
        case "alt":
          return mac ? "⌥" : "Alt";
        case "ctrl":
          return mac ? "⌃" : "Ctrl";
        case "enter":
          return mac ? "↵" : "Enter";
        default:
          return k.length === 1 ? k.toUpperCase() : k;
      }
    })
    .join(mac ? "" : "+");
}

/** True when the event matches "mod+…" style spec. */
export function matchesShortcut(e: KeyboardEvent, spec: string): boolean {
  const keys = spec.split("+");
  const key = keys[keys.length - 1]!;
  const wantMod = keys.includes("mod");
  const wantShift = keys.includes("shift");
  const wantAlt = keys.includes("alt");
  const mod = isMac() ? e.metaKey : e.ctrlKey;
  const k = key === "enter" ? "Enter" : key;
  return mod === wantMod && e.shiftKey === wantShift && e.altKey === wantAlt && e.key.toLowerCase() === k.toLowerCase();
}
