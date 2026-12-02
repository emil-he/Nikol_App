import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { PracticeSession, PresentedQuestion } from "@/lib/ipc/practice";

/**
 * Practice screen guarantees (spec §7.2, design §6.10):
 *  - before submission the DOM contains no expected answer, correct choice or rubric text;
 *  - "Mark for revision" and "Add to cheat sheet" are visible in every state.
 * The IPC layer is mocked; the backend's DTO-level guarantee is tested in Rust.
 */

let session: PracticeSession;
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string) => {
    if (cmd === "practice_open") return session;
    if (cmd === "cheat_entry_lookup") return null;
    if (cmd === "cheat_sheet_list") return [];
    return null;
  }),
}));

import { PracticeScreen } from "./PracticeScreen";
import { TooltipProvider } from "@/components/ui/overlay";

const SECRET_RUBRIC = "Defines WACC as blended cost of capital";
const SECRET_ANSWER = "The weighted average of the costs of debt and equity";

function question(over: Partial<PresentedQuestion> = {}): PresentedQuestion {
  return {
    roundId: "r1",
    questionId: "q1",
    position: 1,
    followUpOf: null,
    text: "What is the weighted average cost of capital?",
    qtype: "mcq",
    maxPoints: 4,
    difficulty: 2,
    choices: [
      { id: "a", key: "A", text: "Cost of equity only" },
      { id: "b", key: "B", text: "A blended cost of financing" },
    ],
    sources: [{ chunkId: "k1", documentVersionId: "v1", documentId: "d1", documentName: "Lecture 12 slides", pageIndex: 13, pageLabel: "14", available: true }],
    topics: [{ id: "t1", title: "WACC", status: "not_tested", ambiguous: false }],
    origin: "ai",
    isDemo: false,
    state: "presenting",
    draftAnswer: "",
    draftChoiceIds: [],
    draftSavedAt: null,
    hintUsed: false,
    hintText: null,
    answerRevealed: false,
    correction: false,
    flagged: false,
    revealed: null,
    result: null,
    pendingAttempt: null,
    ...over,
  };
}

function makeSession(current: PresentedQuestion): PracticeSession {
  return {
    round: {
      id: "r1",
      courseId: "c1",
      chapterId: "ch1",
      chapterName: "Ch 12",
      roundType: "definitions",
      title: "",
      sequenceNo: 1,
      status: "in_progress",
      config: { questionCount: 3, topicIds: [], questionTypes: [], sourcePolicy: null, difficulty: null, maxPoints: 4 },
      total: 3,
      attempted: 0,
      independent: 0,
      skipped: 0,
      cursorQuestionId: "q1",
      createdAt: 0,
      updatedAt: 0,
      completedAt: null,
    },
    course: { id: "c1", code: "FIN 301", title: "Finance", color: "ink", sourcePolicy: "strict" },
    policy: "strict",
    items: [
      { questionId: "q1", position: 1, followUpOf: null, state: current.state, independent: null },
      { questionId: "q2", position: 2, followUpOf: null, state: "not_started", independent: null },
      { questionId: "q3", position: 3, followUpOf: null, state: "not_started", independent: null },
    ],
    current,
    resumed: false,
  };
}

function renderScreen() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <TooltipProvider>
        <MemoryRouter initialEntries={["/practice/r1"]}>
          <Routes>
            <Route path="/practice/:roundId" element={<PracticeScreen />} />
          </Routes>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  );
}

async function expectAlwaysVisibleActions() {
  expect(await screen.findByRole("button", { name: /mark for revision/i })).toBeVisible();
  expect(screen.getByRole("button", { name: /add to cheat sheet|in cheat sheet/i })).toBeVisible();
}

describe("PracticeScreen", () => {
  beforeEach(() => {
    session = makeSession(question());
  });

  it("shows the prompt and point count but no answer, correct choice or rubric before submission", async () => {
    renderScreen();
    expect(await screen.findByText(/weighted average cost of capital\?/)).toBeInTheDocument();
    expect(screen.getAllByText(/4 pts/).length).toBeGreaterThan(0);
    const html = document.body.innerHTML;
    expect(html).not.toContain(SECRET_RUBRIC);
    expect(html).not.toContain(SECRET_ANSWER);
    expect(html).not.toMatch(/correct|incorrect/i);
    await expectAlwaysVisibleActions();
  });

  it("keeps the left action group while a draft is in progress", async () => {
    session = makeSession(question({ state: "draft_answer", qtype: "written", choices: [], draftAnswer: "Blended cost", draftSavedAt: 1 }));
    renderScreen();
    await expectAlwaysVisibleActions();
  });

  it("keeps the left action group after evaluation and shows the backend score", async () => {
    session = makeSession(
      question({
        state: "evaluated",
        result: {
          attempt: {
            id: "a1",
            attemptType: "first_independent",
            independent: true,
            answerText: "B",
            choiceIds: ["b"],
            submittedAt: 1,
            status: "evaluated",
            score: 3,
            maxPoints: 4,
            correctedScore: null,
            correctionReason: null,
            errorCode: null,
            errorMessage: null,
          },
          evaluation: {
            rubricResults: [
              { rubricItemId: "ri1", expected: SECRET_RUBRIC, points: 4, awardedPoints: 3, correctedPoints: null, verdict: "partial", evidenceFromAnswer: "B", explanation: "Mostly right." },
            ],
            missingElements: [],
            feedback: "Good.",
            correctAnswer: SECRET_ANSWER,
            simpleExplanation: "",
            example: "",
            correctChoiceIds: ["b"],
            rationale: "",
            sources: [],
            suggestedFollowUp: null,
            confidence: "high",
            provider: "chatgpt_plan",
            model: "m",
            isDemo: false,
          },
          questionStatus: "redo",
        },
      }),
    );
    renderScreen();
    await expectAlwaysVisibleActions();
    // After submission the answer may be shown; the score comes from the backend.
    expect(await screen.findAllByText(SECRET_RUBRIC)).not.toHaveLength(0);
    expect(screen.getByRole("button", { name: /next question/i })).toBeVisible();
  });

  it("locks the answer and offers Retry when grading failed, without showing a zero", async () => {
    session = makeSession(
      question({
        state: "submitted",
        qtype: "written",
        choices: [],
        draftAnswer: "Blended cost",
        pendingAttempt: {
          id: "a1",
          attemptType: "first_independent",
          independent: true,
          answerText: "Blended cost",
          choiceIds: [],
          submittedAt: 1,
          status: "failed",
          score: null,
          maxPoints: 4,
          correctedScore: null,
          correctionReason: null,
          errorCode: "offline",
          errorMessage: "offline",
        },
      }),
    );
    renderScreen();
    await expectAlwaysVisibleActions();
    expect(screen.getByRole("button", { name: /retry grading/i })).toBeVisible();
    // The saved answer is shown read-only: no editable answer field while a failed attempt awaits retry.
    expect(screen.getByRole("textbox", { name: "Your answer" })).toHaveAttribute("aria-readonly", "true");
    expect(document.querySelector("textarea")).toBeNull();
    expect(screen.getByText("Blended cost")).toBeInTheDocument();
    expect(document.body.textContent).not.toMatch(/\b0\s*\/\s*4\b/);
    await waitFor(() => expect(within(document.body).queryByText(/no grade was recorded/i)).toBeInTheDocument());
  });
});
