import type { Settings } from "@/lib/ipc/types";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** Apply theme, platform, density, text size and motion attributes to <html>. */
export function applyAppearance(settings: Settings, platform: string) {
  const root = document.documentElement;
  root.dataset.platform = platform;
  const resolved =
    settings.theme === "system" ? (window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light") : settings.theme;
  root.dataset.theme = resolved;
  const a = settings.preferences.appearance;
  root.dataset.density = a.density;
  root.dataset.textSize = String(a.textSize);
  root.dataset.reducedMotion = a.reduceMotion ? "true" : "false";
  // Native chrome (title bar, menus, pickers, scrollbars) follows the app theme; null = follow the OS.
  getCurrentWindow()
    .setTheme(settings.theme === "system" ? null : resolved)
    .catch(() => {});
  // Native window background behind the webview — avoids a light flash in dark mode.
  getCurrentWindow()
    .setBackgroundColor(resolved === "dark" ? [23, 23, 22, 255] : [246, 245, 241, 255])
    .catch(() => {});
}

/** Re-apply when the OS theme changes while "System" is selected. */
export function watchSystemTheme(getSettings: () => Settings | null, platform: string): () => void {
  const mq = window.matchMedia("(prefers-color-scheme: dark)");
  const onChange = () => {
    const s = getSettings();
    if (s && s.theme === "system") applyAppearance(s, platform);
  };
  mq.addEventListener("change", onChange);
  return () => mq.removeEventListener("change", onChange);
}
