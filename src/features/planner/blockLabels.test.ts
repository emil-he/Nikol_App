import { describe, expect, it } from "vitest";
import type { BlockView } from "@/lib/ipc/planner";
import { blockAriaLabel, displayTitle } from "./WeekGrid";

const TZ = "UTC";
// Tuesday 2026-12-01 14:00–15:30 UTC
const START = Date.UTC(2026, 11, 1, 14, 0);
const END = Date.UTC(2026, 11, 1, 15, 30);

function block(over: Partial<BlockView> = {}): BlockView {
  return {
    id: "b1",
    taskId: "t1",
    courseId: "c1",
    courseCode: "FIN 301",
    courseColor: "ink",
    title: "Chapter 12 Round 3",
    start: START,
    end: END,
    locked: false,
    state: "planned",
    origin: "scheduler",
    conflict: false,
    conflictWith: null,
    completionCriteria: null,
    taskEstimateS: 5400,
    taskRemainingS: 5400,
    ...over,
  };
}

describe("planner block accessible names (design §6.13)", () => {
  const before = START - 3_600_000;

  it("include type, title, course and time", () => {
    const label = blockAriaLabel(block(), TZ, before);
    expect(label).toMatch(/^Planned study block, Chapter 12 Round 3, FIN 301, Tuesday /);
    expect(label).toMatch(/ to /);
  });

  it.each([
    [{ locked: true }, "Locked study block"],
    [{ state: "completed" as const }, "Completed study block"],
    [{ state: "skipped" as const }, "Skipped study block"],
    [{ state: "missed" as const }, "Missed study block"],
    [{ conflict: true, conflictWith: "Meeting" }, "Conflicting study block"],
  ])("name the block type %o", (over, kind) => {
    expect(blockAriaLabel(block(over), TZ, before)).toMatch(new RegExp(`^${kind}, `));
  });

  it("a block happening now is announced as in progress", () => {
    expect(blockAriaLabel(block(), TZ, START + 60_000)).toMatch(/^In-progress study block/);
  });

  it("omits the course part for blocks without a course", () => {
    expect(blockAriaLabel(block({ courseCode: null }), TZ, before)).toMatch(/^Planned study block, Chapter 12 Round 3, Tuesday/);
  });
});

describe("displayTitle (narrow week columns)", () => {
  it("drops a leading course code so the task part is visible", () => {
    expect(displayTitle("FIN 301 · Ch 5 Round 2 — comparisons", "FIN 301")).toBe("Ch 5 Round 2 — comparisons");
    expect(displayTitle("FIN 301: Review", "FIN 301")).toBe("Review");
  });

  it("keeps titles that don't start with the code, or would become empty", () => {
    expect(displayTitle("Read chapter 7", "LAW 210")).toBe("Read chapter 7");
    expect(displayTitle("FIN 301", "FIN 301")).toBe("FIN 301");
    expect(displayTitle("FIN 301 · Review", null)).toBe("FIN 301 · Review");
  });
});
