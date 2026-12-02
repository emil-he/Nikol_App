/**
 * Wall-clock helpers for an arbitrary IANA time zone (the user's settings zone,
 * which may differ from the OS zone). Display-only: all persisted times are UTC ms
 * and the backend owns scheduling arithmetic.
 */

export interface ZonedParts {
  year: number;
  month: number; // 1-12
  day: number;
  hour: number;
  minute: number;
  /** 0 = Monday … 6 = Sunday */
  weekday: number;
}

const fmtCache = new Map<string, Intl.DateTimeFormat>();
function fmt(tz: string): Intl.DateTimeFormat {
  let f = fmtCache.get(tz);
  if (!f) {
    f = new Intl.DateTimeFormat("en-US", {
      timeZone: tz,
      hourCycle: "h23",
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      weekday: "short",
    });
    fmtCache.set(tz, f);
  }
  return f;
}

const WD: Record<string, number> = { Mon: 0, Tue: 1, Wed: 2, Thu: 3, Fri: 4, Sat: 5, Sun: 6 };

export function zonedParts(ms: number, tz: string): ZonedParts {
  const parts = fmt(tz).formatToParts(new Date(ms));
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? "0";
  return {
    year: Number(get("year")),
    month: Number(get("month")),
    day: Number(get("day")),
    hour: Number(get("hour")) % 24,
    minute: Number(get("minute")),
    weekday: WD[get("weekday")] ?? 0,
  };
}

const pad = (n: number) => String(n).padStart(2, "0");

export function dateKey(ms: number, tz: string): string {
  const p = zonedParts(ms, tz);
  return `${p.year}-${pad(p.month)}-${pad(p.day)}`;
}

/** Minutes after local midnight (wall clock). */
export function wallMinute(ms: number, tz: string): number {
  const p = zonedParts(ms, tz);
  return p.hour * 60 + p.minute;
}

function parseKey(key: string): [number, number, number] {
  const [y, m, d] = key.split("-").map(Number);
  return [y!, m!, d!];
}

export function addDays(key: string, n: number): string {
  const [y, m, d] = parseKey(key);
  const t = new Date(Date.UTC(y, m - 1, d + n));
  return `${t.getUTCFullYear()}-${pad(t.getUTCMonth() + 1)}-${pad(t.getUTCDate())}`;
}

/** 0 = Monday … 6 = Sunday for a date key. */
export function weekdayOf(key: string): number {
  const [y, m, d] = parseKey(key);
  return (new Date(Date.UTC(y, m - 1, d)).getUTCDay() + 6) % 7;
}

/** Start of the week containing `key`; `weekStart` is ISO (1 = Monday … 7 = Sunday). */
export function weekStartKey(key: string, weekStart: number): string {
  const offset = (weekdayOf(key) - (weekStart - 1) + 7) % 7;
  return addDays(key, -offset);
}

function wallAsUtc(ms: number, tz: string): number {
  const p = zonedParts(ms, tz);
  return Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute);
}

function offsetAt(ms: number, tz: string): number {
  return wallAsUtc(ms, tz) - (ms - (((ms % 60_000) + 60_000) % 60_000));
}

/** All instants whose wall clock equals `wanted` (0 in a DST gap, 2 in an overlap). */
function exactInstants(wanted: number, tz: string): number[] {
  const cands = new Set([wanted - offsetAt(wanted - 86_400_000, tz), wanted - offsetAt(wanted + 86_400_000, tz), wanted - offsetAt(wanted, tz)]);
  return [...cands].filter((c) => wallAsUtc(c, tz) === wanted).sort((a, b) => a - b);
}

/**
 * Local wall time → UTC ms. Nonexistent times (DST gap) resolve to the first valid
 * instant after the gap, ambiguous times to the earlier instant — matching `domain/time.rs`.
 */
export function zonedToUtc(key: string, minuteOfDay: number, tz: string): number {
  const [y, m, d] = parseKey(key);
  const base = Date.UTC(y, m - 1, d) + minuteOfDay * 60_000;
  for (let i = 0; i <= 180; i++) {
    const hit = exactInstants(base + i * 60_000, tz);
    if (hit.length) return hit[0]!;
  }
  return base;
}

export function dayStart(key: string, tz: string): number {
  return zonedToUtc(key, 0, tz);
}

export function formatKeyShort(key: string): string {
  const [y, m, d] = parseKey(key);
  const dt = new Date(Date.UTC(y, m - 1, d));
  return new Intl.DateTimeFormat(undefined, { timeZone: "UTC", weekday: "short", day: "numeric" }).format(dt);
}

export function formatKeyLong(key: string): string {
  const [y, m, d] = parseKey(key);
  const dt = new Date(Date.UTC(y, m - 1, d));
  return new Intl.DateTimeFormat(undefined, { timeZone: "UTC", weekday: "long", day: "numeric", month: "long" }).format(dt);
}

export function formatRange(a: string, b: string): string {
  const [ya, ma, da] = parseKey(a);
  const [yb, mb, db] = parseKey(b);
  const f = new Intl.DateTimeFormat(undefined, { timeZone: "UTC", day: "numeric", month: "short" });
  const fy = new Intl.DateTimeFormat(undefined, { timeZone: "UTC", day: "numeric", month: "short", year: "numeric" });
  const A = new Date(Date.UTC(ya, ma - 1, da));
  const B = new Date(Date.UTC(yb, mb - 1, db));
  return ya === yb ? `${f.format(A)} – ${fy.format(B)}` : `${fy.format(A)} – ${fy.format(B)}`;
}
