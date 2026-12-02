/**
 * Display formatting. Durations are integer seconds and are rounded only here,
 * at display time (DESIGN_SYSTEM §3.3, spec §13).
 */

const pad2 = (n: number) => n.toString().padStart(2, "0");

/** "1 h 05 min", "45 min", "0 min". */
export function formatDuration(totalSeconds: number): string {
  const s = Math.max(0, Math.round(totalSeconds));
  if (s > 0 && s < 60) return "< 1 min";
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h === 0) return `${m} min`;
  return `${h} h ${pad2(m)} min`;
}

/** Compact "1h 05m" for tight spaces. */
export function formatDurationShort(totalSeconds: number): string {
  const s = Math.max(0, Math.round(totalSeconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h === 0 ? `${m}m` : `${h}h ${pad2(m)}m`;
}

/** Timer display "H:MM:SS". */
export function formatClock(totalSeconds: number): { main: string; seconds: string } {
  const s = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return { main: `${h}:${pad2(m)}`, seconds: pad2(s % 60) };
}

/** Spoken form for aria labels: "1 hour 7 minutes". */
export function spokenDuration(totalSeconds: number): string {
  const s = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const parts = [];
  if (h) parts.push(`${h} hour${h === 1 ? "" : "s"}`);
  parts.push(`${m} minute${m === 1 ? "" : "s"}`);
  return parts.join(" ");
}

/** Integer percentages that sum to exactly 100 (largest-remainder method) for distribution tables. */
export function distributePercents(counts: number[]): number[] {
  const total = counts.reduce((a, b) => a + b, 0);
  if (total <= 0) return counts.map(() => 0);
  const raw = counts.map((c) => (c / total) * 100);
  const floors = raw.map(Math.floor);
  let rest = 100 - floors.reduce((a, b) => a + b, 0);
  const order = raw.map((r, i) => [r - floors[i]!, i] as const).sort((a, b) => b[0] - a[0] || a[1] - b[1]);
  for (const [, i] of order) {
    if (rest <= 0) break;
    floors[i]! += 1;
    rest -= 1;
  }
  return floors;
}

export function percent(numerator: number, denominator: number): string {
  if (denominator <= 0) return "N/A";
  return `${Math.round((numerator / denominator) * 100)}%`;
}

function dtf(tz: string | undefined, opts: Intl.DateTimeFormatOptions) {
  return new Intl.DateTimeFormat(undefined, { timeZone: tz, ...opts });
}

/** "Thu 12 Dec" */
export function formatDate(ms: number, tz?: string): string {
  const parts = dtf(tz, { weekday: "short", day: "numeric", month: "short" }).formatToParts(new Date(ms));
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? "";
  return `${get("weekday")} ${get("day")} ${get("month")}`;
}

/** "Thursday, 12 December" */
export function formatLongDate(ms: number, tz?: string): string {
  const parts = dtf(tz, { weekday: "long", day: "numeric", month: "long" }).formatToParts(new Date(ms));
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? "";
  return `${get("weekday")}, ${get("day")} ${get("month")}`;
}

/** "14:05" or "2:05 PM" depending on locale. */
export function formatTime(ms: number, tz?: string): string {
  return dtf(tz, { hour: "numeric", minute: "2-digit" }).format(new Date(ms));
}

export function formatDateTime(ms: number, tz?: string): string {
  return `${formatDate(ms, tz)} ${formatTime(ms, tz)}`;
}

/** Local date key "YYYY-MM-DD" for an instant in a time zone. */
export function localDateKey(ms: number, tz?: string): string {
  const parts = dtf(tz, { year: "numeric", month: "2-digit", day: "2-digit" }).formatToParts(new Date(ms));
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? "";
  return `${get("year")}-${get("month")}-${get("day")}`;
}

/** "in 9 days", "tomorrow", "today", "2 days ago" — relative suffix only. */
export function relativeDays(ms: number, nowMs: number, tz?: string): string {
  const a = Date.parse(localDateKey(nowMs, tz) + "T00:00:00Z");
  const b = Date.parse(localDateKey(ms, tz) + "T00:00:00Z");
  const d = Math.round((b - a) / 86_400_000);
  if (d === 0) return "today";
  if (d === 1) return "tomorrow";
  if (d === -1) return "yesterday";
  return d > 0 ? `in ${d} days` : `${-d} days ago`;
}

/** "4 min ago" for sync status lines. */
export function relativeTime(ms: number, nowMs: number): string {
  const s = Math.round((nowMs - ms) / 1000);
  if (s < 60) return "just now";
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} h ago`;
  return `${Math.round(h / 24)} d ago`;
}

export function minutesToHHMM(min: number): string {
  const m = ((min % 1440) + 1440) % 1440;
  return `${pad2(Math.floor(m / 60))}:${pad2(m % 60)}`;
}

export function hhmmToMinutes(s: string): number | null {
  const m = /^(\d{1,2}):(\d{2})$/.exec(s.trim());
  if (!m) return null;
  const h = Number(m[1]);
  const mm = Number(m[2]);
  if (h > 24 || mm > 59 || (h === 24 && mm > 0)) return null;
  return h * 60 + mm;
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}
