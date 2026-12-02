import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { SessionDto, TimerState } from "@/lib/ipc/timer";
import { liveSeconds } from "@/lib/ipc/timer";
import { formatClock, formatDuration } from "@/lib/format";

let state: TimerState = { session: null, snapshotAt: 0 };
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async (cmd: string) => (cmd === "timer_state" ? state : null)) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { TimerPill } from "./TimerPill";
import { TooltipProvider } from "@/components/ui/overlay";

function session(over: Partial<SessionDto> = {}): SessionDto {
  return {
    id: "s1",
    title: "Recall rules",
    courseId: "c1",
    courseCode: "FIN 301",
    courseTitle: "Corporate Finance",
    courseColor: "ink",
    chapterId: null,
    chapterName: null,
    topicId: null,
    topicTitle: null,
    assignmentId: null,
    taskId: null,
    plannedBlockId: null,
    activity: "active_recall",
    notes: "",
    focusGoal: "",
    state: "running",
    origin: "timer",
    timezone: "UTC",
    startedAt: 0,
    endedAt: null,
    netS: 3725,
    pausedS: 0,
    revision: 1,
    edited: false,
    pauses: [],
    gaps: [],
    segments: [],
    ...over,
  };
}

function renderPill() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <TooltipProvider>
        <MemoryRouter>
          <TimerPill />
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  );
}

describe("timer display derivation", () => {
  it("adds live seconds only while running, from the backend snapshot", () => {
    const running: TimerState = { session: session({ netS: 100 }), snapshotAt: 1_000_000 };
    expect(liveSeconds(running, 1_000_000 + 5_400)).toBe(105);
    const paused: TimerState = { session: session({ netS: 100, state: "paused" }), snapshotAt: 1_000_000 };
    expect(liveSeconds(paused, 1_000_000 + 60_000)).toBe(100);
    expect(liveSeconds({ session: null, snapshotAt: 0 }, 99)).toBe(0);
  });

  it("formats H:MM:SS and never shows 0 min for short sessions", () => {
    expect(formatClock(3725)).toEqual({ main: "1:02", seconds: "05" });
    expect(formatDuration(9)).toBe("< 1 min");
    expect(formatDuration(0)).toBe("0 min");
  });
});

describe("TimerPill states", () => {
  it("idle shows Start timer", async () => {
    state = { session: null, snapshotAt: Date.now() };
    renderPill();
    expect(await screen.findByRole("button", { name: "Start timer" })).toBeVisible();
  });

  it("running announces elapsed time and course in its accessible name", async () => {
    state = { session: session(), snapshotAt: Date.now() };
    renderPill();
    const pill = await screen.findByRole("button", { name: /Timer running, 1 hour 2 minutes, Corporate Finance/ });
    expect(pill).toBeVisible();
    expect(pill.textContent).toContain("1:02");
  });

  it("paused is labelled paused", async () => {
    state = { session: session({ state: "paused" }), snapshotAt: Date.now() };
    renderPill();
    expect(await screen.findByRole("button", { name: /Timer paused/ })).toBeVisible();
  });

  it("a pending uncertain gap marks the pill as needing review", async () => {
    state = {
      session: session({ gaps: [{ id: "g1", start: 0, end: 3_600_000, reason: "suspended", resolution: "pending" }] }),
      snapshotAt: Date.now(),
    };
    renderPill();
    expect(await screen.findByRole("button", { name: /needs review/ })).toBeVisible();
  });
});
