import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { formatTimeOfDay, parseTimeInput, TimeInput } from "./time-input";

describe("parseTimeInput", () => {
  it.each([
    ["9", 540],
    ["09", 540],
    ["930", 570],
    ["9:30", 570],
    ["9.30", 570],
    ["21:30", 1290],
    ["9pm", 1260],
    ["9:30 pm", 1290],
    ["9:30 P.M.", 1290],
    ["12 am", 0],
    ["12 pm", 720],
    ["0:00", 0],
    ["24:00", 1440],
  ])("%s → %i", (raw, mins) => {
    expect(parseTimeInput(raw)).toBe(mins);
  });

  it.each(["", "25:00", "9:75", "13 pm", "0 am", "abc", "9:3"])("rejects %j", (raw) => {
    expect(parseTimeInput(raw)).toBeNull();
  });
});

describe("TimeInput", () => {
  it("shows the placeholder 'Any time' when empty and optional", () => {
    render(<TimeInput aria-label="Preferred start" value={null} allowEmpty onCommit={vi.fn()} />);
    expect(screen.getByLabelText("Preferred start")).toHaveAttribute("placeholder", "Any time");
    expect(screen.getByLabelText("Preferred start")).toHaveValue("");
  });

  it("parses typed text on blur and formats it in the locale style", async () => {
    const onCommit = vi.fn();
    render(<TimeInput aria-label="Start" value={540} onCommit={onCommit} />);
    const input = screen.getByLabelText("Start");
    expect(input).toHaveValue(formatTimeOfDay(540));
    await userEvent.clear(input);
    await userEvent.type(input, "2:15 pm");
    await userEvent.tab();
    expect(onCommit).toHaveBeenCalledWith(855);
    expect(input).toHaveValue(formatTimeOfDay(855));
  });

  it("marks unparseable input invalid without committing, and Escape restores", async () => {
    const onCommit = vi.fn();
    render(<TimeInput aria-label="Start" value={540} onCommit={onCommit} />);
    const input = screen.getByLabelText("Start");
    await userEvent.clear(input);
    await userEvent.type(input, "soon{Enter}");
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(input).toHaveAccessibleDescription(/Not a valid time/);
    expect(onCommit).not.toHaveBeenCalled();
    await userEvent.type(input, "{Escape}");
    expect(input).toHaveValue(formatTimeOfDay(540));
  });

  it("end-of-day fields store midnight as 1440", async () => {
    const onCommit = vi.fn();
    render(<TimeInput aria-label="End" value={1020} endOfDay onCommit={onCommit} />);
    const input = screen.getByLabelText("End");
    await userEvent.clear(input);
    await userEvent.type(input, "12 am");
    await userEvent.tab();
    expect(onCommit).toHaveBeenCalledWith(1440);
  });

  it("clearing an optional field commits null", async () => {
    const onCommit = vi.fn();
    render(<TimeInput aria-label="Preferred end" value={1080} allowEmpty onCommit={onCommit} />);
    await userEvent.clear(screen.getByLabelText("Preferred end"));
    await userEvent.tab();
    expect(onCommit).toHaveBeenCalledWith(null);
  });
});
