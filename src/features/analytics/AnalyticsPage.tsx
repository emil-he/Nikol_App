import { Info } from "lucide-react";
import { periodLabel } from "@/lib/dates";
import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { ChartNoAxesColumn, ChevronLeft, ChevronRight } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { useTimezone } from "@/app/appStore";
import { Button } from "@/components/ui/button";
import { Checkbox, Field, Input, Select } from "@/components/ui/field";
import { Card, CardHeader, EmptyState, ErrorState, Segmented, Skeleton } from "@/components/ui/misc";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { formatDuration } from "@/lib/format";
import { analyticsApi, shiftAnchor, type RangeKind, type RangeSpec, type TimeAnalytics } from "@/lib/ipc/analytics";
import { timerKeys } from "@/lib/ipc/timer";
import { todayIn } from "@/lib/zoned";
import { BucketBars, CourseShareBar, DailyChart } from "./charts";
import { LearningAnalyticsSlot } from "./LearningAnalyticsSlot";

export function Stat({ label, value, sub, muted }: { label: string; value: string; sub?: string; muted?: boolean }) {
  return (
    <div className="rounded-lg border border-line bg-surface px-4 py-3">
      <p className="text-caption text-fg-secondary">{label}</p>
      <p className={cn("mt-0.5 font-display text-stat tabular-nums", muted ? "text-fg-tertiary" : "text-fg")}>{value}</p>
      {sub && <p className="text-caption font-normal text-fg-tertiary">{sub}</p>}
    </div>
  );
}

export function PlannedVsActualCard({ data }: { data: TimeAnalytics }) {
  const p = data.plannedVsActual;
  return (
    <Card>
      <CardHeader title="Planned vs actual" />
      <div className="p-5">
        {!p.hasPlan ? (
          <p className="text-callout text-fg-secondary">No planned study blocks in this period, so there's nothing to compare yet. Plans appear once you use the Planner.</p>
        ) : (
          <dl className="grid grid-cols-3 gap-4">
            <div>
              <dt className="text-caption text-fg-secondary">Planned</dt>
              <dd className="font-display text-title-1 tabular-nums text-fg">{formatDuration(p.plannedS)}</dd>
              <dd className="text-caption font-normal text-fg-tertiary">{p.blockCount} blocks</dd>
            </div>
            <div>
              <dt className="text-caption text-fg-secondary">Done from the plan</dt>
              <dd className="font-display text-title-1 tabular-nums text-fg">{formatDuration(p.linkedActualS)}</dd>
              <dd className="text-caption font-normal text-fg-tertiary">sessions started from a block</dd>
            </div>
            <div>
              <dt className="text-caption text-fg-secondary">Outside the plan</dt>
              <dd className="font-display text-title-1 tabular-nums text-fg">{formatDuration(p.unlinkedActualS)}</dd>
              <dd className="text-caption font-normal text-fg-tertiary">reported separately</dd>
            </div>
          </dl>
        )}
      </div>
    </Card>
  );
}

