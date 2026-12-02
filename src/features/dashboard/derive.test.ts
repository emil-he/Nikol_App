import { describe, expect, it } from "vitest";
import { actionableBlockId, buildRevisionSummary, todayHeadline } from "./derive";

describe("actionableBlockId", () => {
  const NOW_ = Date.UTC(2026, 11, 2, 12);
  const b = (id: string, start: number, end: number, state = "planned") => ({ id, start, end, state });
  it("prefers the block in progress, else the next one, never finished ones", () => {
    expect(actionableBlockId([b("past", NOW_ - 7200_000, NOW_ - 3600_000), b("now", NOW_ - 600_000, NOW_ + 600_000), b("later", NOW_ + 3600_000, NOW_ + 7200_000)], NOW_)).toBe("now");
    expect(actionableBlockId([b("later2", NOW_ + 7200_000, NOW_ + 9000_000), b("later1", NOW_ + 3600_000, NOW_ + 5400_000)], NOW_)).toBe("later1");
    expect(actionableBlockId([b("done", NOW_ - 600_000, NOW_ + 600_000, "completed")], NOW_)).toBeNull();
  });
});
import type { RevisionRow } from "@/lib/ipc/revision";
import type { TodaySummary } from "@/lib/ipc/insights";

const NOW = Date.UTC(2026, 11, 2, 12);
const DAY = 86_400_000;

function row(id: string, courseId: string, dueAt: number | null, extra: Partial<RevisionRow> = {}): RevisionRow {
  return {
    id,
    courseId,
    courseCode: courseId.toUpperCase(),
    courseColor: "ink",
    questionId: null,
    questionText: null,
    topicId: `t-${id}`,
    topicTitle: `Topic ${id}`,
    chapterId: null,
    chapterName: null,
    origin: "automatic",
    reason: "incorrect",
    priority: 2,
    dueAt,
    state: "open",
    snoozedUntil: null,
    note: "",
    status: "relearn",
    ambiguous: false,
    firstIndependent: null,
    latestIndependent: null,
    trend: [],
    attempts: 1,
    createdAt: 0,
    ...extra,
  };
}

describe("buildRevisionSummary", () => {
  it("uses the shared 'due now' definition: dated, open (or snooze expired), due ≤ now", () => {
    const rows = [
      row("a", "fin", NOW - 3 * DAY),
      row("b", "fin", NOW - 1000),
      row("c", "law", NOW - 2 * DAY),
      row("d", "law", NOW + DAY), // future
      row("e", "law", null), // undated manual flag: listed separately on the Revision page
      row("f", "fin", NOW - DAY, { state: "resolved" }),
      row("g", "fin", NOW - DAY, { state: "snoozed", snoozedUntil: NOW + DAY }),
    ];
    const s = buildRevisionSummary(rows, NOW);
    expect(s.due.map((r) => r.id)).toEqual(["a", "c", "b"]);
    expect(s.overdue).toBe(2);
    expect(s.topCourse).toEqual({ courseId: "fin", courseCode: "FIN", itemIds: ["a", "b"] });
    expect(s.byCourse.map((g) => g.courseId)).toEqual(["fin", "law"]);
  });

  it("is empty with nothing due", () => {
    const s = buildRevisionSummary([row("x", "fin", NOW + DAY)], NOW);
    expect(s.due).toHaveLength(0);
    expect(s.topCourse).toBeNull();
  });
});

describe("todayHeadline", () => {
  const base: TodaySummary = {
    date: "2026-12-02",
    dayStart: 0,
    dayEnd: DAY,
    availableS: 3 * 3600 + 20 * 60,
    remainingAvailableS: 3600,
    dailyMaxS: 6 * 3600,
    plannedS: 2 * 3600 + 10 * 60,
    completedPlannedS: 0,
    hasStudyWindows: true,
  };
  it("states available, planned and logged time", () => {
    expect(todayHeadline(base, 42 * 60)).toBe("3 h 20 min available today · 2 h 10 min planned · 42 min logged");
  });
  it("is honest when no study windows exist", () => {
    expect(todayHeadline({ ...base, hasStudyWindows: false, availableS: 0 }, 0)).toMatch(/^No study time available today/);
  });
});
