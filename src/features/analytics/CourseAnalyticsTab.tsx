import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardHeader, ErrorState, Segmented, Skeleton } from "@/components/ui/misc";
import { Banner } from "@/components/ui/status";
import { useTimezone } from "@/app/appStore";
import { formatDuration, plural } from "@/lib/format";
import { periodLabel } from "@/lib/dates";
import { analyticsApi, shiftAnchor, type RangeKind, type RangeSpec } from "@/lib/ipc/analytics";
import { timerKeys } from "@/lib/ipc/timer";
import type { Course } from "@/lib/ipc/types";
import { todayIn } from "@/lib/zoned";
import { BucketBars, DailyChart } from "./charts";
import { PlannedVsActualCard, Stat } from "./AnalyticsPage";
import { LearningSection } from "./LearningSection";
import { RemoveExampleButton } from "@/features/courses/ExampleCourse";

type Kind = Extract<RangeKind, "week" | "month" | "semester">;

/** Course › Analytics: this course's study time (by chapter, daily, planned vs actual) and learning. */
export function CourseAnalyticsTab({ course }: { course: Course }) {
  const tz = useTimezone();
  const [kind, setKind] = React.useState<Kind>("week");
  const [anchor, setAnchor] = React.useState(() => todayIn(tz));
  const spec: RangeSpec =
    kind === "semester" ? { kind, semesterId: course.semesterId, courseId: course.id, includeArchived: true } : { kind, anchor, courseId: course.id, includeArchived: true };
  const q = useQuery({
    queryKey: [...timerKeys.analytics, spec],
    queryFn: () => analyticsApi.time(spec),
    enabled: kind !== "semester" || !!course.semesterId,
    retry: false,
  });
  const d = q.data;
  return (
    <div className="flex flex-col gap-8">
      {course.isExample && (
        <Banner tone="info" title="Example course" actions={<RemoveExampleButton />}>
          Figures here come from the synthetic example course and are kept out of your overall analytics.
        </Banner>
      )}
      <section aria-labelledby="course-time" className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center gap-3">
          <h2 id="course-time" className="text-title-2 text-fg">
            Study time
          </h2>
          <Segmented<Kind>
            label="Range"
            value={kind}
            onChange={setKind}
            options={[
              { value: "week", label: "Week" },
              { value: "month", label: "Month" },
              { value: "semester", label: "Semester" },
            ]}
          />
          {kind !== "semester" && (
            <div className="flex items-center gap-1">
              <Button size="icon-sm" variant="ghost" aria-label="Previous period" onClick={() => setAnchor(shiftAnchor(anchor, kind, -1))}>
                <ChevronLeft />
              </Button>
              <span className="min-w-44 text-center text-callout font-medium tabular-nums text-fg">{d?.range ? periodLabel(d.range) : " "}</span>
              <Button size="icon-sm" variant="ghost" aria-label="Next period" onClick={() => setAnchor(shiftAnchor(anchor, kind, 1))}>
                <ChevronRight />
              </Button>
            </div>
          )}
        </div>
        {kind === "semester" && !course.semesterId ? (
          <p className="text-callout text-fg-secondary">This course has no semester. Set one in Course › Settings to see semester totals.</p>
        ) : q.isError ? (
          <ErrorState error={q.error} onRetry={() => q.refetch()} className="pt-4" />
        ) : !d ? (
          <Skeleton className="h-40" />
        ) : d.totalS === 0 && !d.plannedVsActual.hasPlan ? (
          <p className="text-callout text-fg-secondary">No study time logged for {course.code} in this period.</p>
        ) : (
          <>
            <div className="grid grid-cols-3 gap-3">
              <Stat label="Logged" value={formatDuration(d.totalS)} sub={plural(d.sessionCount, "session")} />
              <Stat label="Planned" value={d.plannedVsActual.hasPlan ? formatDuration(d.plannedVsActual.plannedS) : "N/A"} sub={d.plannedVsActual.hasPlan ? plural(d.plannedVsActual.blockCount, "block") : "No planned blocks"} muted={!d.plannedVsActual.hasPlan} />
              <Stat label="Chapters with time" value={String(d.byChapter.length)} sub="time without a chapter isn't split out" />
            </div>
            <Card>
              <CardHeader title="Daily" />
              <div className="p-5">
                <DailyChart data={d} />
              </div>
            </Card>
            <div className="grid gap-4 lg:grid-cols-2">
              <Card>
                <CardHeader title="Hours by chapter" />
                <div className="p-5">
                  {d.byChapter.length === 0 ? (
                    <p className="text-callout text-fg-secondary">No sessions were attributed to a chapter in this period.</p>
                  ) : (
                    <BucketBars rows={d.byChapter} caption={`Hours by chapter, ${course.code}`} keyLabel="Chapter" />
                  )}
                </div>
              </Card>
              <PlannedVsActualCard data={d} />
            </div>
          </>
        )}
      </section>
      <LearningSection courseId={course.id} />
    </div>
  );
}