export function AnalyticsPage() {
  const tz = useTimezone();
  const [kind, setKind] = React.useState<RangeKind>("week");
  const [anchor, setAnchor] = React.useState(() => todayIn(tz));
  const [custom, setCustom] = React.useState(() => ({ start: shiftAnchor(todayIn(tz), "month", -1), end: todayIn(tz) }));
  const [semesterId, setSemesterId] = React.useState<string>("");
  const [includeArchived, setIncludeArchived] = React.useState(true);
  const semesters = useQuery({ queryKey: qk.semesters, queryFn: api.semesters.list });
  React.useEffect(() => {
    if (!semesterId && semesters.data?.length) setSemesterId(semesters.data[0]!.id);
  }, [semesters.data, semesterId]);

  const spec: RangeSpec =
    kind === "custom"
      ? { kind, start: custom.start, end: custom.end, includeArchived }
      : kind === "semester"
        ? { kind, semesterId: semesterId || null, includeArchived }
        : { kind, anchor, includeArchived };
  const enabled = kind !== "semester" || !!semesterId;
  const q = useQuery({ queryKey: [...timerKeys.analytics, spec], queryFn: () => analyticsApi.time(spec), enabled, retry: false });
  const d = q.data;
  const navigable = kind === "day" || kind === "week" || kind === "month";

  return (
    <Page>
      <ToolbarSlot title="Analytics" />
      <div className="flex flex-wrap items-center gap-3 pt-2">
        <Segmented<RangeKind>
          label="Range"
          value={kind}
          onChange={setKind}
          options={[
            { value: "day", label: "Day" },
            { value: "week", label: "Week" },
            { value: "month", label: "Month" },
            { value: "semester", label: "Semester" },
            { value: "custom", label: "Custom" },
          ]}
        />
        {navigable && (
          <div className="flex items-center gap-1">
            <Button size="icon-sm" variant="ghost" aria-label="Previous period" onClick={() => setAnchor(shiftAnchor(anchor, kind, -1))}>
              <ChevronLeft />
            </Button>
            <span className="min-w-44 text-center text-callout font-medium tabular-nums text-fg">{d?.range ? periodLabel(d.range) : " "}</span>
            <Button size="icon-sm" variant="ghost" aria-label="Next period" onClick={() => setAnchor(shiftAnchor(anchor, kind, 1))}>
              <ChevronRight />
            </Button>
            {anchor !== todayIn(tz) && (
              <Button size="sm" variant="ghost" onClick={() => setAnchor(todayIn(tz))}>
                Today
              </Button>
            )}
          </div>
        )}
        {kind === "semester" && (
          <Select inputSize="sm" aria-label="Semester" value={semesterId} onChange={(e) => setSemesterId(e.target.value)} className="w-48">
            {(semesters.data ?? []).length === 0 && <option value="">No semesters yet</option>}
            {(semesters.data ?? []).map((s) => (
              <option key={s.id} value={s.id}>
                {s.label}
              </option>
            ))}
          </Select>
        )}
        {kind === "custom" && (
          <div className="flex items-end gap-2">
            <Field label="From" htmlFor="an-from">
              <Input id="an-from" inputSize="sm" type="date" value={custom.start} onChange={(e) => setCustom({ ...custom, start: e.target.value })} />
            </Field>
            <Field label="To" htmlFor="an-to">
              <Input id="an-to" inputSize="sm" type="date" value={custom.end} onChange={(e) => setCustom({ ...custom, end: e.target.value })} />
            </Field>
          </div>
        )}
        <div className="ml-auto">
          <Checkbox checked={includeArchived} onChange={setIncludeArchived} label="Include archived courses" />
        </div>
      </div>

      <div className="mt-6">
        {!enabled ? (
          <EmptyState icon={ChartNoAxesColumn} title="No semesters yet" className="pt-8">
            Add a semester with start and end dates to a course to analyze a whole semester.
          </EmptyState>
        ) : q.isError ? (
          <ErrorState error={q.error} onRetry={() => q.refetch()} className="pt-8" />
        ) : !d ? (
          <div className="grid grid-cols-4 gap-3">
            {[0, 1, 2, 3].map((i) => (
              <Skeleton key={i} className="h-24" />
            ))}
          </div>
        ) : d.totalS === 0 && !d.plannedVsActual.hasPlan ? (
          <EmptyState icon={ChartNoAxesColumn} title="Not enough data yet" className="pt-8">
            Charts appear after your first saved study session in this period.
          </EmptyState>
        ) : (
          <div className="flex flex-col gap-6">
            <div className="grid grid-cols-4 gap-3">
              <Stat label="Study time" value={formatDuration(d.totalS)} sub={`${d.sessionCount} session${d.sessionCount === 1 ? "" : "s"}${d.includesActiveSession ? " · includes the running timer" : ""}`} />
              {(() => {
                const today = todayIn(tz);
                const elapsed = d.daily.filter((x) => x.date <= today).length;
                return elapsed === 0 ? (
                  <Stat label="Daily average" value="N/A" sub="this period hasn't started" muted />
                ) : (
                  <Stat
                    label="Daily average"
                    value={formatDuration(Math.round(d.totalS / elapsed))}
                    sub={`over ${elapsed} day${elapsed === 1 ? "" : "s"}${elapsed < d.daily.length ? " so far" : ""}`}
                  />
                );
              })()}
              <Stat label="Uncategorized" value={formatDuration(d.uncategorizedS)} sub="no course assigned" muted={d.uncategorizedS === 0} />
              <Stat
                label="Planned"
                value={d.plannedVsActual.hasPlan ? formatDuration(d.plannedVsActual.plannedS) : "N/A"}
                sub={d.plannedVsActual.hasPlan ? `${formatDuration(d.plannedVsActual.linkedActualS)} logged from planned blocks` : "no planned blocks"}
                muted={!d.plannedVsActual.hasPlan}
              />
            </div>
            <DailyChart data={d} />
            {d.totalS > 0 && <CourseShareBar data={d} title="Hours by course" />}
            <div className="grid grid-cols-2 items-start gap-6">
              <Card>
                <CardHeader title="By chapter" />
                <div className="p-5">
                  {d.byChapter.length === 0 ? (
                    <p className="text-callout text-fg-secondary">No sessions in this period were linked to a chapter.</p>
                  ) : (
                    <BucketBars rows={d.byChapter} caption="Study time by chapter" keyLabel="Chapter" colorFor={(b) => b.color} />
                  )}
                </div>
              </Card>
              <Card>
                <CardHeader title="By activity" />
                <div className="p-5">
                  {d.byActivity.length === 0 ? (
                    <p className="text-callout text-fg-secondary">No study time in this period.</p>
                  ) : (
                    <BucketBars rows={d.byActivity} caption="Study time by activity" keyLabel="Activity" />
                  )}
                </div>
              </Card>
            </div>
            <PlannedVsActualCard data={d} />
            <p className="flex items-center gap-1.5 text-caption font-normal text-fg-tertiary">
              <Info className="size-3 shrink-0" aria-hidden />
              Times use local days in {d.range.timezone}. Pauses and uncertain time you didn't include are not counted.
            </p>
          </div>
        )}
        <div className="mt-6">
          <LearningAnalyticsSlot />
        </div>
      </div>
    </Page>
  );
}
