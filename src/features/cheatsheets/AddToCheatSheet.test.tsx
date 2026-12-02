import * as React from "react";
import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";

const calls: { cmd: string; args: unknown }[] = [];
const draft = (mode: string) => ({
  courseId: "c1",
  chapterId: null,
  topicId: null,
  category: "definition",
  title: "What is WACC?",
  bodyHtml: mode === "placeholder" ? "<blockquote><p>What is WACC?</p></blockquote>" : "<p>answer</p>",
  sources: [],
  origin: mode === "placeholder" ? "question_placeholder" : "correct_answer",
  originQuestionId: "q1",
  originAttemptId: null,
  originMessageId: null,
  isDemo: false,
  requiresPreview: false,
  provider: null,
});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string, args: Record<string, unknown>) => {
    calls.push({ cmd, args });
    if (cmd === "cheat_entry_lookup") return null;
    if (cmd === "cheat_sheet_list") return [];
    if (cmd === "cheat_entry_draft") return draft((args.source as { mode: string }).mode);
    if (cmd === "cheat_entry_save") return { status: "created", entry: { id: "e1", title: "What is WACC?" }, existing: null };
    throw new Error(`unexpected ${cmd}`);
  }),
}));

import { AddToCheatSheetButton } from "./AddToCheatSheet";
import { TooltipProvider } from "@/components/ui/overlay";

function wrap(ui: React.ReactElement) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <TooltipProvider>
        <MemoryRouter>{ui}</MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  );
}

describe("AddToCheatSheetButton before feedback", () => {
  beforeEach(() => {
    calls.length = 0;
  });

  it("saves a question-only placeholder by default and never asks for the answer", async () => {
    const reveal = vi.fn(async () => {});
    wrap(<AddToCheatSheetButton source={{ kind: "question", courseId: "c1", questionId: "q1", attemptId: null, answerVisible: false, onRevealRequest: reveal }} />);
    await userEvent.click(await screen.findByRole("button", { name: /add to cheat sheet/i }));
    expect(screen.getByLabelText(/save the question only/i)).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "cheat_entry_save")).toBe(true));
    const d = calls.find((c) => c.cmd === "cheat_entry_draft")!.args as { source: { mode: string } };
    expect(d.source.mode).toBe("placeholder");
    expect(reveal).not.toHaveBeenCalled();
  });

  it("reveal requires the warning and calls onRevealRequest before building the answer", async () => {
    const order: string[] = [];
    const reveal = vi.fn(async () => {
      order.push("reveal");
    });
    wrap(<AddToCheatSheetButton source={{ kind: "question", courseId: "c1", questionId: "q1", attemptId: null, answerVisible: false, onRevealRequest: reveal }} />);
    await userEvent.click(await screen.findByRole("button", { name: /add to cheat sheet/i }));
    await userEvent.click(screen.getByLabelText(/reveal the answer/i));
    expect(screen.getByText(/count as assisted/i)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "cheat_entry_save")).toBe(true));
    const draftCall = calls.findIndex((c) => c.cmd === "cheat_entry_draft");
    expect(reveal).toHaveBeenCalledOnce();
    expect((calls[draftCall]!.args as { source: { mode: string } }).source.mode).toBe("with_answer");
    expect(order).toEqual(["reveal"]);
  });
});
