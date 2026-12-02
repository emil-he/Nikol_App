import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NumberField } from "./NumberField";

describe("NumberField (settings validation display)", () => {
  it("explains out-of-range input inline, marks the field invalid and does not commit", async () => {
    const onCommit = vi.fn();
    render(<NumberField label="Shortest block" value={30} min={5} max={480} suffix="minutes" onCommit={onCommit} />);
    const input = screen.getByLabelText("Shortest block");
    await userEvent.clear(input);
    await userEvent.type(input, "900");
    await userEvent.tab();
    expect(onCommit).not.toHaveBeenCalled();
    expect(screen.getByRole("alert")).toHaveTextContent("Must be between 5 and 480 minutes.");
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(input).toHaveAccessibleDescription("Must be between 5 and 480 minutes.");
    // The user's text is kept so they can correct it.
    expect(input).toHaveValue("900");
  });

  it("rejects non-numbers and recovers with Escape", async () => {
    const onCommit = vi.fn();
    render(<NumberField label="Break" value={10} min={0} max={120} suffix="minutes" onCommit={onCommit} />);
    const input = screen.getByLabelText("Break");
    await userEvent.clear(input);
    await userEvent.type(input, "abc{Enter}");
    expect(screen.getByRole("alert")).toHaveTextContent("Enter a number between 0 and 120.");
    await userEvent.type(input, "{Escape}");
    expect(input).toHaveValue("10");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(onCommit).not.toHaveBeenCalled();
  });

  it("commits a valid change once and shows help text as the description", async () => {
    const onCommit = vi.fn();
    render(<NumberField label="Horizon" value={28} min={1} max={120} suffix="days" help="How far ahead to plan." onCommit={onCommit} />);
    const input = screen.getByLabelText("Horizon");
    expect(input).toHaveAccessibleDescription("How far ahead to plan.");
    await userEvent.clear(input);
    await userEvent.type(input, "14");
    await userEvent.tab();
    expect(onCommit).toHaveBeenCalledWith(14);
    expect(onCommit).toHaveBeenCalledTimes(1);
  });
});
