/**
 * Wall-clock ↔ UTC conversion in an explicit IANA zone (the settings zone can
 * differ from the OS zone, so `datetime-local` values can't use browser-local time).
 * DST rules match the backend: a non-existent time moves forward past the gap,
 * an ambiguous time resolves to the earlier instant.
 */

function parts(ms: number, tz: string) {
  const p = new Intl.DateTimeFormat("en-US", {
    timeZone: tz,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).formatToParts(new Date(ms));
  const get = (t: string) => Number(p.find((x) => x.type === t)?.value ?? "0");
  return { y: get("year"), mo: get("month"), d: get("day"), h: get("hour") % 24, mi: get("minute"), s: get("second") };
}

/** Zone offset (ms) at instant `ms`: local wall time − UTC. */
export function zoneOffsetMs(ms: number, tz: string): number {
  const x = parts(ms, tz);
  const asUtc = Date.UTC(x.y, x.mo - 1, x.d, x.h, x.mi, x.s);
  return asUtc - Math.floor(ms / 1000) * 1000;
}

/** "YYYY-MM-DDTHH:mm" in `tz` → UTC ms. */
export function zonedInputToUtc(value: string, tz: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(value);
  if (!m) return null;
  const wall = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]), Number(m[4]), Number(m[5]));
  // Candidates from the offsets around the wall time; pick the earliest whose wall clock matches.
  const offsets = new Set([zoneOffsetMs(wall - 36e5 * 14, tz), zoneOffsetMs(wall, tz), zoneOffsetMs(wall + 36e5 * 14, tz)]);
  const matches = [...offsets]
    .map((o) => wall - o)
    .filter((utc) => {
      const x = parts(utc, tz);
      return Date.UTC(x.y, x.mo - 1, x.d, x.h, x.mi) === wall;
    })
    .sort((a, b) => a - b);
  if (matches.length) return matches[0]!;
  // Wall time falls in a DST gap: step forward to the first valid minute.
  for (let k = 1; k <= 180; k++) {
    const r = zonedInputToUtc(toInput(wall + k * 60_000), tz);
    if (r !== null) return r;
  }
  return wall;
}

function pad(n: number) {
  return String(n).padStart(2, "0");
}

function toInput(utcWall: number): string {
  const d = new Date(utcWall);
  return `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())}T${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
}

/** UTC ms → "YYYY-MM-DDTHH:mm" wall time in `tz` (for datetime-local inputs). */
export function utcToZonedInput(ms: number, tz: string): string {
  const x = parts(ms, tz);
  return `${x.y}-${pad(x.mo)}-${pad(x.d)}T${pad(x.h)}:${pad(x.mi)}`;
}

/** Today's local date key in `tz`. */
export function todayIn(tz: string, now = Date.now()): string {
  return utcToZonedInput(now, tz).slice(0, 10);
}
