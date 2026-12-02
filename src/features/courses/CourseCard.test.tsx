import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import type { CourseSummary } from "@/lib/ipc/types";
import { CourseCard } from "./CourseCard";
import { TooltipProvider } from "@/components/ui/overlay";

function course(over: Partial<CourseSummary> = {}): CourseSummary {
  return {
    id: "c1",
    code: "STA 110",
    title: "Introductory Statistics",
    color: "pine",
    semesterId: null,
    semesterLabel: "Spring 2027",
    pinned: false,
    archived: false,
    isExample: false,
    chapterCount: 8,
    chaptersRead: 0,
    confirmedTopics: 0,
    assessedTopics: 0,
    masteredTopics: 0,
    nextAssessment: null,
    lastOpenedAt: null,
    createdAt: 0,
    ...over,
  };
}

function renderCard(c: CourseSummary) {
  return render(
    <TooltipProvider>
      <MemoryRouter>
        <CourseCard course={c} now={0} onPin={vi.fn()} onArchive={vi.fn()} onEdit={vi.fn()} />
      </MemoryRouter>
    </TooltipProvider>,
  );
}

describe("CourseCard meters (honest numbers, design §6.2)", () => {
  it("shows N/A — never 0% — when there are no confirmed topics, and explains why", () => {
    renderCard(course());
    const meters = screen.getAllByRole("meter");
    expect(meters).toHaveLength(3);
    const coverage = screen.getByRole("meter", { name: /Coverage not available/ });
    expect(coverage).not.toHaveAttribute("aria-valuenow");
    expect(screen.getByRole("meter", { name: /Mastery not available/ })).toBeInTheDocument();
    expect(screen.getAllByText("N/A")).toHaveLength(2);
    expect(document.body.textContent).not.toContain("0%");
    // Reading has a denominator (8 chapters), so it shows 0/8, not N/A.
    expect(screen.getByRole("meter", { name: /Reading 0\/8, 0 of 8/ })).toHaveAttribute("aria-valuenow", "0");
  });

  it("reports values with their denominators", () => {
    renderCard(course({ chaptersRead: 7, chapterCount: 12, confirmedTopics: 50, assessedTopics: 19, masteredTopics: 6 }));
    expect(screen.getByRole("meter", { name: "Coverage 38%, 19 of 50" })).toHaveAttribute("aria-valuemax", "50");
    expect(screen.getByRole("meter", { name: "Mastery 12%, 6 of 50" })).toHaveAttribute("aria-valuenow", "6");
    expect(screen.getByText("7/12")).toBeInTheDocument();
  });

  it("is one link plus a separately focusable overflow menu", () => {
    renderCard(course({ archived: true }));
    const article = screen.getByRole("article");
    expect(within(article).getByRole("link", { name: "Introductory Statistics" })).toHaveAttribute("href", "/courses/c1");
    expect(within(article).getByRole("button", { name: "Actions for STA 110" })).toBeInTheDocument();
    expect(within(article).getByText("Archived")).toBeInTheDocument();
  });
});
