import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { Library, NotebookPen } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { Button } from "@/components/ui/button";
import { EmptyState, ErrorState, Skeleton } from "@/components/ui/misc";
import { CourseDot } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { cheatApi, cheatKeys } from "@/lib/ipc/cheatsheets";
import type { ColorKey } from "@/lib/ipc/types";
import { CheatSheetsView } from "./CheatSheetsView";

/** Global Cheat Sheets route: pick a course, then the same view as the course tab. */
export function CheatSheetsPage() {
  const navigate = useNavigate();
  const courses = useQuery({ queryKey: qk.courses(false), queryFn: () => api.courses.list(false) });
  const sheets = useQuery({ queryKey: cheatKeys.sheets(null), queryFn: () => cheatApi.sheets(null) });
  const ordered = React.useMemo(
    () => [...(courses.data ?? [])].sort((a, b) => (b.lastOpenedAt ?? b.createdAt) - (a.lastOpenedAt ?? a.createdAt)),
    [courses.data],
  );
  const [courseId, setCourseId] = React.useState<string | null>(null);
  const active = courseId ?? ordered[0]?.id ?? null;
  const countFor = (id: string) => (sheets.data ?? []).filter((s) => s.courseId === id).reduce((n, s) => n + s.entryCount, 0);

  return (
    <Page>
      <ToolbarSlot title="Cheat Sheets" />
      {courses.isError ? (
        <ErrorState error={courses.error} onRetry={() => courses.refetch()} />
      ) : courses.isLoading ? (
        <Skeleton className="mt-6 h-40" />
      ) : ordered.length === 0 ? (
        <EmptyState
          icon={NotebookPen}
          title="No cheat sheets yet"
          action={
            <Button variant="primary" icon={<Library />} onClick={() => navigate("/courses")}>
              Go to courses
            </Button>
          }
        >
          Every course has its own cheat sheet. Add a course to start one.
        </EmptyState>
      ) : (
        <>
          <div role="tablist" aria-label="Course" className="chrome -ml-1 mb-5 flex flex-wrap gap-1.5 pt-2">
            {ordered.map((c) => {
              const on = c.id === active;
              return (
                <button
                  key={c.id}
                  role="tab"
                  aria-selected={on}
                  onClick={() => setCourseId(c.id)}
                  data-course={c.color as ColorKey}
                  className={cn(
                    "flex h-8 items-center gap-2 rounded-pill border px-3 text-callout focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus",
                    on
                      ? "border-course-tint-border bg-course-tint font-medium text-fg"
                      : countFor(c.id) === 0
                        ? "border-line text-fg-tertiary hover:border-line-strong hover:text-fg"
                        : "border-line text-fg-secondary hover:border-line-strong hover:text-fg",
                  )}
                >
                  <CourseDot color={c.color} />
                  <span className="font-semibold">{c.code}</span>
                  <span className="text-caption tabular-nums text-fg-tertiary">{countFor(c.id)}</span>
                </button>
              );
            })}
          </div>
          {active && <CheatSheetsView key={active} courseId={active} />}
        </>
      )}
    </Page>
  );
}
