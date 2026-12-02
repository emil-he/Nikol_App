import { describe, expect, it } from "vitest";
import { todayIn, utcToZonedInput, zonedInputToUtc } from "./zoned";
import { liveSeconds, type TimerState, type SessionDto } from "./ipc/timer";
import { shiftAnchor } from "./ipc/analytics";
import { distributePercents, formatClock, formatDuration } from "./format";

describe("zoned conversion", () => {
  it("round-trips ordinary times", () => {
    const utc = zonedInputToUtc("2026-12-01T11:30", "America/Toronto")!;
    expect(new Date(utc).toISOString()).toBe("2026-12-01T16:30:00.000Z");
    expect(utcToZonedInput(utc, "America/Toronto")).toBe("2026-12-01T11:30");
  });

  it("uses the earlier instant for ambiguous fall-back times", () => {
    // Europe/Amsterdam 2026-10-25 02:30 occurs twice; earlier = CEST (UTC+2) → 00:30Z
    const utc = zonedInputToUtc("2026-10-25T02:30", "Europe/Amsterdam")!;
    expect(new Date(utc).toISOString()).toBe("2026-10-25T00:30:00.000Z");
  });

  it("moves non-existent spring-forward times past the gap", () => {
    const utc = zonedInputToUtc("2026-03-29T02:30", "Europe/Amsterdam")!;
    expect(utcToZonedInput(utc, "Europe/Amsterdam")).toBe("2026-03-29T03:00");
  });

  it("computes today in a zone", () => {
    expect(todayIn("UTC", Date.UTC(2026, 11, 1, 23, 0))).toBe("2026-12-01");
    expect(todayIn("Asia/Tokyo", Date.UTC(2026, 11, 1, 23, 0))).toBe("2026-12-02");
  });
});

describe("timer display derivation", () => {
  const base = { netS: 100, state: "running" } as unknown as SessionDto;
  it("adds live time only while running", () => {
    const st: TimerState = { session: base, snapshotAt: 1_000_000 };
    expect(liveSeconds(st, 1_005_900)).toBe(105);
    expect(liveSeconds({ session: { ...base, state: "paused" }, snapshotAt: 1_000_000 }, 1_005_900)).toBe(100);
    expect(liveSeconds({ session: null, snapshotAt: 0 }, 5)).toBe(0);
  });
});

describe("formatting", () => {
  it("formats durations and clocks", () => {
    expect(formatDuration(3900)).toBe("1 h 05 min");
    expect(formatDuration(59)).toBe("< 1 min");
    expect(formatDuration(0)).toBe("0 min");
    expect(formatClock(4038)).toEqual({ main: "1:07", seconds: "18" });
  });
  it("distributes percentages to exactly 100", () => {
    const p = distributePercents([3, 6, 3, 6, 30]);
    expect(p.reduce((a, b) => a + b, 0)).toBe(100);
    expect(distributePercents([0, 0])).toEqual([0, 0]);
  });
  it("shifts range anchors", () => {
    expect(shiftAnchor("2026-12-31", "day", 1)).toBe("2027-01-01");
    expect(shiftAnchor("2026-12-01", "week", -1)).toBe("2026-11-24");
    expect(shiftAnchor("2026-01-31", "month", 1)).toBe("2026-02-01");
  });
});
