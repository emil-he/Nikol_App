import * as React from "react";
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, Link, MemoryRouter, RouterProvider } from "react-router-dom";
import { UnsavedChangesGuard } from "./UnsavedChangesGuard";

function Editor() {
  const [dirty, setDirty] = React.useState(false);
  return (
    <div>
      <button onClick={() => setDirty(true)}>Type something</button>
      <Link to="/elsewhere">Go elsewhere</Link>
      <UnsavedChangesGuard when={dirty} what="this entry" />
    </div>
  );
}

function setup() {
  const router = createMemoryRouter(
    [
      { path: "/", element: <Editor /> },
      { path: "/elsewhere", element: <p>Elsewhere page</p> },
    ],
    { initialEntries: ["/"] },
  );
  render(<RouterProvider router={router} />);
  return router;
}

describe("UnsavedChangesGuard", () => {
  it("lets navigation through when nothing is dirty", async () => {
    setup();
    await userEvent.click(screen.getByText("Go elsewhere"));
    expect(await screen.findByText("Elsewhere page")).toBeInTheDocument();
  });

  it("asks before leaving with unsaved edits; Keep editing stays, Discard leaves", async () => {
    const router = setup();
    await userEvent.click(screen.getByText("Type something"));
    await userEvent.click(screen.getByText("Go elsewhere"));
    expect(await screen.findByRole("dialog", { name: "Discard unsaved changes?" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Keep editing" }));
    expect(router.state.location.pathname).toBe("/");
    await userEvent.click(screen.getByText("Go elsewhere"));
    await userEvent.click(await screen.findByRole("button", { name: "Discard changes" }));
    expect(await screen.findByText("Elsewhere page")).toBeInTheDocument();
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
