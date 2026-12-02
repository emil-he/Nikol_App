import { describe, expect, it } from "vitest";
import { canSubmit, choiceIndexForKey, effectiveScore, gradingErrorCopy, formatPoints, progressSegments, roundProgressText, splitMath, wordCount } from "./practiceState";
import type { ItemBrief } from "@/lib/ipc/practice";

const item = (id: string, position: number, state: ItemBrief["state"], followUpOf: string | null = null): ItemBrief => ({
  questionId: id,
  position,
  state,
  followUpOf,
  independent: null,
});

describe("practice state helpers", () => {
  it("only allows submitting a non-empty answer in an editable state", () => {
    expect(canSubmit({ qtype: "written", state: "presenting" }, "  ", [])).toBe(false);
    expect(canSubmit({ qtype: "written", state: "draft_answer" }, "an answer", [])).toBe(true);
    expect(canSubmit({ qtype: "written", state: "evaluated" }, "an answer", [])).toBe(false);
    expect(canSubmit({ qtype: "mcq", state: "presenting" }, "", [])).toBe(false);
    expect(canSubmit({ qtype: "mcq", state: "presenting" }, "", ["a"])).toBe(true);
  });

  it("shows the corrected score when the student disputed the grade", () => {
    expect(effectiveScore({ score: 3, correctedScore: null })).toBe(3);
    expect(effectiveScore({ score: 3, correctedScore: 4 })).toBe(4);
    expect(formatPoints(2.5)).toBe("2.5");
    expect(formatPoints(4)).toBe("4");
  });

  it("builds a progress strip over primary questions, anchoring follow-ups to their parent", () => {
    const items = [item("q1", 1, "complete"), item("q2", 2, "evaluated"), item("f2", 2, "presenting", "q2"), item("q3", 3, "skipped"), item("q4", 4, "not_started")];
    const segs = progressSegments(items, "f2", "q2");
    expect(segs.map((s) => s.kind)).toEqual(["done", "current", "skipped", "todo"]);
    expect(segs[1]!.label).toBe("Question 2: current");
    expect(roundProgressText({ attempted: 3, independent: 2, total: 4, skipped: 1 })).toBe("Attempted 3 · Independent 2 · Skipped 1");
  });

  it("splits inline math but leaves currency and escaped dollars alone", () => {
    expect(splitMath("Solve $x^2 = 4$ now")).toEqual([
      { math: false, text: "Solve " },
      { math: true, text: "x^2 = 4" },
      { math: false, text: " now" },
    ]);
    expect(splitMath("It costs $5 and $10")).toEqual([{ math: false, text: "It costs $5 and $10" }]);
    expect(splitMath("A literal \\$ sign")).toEqual([{ math: false, text: "A literal $ sign" }]);
  });

  it("maps A–F and 1–6 to choice indexes within range", () => {
    expect(choiceIndexForKey("a", 3)).toBe(0);
    expect(choiceIndexForKey("C", 3)).toBe(2);
    expect(choiceIndexForKey("3", 3)).toBe(2);
    expect(choiceIndexForKey("D", 3)).toBeNull();
    expect(choiceIndexForKey("x", 3)).toBeNull();
    expect(wordCount("  two words ")).toBe(2);
  });

  it("maps grading failures to specific advice, never generic 'connect' copy for demo errors", () => {
    expect(gradingErrorCopy("auth_required").connect).toBe(true);
    expect(gradingErrorCopy("offline").text).toMatch(/offline/);
    expect(gradingErrorCopy("quota_exhausted").connect).toBe(false);
    expect(gradingErrorCopy("provider_error", "The grader's answer didn't pass validation").text).toMatch(/validation/);
    expect(gradingErrorCopy(undefined, null).text).toMatch(/went wrong/);
  });
});
