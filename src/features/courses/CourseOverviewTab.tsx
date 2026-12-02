import { Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { CalendarClock } from "lucide-react";
import { Card, CardHeader } from "@/components/ui/misc";
import { MASTERY, MasteryDistribution, StatusChip } from "@/components/ui/status";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { distributePercents, formatDateTime, formatDate, formatTime, percent, relativeDays } from "@/lib/format";
import type { Course, MasteryStatus } from "@/lib/ipc/types";
import { useTimezone } from "@/app/appStore";
import { cn } from "@/lib/cn";
import { ResumeRoundCard } from "@/features/practice/ResumeRoundCard";
import { CourseTasksCard } from "@/features/planner/CourseTasksCard";
import { useNow } from "@/lib/useNow";

const ORDER: MasteryStatus[] = ["relearn", "redo", "mastered_revisit", "mastered", "not_tested"];
const SOLID: Record<MasteryStatus, string> = {
  relearn: "bg-status-relearn-solid",
  redo: "bg-status-redo-solid",
  mastered_revisit: "bg-status-revisit-solid",
  mastered: "bg-status-mastered-solid",
  not_tested: "bg-status-not-tested-solid hatch-busy",
};

function StatTile({ label, value, sub }: { label: string; value: string; sub: string }) {
  return (
    <div className="rounded-md border border-line-subtle bg-window px-4 py-3">
      <p className="text-caption text-fg-secondary">{label}</p>
      <p className={cn("mt-0.5 font-display text-stat tabular-nums", value === "N/A" ? "text-fg-tertiary" : "text-fg")}>{value}</p>
      <p className="text-caption font-normal text-fg-tertiary">{sub}</p>
    </div>
  );
}

export function CourseOverviewTab({ course }: { course: Course }) {
  const tz = useTimezone();
  const now = useNow(60_000);
  const summary = useQuery({ queryKey: qk.courses(true), queryFn: () => api.courses.list(true) });
  const chapters = useQuery({ queryKey: qk.chapters(course.id), queryFn: () => api.chapters.list(course.id) });
  const topics = useQuery({ queryKey: qk.topics(course.id), queryFn: () => api.topics.list(course.id) });
  const s = summary.data?.find((c) => c.id === course.id);
  const inScope = (topics.data ?? []).filter((t) => t.inventoryStatus === "confirmed" && t.scope === "in_scope");
  const dist = ORDER.map((st) => ({ st, n: inScope.filter((t) => t.masteryStatus === st).length }));
  const total = inScope.length;
  const pcts = distributePercents(dist.map((d) => d.n));

  return (
    <div className="grid grid-cols-[300px_minmax(0,1fr)] items-start gap-6">
      <Card className="overflow-hidden">
        <CardHeader title="Chapters" />
        {(chapters.data ?? []).length === 0 ? (
          <p className="p-4 text-callout text-fg-secondary">
            No chapters yet.{" "}
            <Link className="text-accent-text hover:underline [cursor:pointer]" to={`/courses/${course.id}/materials`}>
              Add chapters
            </Link>
          </p>
        ) : (
          <ol className="flex flex-col p-1.5">
            {(chapters.data ?? []).map((ch, i) => (
              <li key={ch.id} className="flex min-h-8 items-center gap-2 rounded-sm px-2 py-1 text-callout">
                <span className="w-5 shrink-0 text-caption tabular-nums text-fg-tertiary">{i + 1}</span>
                <span className="min-w-0 flex-1 truncate text-fg">{ch.name}</span>
                <MasteryDistribution counts={ch.statusCounts} />
              </li>
            ))}
          </ol>
        )}
      </Card>
      <div className="flex min-w-0 flex-col gap-6">
        <Card className="p-5">
          {s?.nextAssessment ? (
            <p className="flex items-center gap-2 text-body text-fg">
              <CalendarClock className="size-4 text-fg-secondary" aria-hidden />
              <span>
                Next: <strong className="font-semibold">{s.nextAssessment.title}</strong> ·{" "}
                {s.nextAssessment.dateOnly
                  ? `${formatDate(s.nextAssessment.dueAt - 1, tz)}, due by ${formatTime(s.nextAssessment.dueAt - 60_000, tz)}`
                  : formatDateTime(s.nextAssessment.dueAt, tz)}
                <span className="text-fg-tertiary"> · {relativeDays(s.nextAssessment.dueAt, now, tz)}</span>
              </span>
            </p>
          ) : (
            <p className="text-body text-fg-secondary">
              No upcoming assessment.{" "}
              <Link className="text-accent-text hover:underline [cursor:pointer]" to={`/courses/${course.id}/settings#assessments`}>
                Add one
              </Link>{" "}
              so the planner can schedule revision.
            </p>
          )}
          <div className="mt-4 grid grid-cols-3 gap-3">
            <StatTile label="Reading" value={s && s.chapterCount > 0 ? `${s.chaptersRead}/${s.chapterCount}` : "N/A"} sub="chapters marked read" />
            <StatTile label="Coverage" value={s ? percent(s.assessedTopics, s.confirmedTopics) : "N/A"} sub={s ? `${s.assessedTopics} of ${s.confirmedTopics} topics assessed` : ""} />
            <StatTile label="Mastery" value={s ? percent(s.masteredTopics, s.confirmedTopics) : "N/A"} sub={s ? `${s.masteredTopics} of ${s.confirmedTopics} topics mastered` : ""} />
          </div>
        </Card>
        <Card className="p-5">
          <h2 className="text-title-3 text-fg">Mastery by topic</h2>
          {total === 0 ? (
            <p className="mt-2 text-callout text-fg-secondary">
              No confirmed in-scope topics yet. Confirm the topic inventory in{" "}
              <Link className="text-accent-text hover:underline [cursor:pointer]" to={`/courses/${course.id}/materials`}>
                Chapters & Materials
              </Link>
              .
            </p>
          ) : (
            <>
              <p className="mt-0.5 text-caption font-normal text-fg-tertiary">{total} confirmed in scope</p>
              <div className="mt-3 flex h-3 w-full gap-0.5 overflow-hidden rounded-pill" role="img" aria-label={dist.map((d) => `${MASTERY[d.st].label} ${d.n}`).join(", ")}>
                {dist.filter((d) => d.n > 0).map((d) => (
                  <div key={d.st} className={SOLID[d.st]} style={{ width: `${(d.n / total) * 100}%` }} />
                ))}
              </div>
              <table className="mt-3 w-full text-callout">
                <caption className="sr-only">Topics by mastery status</caption>
                <tbody>
                  {dist.map((d, i) => (
                    <tr key={d.st} className="h-8 border-b border-line-subtle last:border-0">
                      <td>
                        <StatusChip status={d.st} />
                      </td>
                      <td className="text-right tabular-nums text-fg">{d.n}</td>
                      <td className="w-16 text-right tabular-nums text-fg-tertiary">{pcts[i]}%</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
        </Card>
        <ResumeRoundCard courseId={course.id} />
        <CourseTasksCard courseId={course.id} />
      </div>
    </div>
  );
}
