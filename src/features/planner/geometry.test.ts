import { describe, expect, it } from "vitest";
import { layoutLanes, minuteToY, segmentsForDay, snapMinutes, visibleHours, yToMinute } from "./geometry";
import { addDays, dateKey, dayStart, wallMinute, weekStartKey, weekdayOf, zonedToUtc } from "./zoned";

const H = 3_600_000;

describe("zoned helpers", () => {
  it("round-trips wall time in a non-UTC zone", () => {
    const ms = zonedToUtc("2026-12-07", 9 * 60 + 30, "America/Toronto");
    expect(dateKey(ms, "America/Toronto")).toBe("2026-12-07");
    expect(wallMinute(ms, "America/Toronto")).toBe(9 * 60 + 30);
    expect(ms).toBe(Date.UTC(2026, 11, 7, 14, 30)); // EST = UTC−5
  });

  it("resolves DST gaps forward and overlaps to the earlier instant (Europe/Amsterdam)", () => {
    const gap = zonedToUtc("2026-03-29", 2 * 60 + 30, "Europe/Amsterdam");
    expect(wallMinute(gap, "Europe/Amsterdam")).toBe(3 * 60); // first valid instant after the gap, like Rust
    const overlap = zonedToUtc("2026-10-25", 2 * 60 + 30, "Europe/Amsterdam");
    expect(overlap).toBe(Date.UTC(2026, 9, 25, 0, 30));
    expect(dayStart("2026-03-30", "Europe/Amsterdam") - dayStart("2026-03-29", "Europe/Amsterdam")).toBe(23 * H);
  });

  it("week arithmetic respects the configured week start", () => {
    expect(weekdayOf("2026-12-07")).toBe(0); // Monday
    expect(weekStartKey("2026-12-10", 1)).toBe("2026-12-07");
    expect(weekStartKey("2026-12-10", 7)).toBe("2026-12-06"); // Sunday start
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
  });
});

describe("geometry", () => {
  const tz = "UTC";
  const d0 = Date.UTC(2026, 11, 7);

  it("clips spans to a day and marks continuation", () => {
    const segs = segmentsForDay([{ id: "a", start: d0 - H, end: d0 + 2 * H }, { id: "b", start: d0 + 23 * H, end: d0 + 25 * H }], d0, d0 + 24 * H, tz);
    expect(segs.map((s) => [s.startMin, s.endMin, s.continuesBefore, s.continuesAfter])).toEqual([
      [0, 120, true, false],
      [23 * 60, 1440, false, true],
    ]);
  });

  it("assigns overlapping blocks to lanes deterministically", () => {
    const mk = (id: string, s: number, e: number) => ({ item: { id }, startMin: s, endMin: e });
    const laid = layoutLanes([mk("a", 540, 600), mk("b", 570, 630), mk("c", 600, 660), mk("d", 700, 720)]);
    const byId = Object.fromEntries(laid.map((l) => [l.seg.item.id, [l.lane, l.lanes]]));
    expect(byId).toEqual({ a: [0, 2], b: [1, 2], c: [0, 2], d: [0, 1] });
  });

  it("computes the visible hour range and pixel mapping", () => {
    expect(visibleHours([], tz)).toEqual([7, 22]);
    expect(visibleHours([{ start: d0 + 6 * H, end: d0 + 23 * H }], tz)).toEqual([6, 23]);
    expect(visibleHours([{ start: d0 + 23 * H, end: d0 + 25 * H }], tz)).toEqual([0, 24]);
    expect(minuteToY(9 * 60 + 30, 7, 48)).toBe(120);
    expect(yToMinute(120, 7, 48)).toBe(9 * 60 + 30);
    expect(snapMinutes(52)).toBe(45);
  });
});
