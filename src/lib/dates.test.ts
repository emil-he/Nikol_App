import { describe, expect, it } from "vitest";
import { fmtDate, fmtDateKey, fmtDateKeyRange, fmtLongDateKey, fmtMonthYearKey, fmtTime, fmtTimeRange, keyToDate, periodLabel } from "./dates";
import { formatDate, formatLongDate, formatTime } from "./format";

describe("dates (single locale-aware source)", () => {
  it("formats calendar dates without zone drift", () => {
    // Noon UTC keeps the calendar day stable in every zone.
    expect(keyToDate("2026-03-29").getUTCHours()).toBe(12);
    const s = fmtDateKey("2026-12-07");
    expect(s).toMatch(/Mon/);
    expect(s).toMatch(/\b7\b/);
    expect(s).toMatch(/Dec/);
    expect(fmtLongDateKey("2026-12-07")).toMatch(/Monday/);
    expect(fmtMonthYearKey("2026-12-15")).toMatch(/December/);
    expect(fmtMonthYearKey("2026-12-15")).toMatch(/2026/);
  });

  it("legacy format helpers are aliases (one format everywhere)", () => {
    const ms = Date.UTC(2026, 11, 7, 15, 30);
    expect(formatDate(ms, "UTC")).toBe(fmtDate(ms, "UTC"));
    expect(formatTime(ms, "UTC")).toBe(fmtTime(ms, "UTC"));
    expect(formatLongDate(ms, "UTC")).toMatch(/Monday/);
    // Same instant, same calendar date as the date-key form.
    expect(fmtDate(ms, "UTC")).toBe(fmtDateKey("2026-12-07"));
  });

  it("respects the time zone for instants (DST-aware)", () => {
    const ms = Date.UTC(2026, 9, 25, 0, 30); // 02:30 CEST in Amsterdam before fall-back
    expect(fmtTime(ms, "Europe/Amsterdam")).toMatch(/2:30|02:30/);
    expect(fmtTime(ms, "UTC")).toMatch(/12:30|00:30/);
  });

  it("ranges collapse to one date and include the year", () => {
    expect(fmtDateKeyRange("2026-12-07", "2026-12-07")).not.toMatch(/–/);
    const r = fmtDateKeyRange("2026-11-30", "2026-12-06");
    expect(r).toMatch(/2026/);
    expect(r).toMatch(/Nov/);
    expect(r).toMatch(/Dec/);
    expect(fmtTimeRange(Date.UTC(2026, 0, 1, 9), Date.UTC(2026, 0, 1, 11), "UTC")).toMatch(/9/);
  });

  it("period labels match the range kind", () => {
    expect(periodLabel({ kind: "day", startDate: "2026-12-07", endDate: "2026-12-07" })).toBe(fmtLongDateKey("2026-12-07"));
    expect(periodLabel({ kind: "month", startDate: "2026-12-01", endDate: "2026-12-31" })).toBe(fmtMonthYearKey("2026-12-01"));
    expect(periodLabel({ kind: "week", startDate: "2026-11-30", endDate: "2026-12-06" })).toBe(fmtDateKeyRange("2026-11-30", "2026-12-06"));
  });
});
