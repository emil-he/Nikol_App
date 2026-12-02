import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, Link, MemoryRouter, RouterProvider } from "react-router-dom";
import { UnsavedChangesGuard, type UnsavedChangesGuardProps } from "./UnsavedChangesGuard";

function Editor(props: Omit<UnsavedChangesGuardProps, "when">) {
  const [dirty, setDirty] = React.useState(false);
  return (
    <div>
      <button onClick={() => setDirty(true)}>Type something</button>
      <Link to="/elsewhere">Go elsewhere</Link>
      <UnsavedChangesGuard when={dirty} {...props} />
    </div>
  );
}

function setup(props: Omit<UnsavedChangesGuardProps, "when"> = {}) {
  const router = createMemoryRouter(
    [
      { path: "/", element: <Editor {...props} /> },
      { path: "/elsewhere", element: <p>Elsewhere page</p> },
    ],
    { initialEntries: ["/"] },
  );
  render(<RouterProvider router={router} />);
  return router;
}

async function tryToLeave() {
  await userEvent.click(screen.getByText("Type something"));
  await userEvent.click(screen.getByText("Go elsewhere"));
  return screen.findByRole("dialog", { name: "Discard unsaved changes?" });
}

describe("UnsavedChangesGuard", () => {
  it("lets navigation through when nothing is dirty", async () => {
    setup();
    await userEvent.click(screen.getByText("Go elsewhere"));
    expect(await screen.findByText("Elsewhere page")).toBeInTheDocument();
  });

  it("asks before leaving with unsaved edits; Keep editing stays, Discard leaves", async () => {
    const router = setup();
    await tryToLeave();
    await userEvent.click(screen.getByRole("button", { name: "Keep editing" }));
    expect(router.state.location.pathname).toBe("/");
    await userEvent.click(screen.getByText("Go elsewhere"));
    await userEvent.click(await screen.findByRole("button", { name: "Discard changes" }));
    expect(await screen.findByText("Elsewhere page")).toBeInTheDocument();
  });

  it("names the entry and offers Save and leave when it can be saved", async () => {
    const onSave = vi.fn(async () => {});
    setup({ what: "“WACC components”", canSave: true, onSave });
    const dialog = await tryToLeave();
    expect(dialog).toHaveTextContent("“WACC components” hasn't been saved.");
    await userEvent.click(screen.getByRole("button", { name: "Save and leave" }));
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("Elsewhere page")).toBeInTheDocument();
  });

  it("explains why it can't be saved and offers no save button", async () => {
    setup({ what: "“WACC components”", canSave: false, cannotSaveReason: "it needs a body", onSave: vi.fn() });
    const dialog = await tryToLeave();
    expect(dialog).toHaveTextContent("It can't be saved yet — it needs a body.");
    expect(screen.queryByRole("button", { name: "Save and leave" })).toBeNull();
  });

  it("stays on the page when saving fails (e.g. a duplicate needs a decision)", async () => {
    const router = setup({ canSave: true, onSave: vi.fn(async () => Promise.reject(new Error("duplicate"))) });
    await tryToLeave();
    await userEvent.click(screen.getByRole("button", { name: "Save and leave" }));
    expect(router.state.location.pathname).toBe("/");
  });

  it("renders nothing outside a data router", () => {
    const { container } = render(
      <MemoryRouter>
        <UnsavedChangesGuard when />
      </MemoryRouter>,
    );
    expect(container).toBeEmptyDOMElement();
  });
});
