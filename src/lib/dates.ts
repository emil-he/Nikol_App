/**
 * The single, locale-aware source for every user-visible date and time
 * (Phase 8 consistency pass). Formats follow the OS locale's own field order —
 * "Thu, Dec 12" in en-US, "Thu 12 Dec" in en-GB — and are never hand-assembled,
 * so the same date reads the same on every screen.
 *
 * Instants take UTC ms plus an IANA zone; calendar dates take "YYYY-MM-DD" keys
 * (formatted at UTC noon so no zone can shift the day).
 */

const cache = new Map<string, Intl.DateTimeFormat>();
type FormatRangeCapable = Intl.DateTimeFormat & { formatRange?: (a: Date, b: Date) => string };

function fmt(opts: Intl.DateTimeFormatOptions, tz: string | undefined): FormatRangeCapable {
  const key = JSON.stringify([tz ?? "", opts]);
  let f = cache.get(key);
  if (!f) {
    f = new Intl.DateTimeFormat(undefined, { ...opts, timeZone: tz });
    cache.set(key, f);
  }
  return f as FormatRangeCapable;
}

const DATE: Intl.DateTimeFormatOptions = { weekday: "short", month: "short", day: "numeric" };
const DATE_YEAR: Intl.DateTimeFormatOptions = { weekday: "short", month: "short", day: "numeric", year: "numeric" };
const LONG: Intl.DateTimeFormatOptions = { weekday: "long", month: "long", day: "numeric" };
const TIME: Intl.DateTimeFormatOptions = { hour: "numeric", minute: "2-digit" };
const RANGE: Intl.DateTimeFormatOptions = { month: "short", day: "numeric", year: "numeric" };

export function keyToDate(key: string): Date {
  const [y, m, d] = key.split("-").map(Number) as [number, number, number];
  return new Date(Date.UTC(y, m - 1, d, 12));
}

/** "Thu, Dec 12" / "Thu 12 Dec". */
export function fmtDate(ms: number, tz?: string): string {
  return fmt(DATE, tz).format(new Date(ms));
}
export function fmtDateKey(key: string): string {
  return fmt(DATE, "UTC").format(keyToDate(key));
}
/** With year, for dates outside the current year or in exports. */
export function fmtDateWithYear(ms: number, tz?: string): string {
  return fmt(DATE_YEAR, tz).format(new Date(ms));
}

/** "Thursday, December 12". */
export function fmtLongDate(ms: number, tz?: string): string {
  return fmt(LONG, tz).format(new Date(ms));
}
export function fmtLongDateKey(key: string): string {
  return fmt(LONG, "UTC").format(keyToDate(key));
}

/** "14:05" or "2:05 PM" per locale. */
export function fmtTime(ms: number, tz?: string): string {
  return fmt(TIME, tz).format(new Date(ms));
}

export function fmtDateTime(ms: number, tz?: string): string {
  return `${fmtDate(ms, tz)} ${fmtTime(ms, tz)}`;
}

/** "9:00 – 11:00 AM" (locale range rules), falling back to two times. */
export function fmtTimeRange(start: number, end: number, tz?: string): string {
  const f = fmt(TIME, tz);
  return f.formatRange ? f.formatRange(new Date(start), new Date(end)) : `${fmtTime(start, tz)} – ${fmtTime(end, tz)}`;
}

/** Inclusive date-key range: "Nov 30 – Dec 6, 2026" / "30 Nov – 6 Dec 2026"; a single day if a === b. */
export function fmtDateKeyRange(a: string, b: string): string {
  const f = fmt(RANGE, "UTC");
  if (a === b) return f.format(keyToDate(a));
  return f.formatRange ? f.formatRange(keyToDate(a), keyToDate(b)) : `${f.format(keyToDate(a))} – ${f.format(keyToDate(b))}`;
}

/** "December 2026". */
export function fmtMonthYearKey(key: string): string {
  return fmt({ month: "long", year: "numeric" }, "UTC").format(keyToDate(key));
}

/** "Mon 30" for compact column headers. */
export function fmtWeekdayDayKey(key: string): string {
  return fmt({ weekday: "short", day: "numeric" }, "UTC").format(keyToDate(key));
}

export function fmtWeekdayKey(key: string, width: "short" | "narrow" = "short"): string {
  return fmt({ weekday: width }, "UTC").format(keyToDate(key));
}

/** Title for an analytics/history period: a day, or an inclusive range. */
export function periodLabel(r: { kind: string; startDate: string; endDate: string }): string {
  if (r.kind === "day" || r.startDate === r.endDate) return fmtLongDateKey(r.startDate);
  if (r.kind === "month") return fmtMonthYearKey(r.startDate);
  return fmtDateKeyRange(r.startDate, r.endDate);
}
