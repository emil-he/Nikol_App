import * as React from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { Button } from "@/components/ui/button";
import { ErrorState, Skeleton, Tabs } from "@/components/ui/misc";
import { Badge, CourseChip } from "@/components/ui/status";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { CourseOverviewTab } from "./CourseOverviewTab";
import { ChaptersTab } from "./ChaptersTab";
import { CourseSettingsTab } from "./CourseSettingsTab";
import { TutorTab } from "@/features/tutor/TutorTab";
import { PracticeTab } from "@/features/practice/PracticeTab";
import { RevisionView } from "@/features/revision/RevisionView";
import { CheatSheetsView } from "@/features/cheatsheets/CheatSheetsView";
import { CourseAnalyticsTab } from "@/features/analytics/CourseAnalyticsTab";

export const WORKSPACE_TABS = [
  { value: "overview", label: "Overview" },
  { value: "materials", label: "Chapters & Materials" },
  { value: "tutor", label: "Tutor" },
  { value: "practice", label: "Practice" },
  { value: "revision", label: "Revision" },
  { value: "cheatsheets", label: "Cheat Sheets" },
  { value: "analytics", label: "Analytics" },
  { value: "settings", label: "Settings" },
] as const;

export function CourseWorkspace() {
  const { courseId = "", tab = "overview" } = useParams();
  const navigate = useNavigate();
  const course = useQuery({ queryKey: qk.course(courseId), queryFn: () => api.courses.get(courseId) });
  const semesters = useQuery({ queryKey: qk.semesters, queryFn: api.semesters.list });

  React.useEffect(() => {
    if (courseId) api.courses.touch(courseId).catch(() => {});
  }, [courseId]);

  // ⌘1–⌘8 switch tabs only while focus is inside the workspace.
  const rootRef = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!rootRef.current?.contains(document.activeElement)) return;
      const mod = document.documentElement.dataset.platform === "macos" ? e.metaKey : e.ctrlKey;
      if (mod && !e.shiftKey && !e.altKey && /^[1-8]$/.test(e.key)) {
        e.preventDefault();
        e.stopImmediatePropagation();
        navigate(`/courses/${courseId}/${WORKSPACE_TABS[Number(e.key) - 1]!.value}`);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [courseId, navigate]);

  if (course.isError) return <ErrorState error={course.error} onRetry={() => course.refetch()} />;
  if (!course.data)
    return (
      <Page>
        <Skeleton className="mt-6 h-10 w-80" />
        <Skeleton className="mt-6 h-64" />
      </Page>
    );
  const c = course.data;
  const semester = semesters.data?.find((s) => s.id === c.semesterId);
  const fluid = tab === "tutor" || tab === "materials";

  return (
    <div ref={rootRef} className="h-full" data-course={c.color}>
      <ToolbarSlot
        title={
          <span className="flex items-center gap-1.5 text-title-3">
            <Link to="/courses" className="font-normal text-fg-secondary hover:text-fg [cursor:default]">
              Courses
            </Link>
            <span className="text-fg-tertiary">›</span>
            <span>{c.code}</span>
          </span>
        }
      />
      <Page width={fluid ? "fluid" : "wide"} className={fluid ? "max-w-[1400px]" : undefined}>
        <header className="pt-2">
          <div className="flex flex-wrap items-center gap-3">
            <CourseChip color={c.color} code={c.code} archived={!!c.archivedAt} />
            <h1 className="min-w-0 font-display text-title-1 text-fg">{c.title}</h1>
            {c.archivedAt && <Badge>Archived — read-only for planning</Badge>}
            {tab !== "practice" && (
              <Button variant="primary" className="ml-auto" onClick={() => navigate(`/courses/${c.id}/practice`)}>
                Practice
              </Button>
            )}
          </div>
          {[semester?.label, c.professor, c.targetGrade].some(Boolean) && (
            <p className="mt-1 text-body text-fg-secondary">{[semester?.label, c.professor, c.targetGrade ? `Target ${c.targetGrade}` : null].filter(Boolean).join(" · ")}</p>
          )}
        </header>
        <Tabs
          className="-ml-3 mt-4"
          value={tab}
          onValueChange={(v) => navigate(`/courses/${c.id}/${v}`)}
          items={WORKSPACE_TABS.map((t) => ({ value: t.value, label: t.label }))}
        />
        <div className="pt-6">
          {tab === "overview" && <CourseOverviewTab course={c} />}
          {tab === "materials" && <ChaptersTab course={c} />}
          {tab === "tutor" && <TutorTab course={c} />}
          {tab === "practice" && <PracticeTab course={c} />}
          {tab === "revision" && <RevisionView courseId={c.id} />}
          {tab === "cheatsheets" && <CheatSheetsView courseId={c.id} />}
          {tab === "analytics" && <CourseAnalyticsTab course={c} />}
          {tab === "settings" && <CourseSettingsTab course={c} />}
        </div>
      </Page>
    </div>
  );
}
