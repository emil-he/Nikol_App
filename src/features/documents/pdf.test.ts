import { describe, expect, it } from "vitest";
import { itemsToText } from "./pdf";

const item = (str: string, y: number, hasEOL = false, height = 12) => ({ str, transform: [1, 0, 0, 1, 72, y], hasEOL, height });

describe("itemsToText", () => {
  it("joins items on a line and breaks lines on vertical moves", () => {
    expect(itemsToText([item("Net ", 700), item("present value", 700), item("discounts cash flows", 684)])).toBe("Net present value\ndiscounts cash flows");
  });

  it("inserts paragraph breaks on large gaps", () => {
    expect(itemsToText([item("Heading", 700, true), item("Body text", 640)])).toBe("Heading\n\nBody text");
  });

  it("ignores non-text items and trims trailing whitespace", () => {
    expect(itemsToText([{ str: undefined as unknown as string }, item("A  ", 700, true), item("B", 688)])).toBe("A\nB");
  });
});
