import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NumberField } from "./NumberField";

describe("NumberField (settings validation display)", () => {
  it("explains out-of-range input inline with the saved value, marks it invalid and does not commit", async () => {
    const onCommit = vi.fn();
    render(<NumberField label="Shortest block" value={30} min={5} max={480} suffix="minutes" onCommit={onCommit} />);
    const input = screen.getByLabelText("Shortest block");
    await userEvent.clear(input);
    await userEvent.type(input, "900");
    await userEvent.tab();
    expect(onCommit).not.toHaveBeenCalled();
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(input).toHaveAccessibleDescription("Must be between 5 and 480 minutes. Not saved. Saved: 30 minutes.");
    // The user's text is kept so they can correct it.
    expect(input).toHaveValue("900");
    // Announced politely via a persistent live region, not a re-firing alert.
    expect(document.getElementById(input.getAttribute("aria-describedby")!)).toHaveAttribute("aria-live", "polite");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("rejects non-numbers and recovers with Escape", async () => {
    const onCommit = vi.fn();
    render(<NumberField label="Break" value={10} min={0} max={120} suffix="minutes" onCommit={onCommit} />);
    const input = screen.getByLabelText("Break");
    await userEvent.clear(input);
    await userEvent.type(input, "abc{Enter}");
    expect(input).toHaveAccessibleDescription(/Enter a number between 0 and 120\. Not saved\./);
    await userEvent.type(input, "{Escape}");
    expect(input).toHaveValue("10");
    expect(input).not.toHaveAttribute("aria-invalid");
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

  it("applies a cross-field rule and re-checks when the partner value changes", async () => {
    const onCommit = vi.fn();
    function Pair() {
      const [max, setMax] = React.useState(120);
      return (
        <>
          <NumberField
            label="Shortest block"
            value={30}
            min={5}
            max={480}
            suffix="minutes"
            crossValue={max}
            validate={(n) => (n > max ? `Can't be longer than the longest block (${max} min).` : null)}
            onCommit={onCommit}
          />
          <button onClick={() => setMax(200)}>Raise longest</button>
        </>
      );
    }
    render(<Pair />);
    const input = screen.getByLabelText("Shortest block");
    await userEvent.clear(input);
    await userEvent.type(input, "150");
    await userEvent.tab();
    expect(input).toHaveAccessibleDescription(/Can't be longer than the longest block \(120 min\)\. Not saved\./);
    expect(onCommit).not.toHaveBeenCalled();
    await userEvent.click(screen.getByText("Raise longest"));
    expect(onCommit).toHaveBeenCalledWith(150);
  });
});
