import { Link, useNavigate } from "react-router-dom";
import { useMutation, useQuery } from "@tanstack/react-query";
import { CircleCheck, ClipboardList, Flag, FlaskConical, ListPlus, Play, Plus, SkipForward, Sunrise, TriangleAlert } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { useApp, useTimezone } from "@/app/appStore";
import { Button } from "@/components/ui/button";
import { Card, CardHeader, EmptyState, Skeleton } from "@/components/ui/misc";
import { Banner, CourseChip, CourseDot, StatusChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { fmtLongDate, fmtTimeRange } from "@/lib/dates";
import { formatDuration, plural, relativeDays } from "@/lib/format";
import { insightKeys, insightsApi } from "@/lib/ipc/insights";
import { planKeys, plannerApi, type BlockView } from "@/lib/ipc/planner";
import { revisionApi, revisionKeys } from "@/lib/ipc/revision";
import { practiceApi } from "@/lib/ipc/practice";
import { analyticsApi } from "@/lib/ipc/analytics";
import { pendingGaps, timerKeys } from "@/lib/ipc/timer";
import { useNow } from "@/lib/useNow";
import { cn } from "@/lib/cn";
import { DailyChart } from "@/features/analytics/charts";
import { GapBanner } from "@/features/timer/GapBanner";
import { useTimerActions, useTimerState } from "@/features/timer/useTimer";
import { DueText, errMsg } from "@/features/planner/shared";
import { todayIn } from "@/lib/zoned";
import { actionableBlockId, buildRevisionSummary, todayHeadline } from "./derive";

const DEADLINE_WINDOW_DAYS = 14;

function TodayPlan({ blocks, tz, now }: { blocks: BlockView[]; tz: string; now: number }) {
  const navigate = useNavigate();
  const { data: timer } = useTimerState();
  const actions = useTimerActions();
  const status = useQuery({ queryKey: planKeys.status, queryFn: plannerApi.planner.status });
  const visible = blocks.filter((b) => b.state !== "skipped");
  const actionable = actionableBlockId(visible, now);
  const running = timer?.session;
  const plannedS = visible.reduce((n, b) => n + (b.end - b.start) / 1000, 0);
  const doneS = visible.filter((b) => b.state === "completed").reduce((n, b) => n + (b.end - b.start) / 1000, 0);
  const suggestions = status.data?.suggestionCount ?? 0;
  return (
    <Card>
      <CardHeader
        title={
          <span className="flex items-baseline gap-2">
            Today's plan
            {visible.length > 0 && <span className="text-caption font-normal tabular-nums text-fg-tertiary">{`${formatDuration(plannedS)} planned · ${formatDuration(doneS)} done`}</span>}
          </span>
        }
        actions={
          <Button size="sm" variant="ghost" onClick={() => navigate("/planner")}>
            Open planner
          </Button>
        }
      />
      {visible.length === 0 ? (
        <div className="flex flex-col items-start gap-3 p-5 text-callout text-fg-secondary">
          <p>{status.data?.appliedPlanId ? "Nothing planned today." : "No plan yet."}</p>
          {suggestions > 0 ? (
            <Button size="sm" variant="secondary" icon={<ListPlus />} onClick={() => navigate("/planner?suggestions=1")}>
              Review {plural(suggestions, "suggested task")}
            </Button>
          ) : (
            !status.data?.appliedPlanId && (
              <p>
                <Link to="/planner" className="text-accent-text hover:underline [cursor:pointer]">
                  Generate a plan
                </Link>{" "}
                once you have deadlines and tasks.
              </p>
            )
          )}
        </div>
      ) : (
        <ul className="divide-y divide-line-subtle">
          {visible.map((b) => {
            const isRunning = !!running && running.plannedBlockId === b.id;
            return (
              <li key={b.id} className="flex items-start gap-3 px-5 py-2.5">
                <span className="w-28 shrink-0 pt-0.5 text-caption tabular-nums text-fg-secondary">{fmtTimeRange(b.start, b.end, tz)}</span>
                <button
                  type="button"
                  onClick={() => navigate("/planner")}
                  className={cn(
                    "min-w-0 flex-1 text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus",
                    b.state === "completed" || b.state === "missed" ? "text-fg-secondary" : "text-fg",
                  )}
                >
                  {b.courseCode && b.courseColor && (
                    <span className="mr-1.5 inline-flex items-center gap-1 text-caption font-semibold" data-course={b.courseColor}>
                      <CourseDot color={b.courseColor} />
                      <span className="text-course">{b.courseCode}</span>
                    </span>
                  )}
                  <span className="line-clamp-2 text-callout">{b.title}</span>
                </button>
                <span className="shrink-0">
                  {b.state === "completed" ? (
                    <span className="flex items-center gap-1 text-caption text-success-fg">
                      <CircleCheck className="size-3.5" aria-hidden /> Done
                    </span>
                  ) : b.state === "missed" ? (
                    <span className="flex items-center gap-1 text-caption text-fg-tertiary">
                      <SkipForward className="size-3.5" aria-hidden /> Missed
                    </span>
                  ) : isRunning ? (
                    <span className="text-caption text-accent-text">Running</span>
                  ) : b.id === actionable && !running ? (
                    <Button
                      size="sm"
                      variant="secondary"
                      icon={<Play />}
                      loading={actions.start.isPending}
                      onClick={() => actions.start.mutate({ title: b.title, courseId: b.courseId, taskId: b.taskId, plannedBlockId: b.id, activity: "other" })}
                    >
                      Start
                    </Button>
                  ) : null}
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </Card>
  );
}

function Deadlines({ from, to, tz, now }: { from: number; to: number; tz: string; now: number }) {
  const cutoff = useApp((s) => s.settings?.preferences.schedule.dateOnlyCutoffMinute ?? 1439);
  const view = useQuery({ queryKey: planKeys.view(from, to), queryFn: () => plannerApi.planner.view(from, to) });
  const deadlines = view.data?.deadlines ?? [];
  return (
    <Card>
      <CardHeader title="Deadlines" />
      {!view.data ? (
        <Skeleton className="m-5 h-20" />
      ) : deadlines.length === 0 ? (
        <p className="p-5 text-callout text-fg-secondary">No deadlines in the next {DEADLINE_WINDOW_DAYS} days.</p>
      ) : (
        <ul className="divide-y divide-line-subtle">
          {deadlines.map((d) => (
            <li key={`${d.kind}-${d.id}`} className="flex items-start gap-3 px-5 py-2.5">
              {d.kind === "assessment" ? (
                <Flag className="mt-0.5 size-4 shrink-0 text-danger-fg" aria-label="Assessment" />
              ) : (
                <ClipboardList className="mt-0.5 size-4 shrink-0 text-warning-fg" aria-label="Assignment" />
              )}
              <div className="min-w-0 flex-1">
                <p className="flex items-center gap-2 text-callout text-fg">
                  <CourseChip color={d.courseColor} code={d.courseCode} />
                  <span className="truncate font-medium">{d.title}</span>
                </p>
                <p className="mt-0.5 text-caption font-normal text-fg-secondary">
                  <DueText dueAt={d.dueAt} dateOnly={d.dateOnly} cutoffMinute={d.dateOnly ? cutoff : null} tz={tz} />
                  <span className="text-fg-tertiary"> · {relativeDays(d.dueAt - (d.dateOnly ? 1 : 0), now, tz)}</span>
                </p>
              </div>
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

function DueForRevision({ now }: { now: number }) {
  const navigate = useNavigate();
  const filter = { dueBefore: now };
  const rows = useQuery({ queryKey: revisionKeys.list(filter), queryFn: () => revisionApi.list(filter) });
  const workload = useQuery({ queryKey: revisionKeys.workload(null), queryFn: () => revisionApi.workload(null) });
  const summary = buildRevisionSummary(rows.data ?? [], now);
  const single = summary.byCourse.length === 1 ? summary.byCourse[0]! : null;
  const start = useMutation({
    mutationFn: (g: { courseId: string; itemIds: string[] }) => practiceApi.createReview(g.courseId, g.itemIds),
    onSuccess: (roundId) => navigate(`/practice/${roundId}`),
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <Card>
      <CardHeader
        title={
          single ? (
            <span className="flex items-center gap-2">
              Due for revision <CourseChip color={single.courseColor} code={single.courseCode} />
            </span>
          ) : (
            "Due for revision"
          )
        }
        actions={
          <Button size="sm" variant="ghost" onClick={() => navigate("/revision")}>
            Open revision
          </Button>
        }
      />
      {!rows.data ? (
        <Skeleton className="m-5 h-20" />
      ) : summary.due.length === 0 ? (
        <p className="p-5 text-callout text-fg-secondary">
          Nothing due for revision.
          {(workload.data?.dueNext7Days ?? 0) > 0 && ` ${plural(workload.data!.dueNext7Days, "item")} come due in the next 7 days.`}
        </p>
      ) : (
        <>
          <p className="px-5 pt-3 text-caption font-normal text-fg-tertiary">
            {plural(summary.due.length, "item")} due now{summary.overdue > 0 ? ` · ${summary.overdue} overdue by more than a day` : ""}
          </p>
          <ul className="divide-y divide-line-subtle">
            {summary.due.slice(0, 5).map((r) => (
              <li key={r.id} className="flex items-center gap-3 px-5 py-2">
                <StatusChip status={r.status} ambiguous={r.ambiguous} />
                <span className="min-w-0 flex-1 truncate text-callout text-fg">{r.topicTitle ?? r.questionText ?? "Question"}</span>
                {!single && <CourseChip color={r.courseColor} code={r.courseCode} />}
              </li>
            ))}
          </ul>
          <div className="flex flex-wrap items-center justify-end gap-2 border-t border-line-subtle px-5 py-3">
            {summary.due.length > 5 && <span className="mr-auto text-caption font-normal text-fg-tertiary">and {summary.due.length - 5} more</span>}
            {summary.byCourse.slice(0, 3).map((g) => (
              <Button key={g.courseId} size="sm" variant="secondary" loading={start.isPending && start.variables?.courseId === g.courseId} onClick={() => start.mutate(g)}>
                {single ? "Start review round" : `Review ${g.courseCode} · ${g.itemIds.length}`}
              </Button>
            ))}
          </div>
        </>
      )}
    </Card>
  );
}

function WeekTime() {
  const q = useQuery({ queryKey: [...timerKeys.analytics, { kind: "week", dashboard: true }], queryFn: () => analyticsApi.time({ kind: "week", includeArchived: true }) });
  const d = q.data;
  if (!d || (d.totalS === 0 && !d.plannedVsActual.hasPlan)) {
    return (
      <Card>
        <CardHeader title="Study time this week" />
        <div className="p-5">
          {!d ? <Skeleton className="h-32" /> : <p className="text-callout text-fg-secondary">No study time logged this week. Start the timer from anywhere — sessions show up here.</p>}
        </div>
      </Card>
    );
  }
  return (
    <DailyChart
      data={d}
      title="Study time this week"
      summary={
        <>
          <p className="font-display text-stat tabular-nums text-fg">{formatDuration(d.totalS)}</p>
          <p className="mb-3 text-caption font-normal text-fg-tertiary">
            {d.plannedVsActual.hasPlan
              ? `Planned ${formatDuration(d.plannedVsActual.plannedS)} · from the plan ${formatDuration(d.plannedVsActual.linkedActualS)} · outside it ${formatDuration(d.plannedVsActual.unlinkedActualS)}`
              : "No planned blocks this week"}
          </p>
        </>
      }
    />
  );
}

/** Overview dashboard (spec §3.1, design §9.1). Every figure traces to stored data. */
export function Overview() {
  const tz = useTimezone();
  const now = useNow(60_000);
  const navigate = useNavigate();
  const courses = useQuery({ queryKey: qk.courses(false), queryFn: () => api.courses.list(false) });
  const today = useQuery({ queryKey: insightKeys.today, queryFn: insightsApi.today, refetchInterval: 60_000 });
  const status = useQuery({ queryKey: planKeys.status, queryFn: plannerApi.planner.status });
  const t = today.data;
  const dayView = useQuery({
    queryKey: planKeys.view(t?.dayStart ?? 0, t?.dayEnd ?? 0),
    queryFn: () => plannerApi.planner.view(t!.dayStart, t!.dayEnd),
    enabled: !!t,
  });
  const loggedToday = useQuery({
    queryKey: [...timerKeys.analytics, { kind: "day", anchor: todayIn(tz) }],
    queryFn: () => analyticsApi.time({ kind: "day", anchor: todayIn(tz), includeArchived: true }),
  });
  const { data: timer } = useTimerState();
  const createExample = useMutation({
    mutationFn: insightsApi.createExample,
    onSuccess: (id) => navigate(`/courses/${id}`),
    onError: (e) => toast.error(errMsg(e)),
  });
  const realCourses = (courses.data ?? []).filter((c) => !c.isExample);
  const shortfalls = status.data?.appliedDiagnostics?.shortfalls ?? [];
  const headline = t ? todayHeadline(t, loggedToday.data?.totalS ?? 0) : null;
  const deadlineTo = (t?.dayStart ?? now) + DEADLINE_WINDOW_DAYS * 86_400_000;

  if (courses.data && courses.data.length === 0) {
    return (
      <Page>
        <ToolbarSlot title="Overview" />
        <h1 className="pt-2 font-display text-display text-fg">{fmtLongDate(now, tz)}</h1>
        {t?.hasStudyWindows && <p className="mt-1 text-body text-fg-secondary">{formatDuration(t.availableS)} available today</p>}
        <EmptyState
          icon={Sunrise}
          title="Your day will appear here"
          action={
            <>
              <Button variant="primary" icon={<Plus />} onClick={() => navigate("/courses")}>
                Add a course
              </Button>
              <Button variant="link" icon={<FlaskConical />} loading={createExample.isPending} onClick={() => createExample.mutate()}>
                Try the example course
              </Button>
            </>
          }
        >
          Once you add a course and a deadline, today's plan, reviews and study time show up here.
        </EmptyState>
      </Page>
    );
  }

  return (
    <Page>
      <ToolbarSlot title="Overview" />
      <header className="pt-2">
        <h1 className="font-display text-display text-fg">{fmtLongDate(now, tz)}</h1>
        {headline && <p className="mt-1 text-body text-fg-secondary">{headline}</p>}
        {t && !t.hasStudyWindows && (
          <p className="mt-1 text-callout text-fg-tertiary">
            No study windows set, so there's no available time to plan.{" "}
            <Link to="/settings" className="text-accent-text hover:underline [cursor:pointer]">
              Set them in Settings › Planning
            </Link>
          </p>
        )}
      </header>
      <div className="mt-6 flex flex-col gap-3 empty:hidden">
        {timer?.session && pendingGaps(timer.session).length > 0 && <GapBanner session={timer.session} onEdit={() => navigate("/timer")} />}
        {shortfalls.length > 0 && (
          <Banner
            tone="warning"
            title={`Plan is ${formatDuration(shortfalls.reduce((n, s) => n + s.shortfallS, 0))} short before ${shortfalls[0]!.label}${shortfalls.length > 1 ? ` and ${plural(shortfalls.length - 1, "other deadline")}` : ""}`}
            actions={
              <Button size="sm" variant="secondary" icon={<TriangleAlert />} onClick={() => navigate("/planner")}>
                Review plan
              </Button>
            }
          >
            There isn't enough free study time for all the estimated work. The planner never shortens sleep or protected time to fit it.
          </Banner>
        )}
        {status.data?.outOfDate && status.data.appliedPlanId && (
          <Banner
            tone="info"
            title="Your plan is out of date"
            actions={
              <Button size="sm" variant="secondary" onClick={() => navigate("/planner")}>
                Replan
              </Button>
            }
          >
            {status.data.reason ?? "Something that affects the plan changed."}
          </Banner>
        )}
      </div>
      <div className="mt-6 grid items-start gap-6 lg:grid-cols-2">
        <TodayPlan blocks={dayView.data?.blocks ?? []} tz={tz} now={now} />
        <Deadlines from={t?.dayStart ?? now} to={deadlineTo} tz={tz} now={now} />
        <DueForRevision now={now} />
        <WeekTime />
      </div>
      {realCourses.length === 0 && (
        <p className="mt-6 text-caption font-normal text-fg-tertiary">Only the example course exists, and the figures above exclude it. Add your own course to start planning.</p>
      )}
    </Page>
  );
}
