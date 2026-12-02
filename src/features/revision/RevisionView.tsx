import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { AlarmClock, CircleCheck, Download, Flag, LifeBuoy, MoreHorizontal, Play, RotateCcw } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { useTimezone } from "@/app/appStore";
import { Button } from "@/components/ui/button";
import { Checkbox, Select } from "@/components/ui/field";
import { Card, EmptyState, ErrorState, Skeleton } from "@/components/ui/misc";
import { Menu, MenuContent, MenuItem, MenuTrigger, Tooltip } from "@/components/ui/overlay";
import { CourseChip, MASTERY, ProvenanceChip, StatusChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { api } from "@/lib/ipc/api";
import { isIpcError } from "@/lib/ipc/client";
import { practiceApi } from "@/lib/ipc/practice";
import { REASON_LABELS, revisionApi, revisionKeys, type RevisionFilter, type RevisionRow } from "@/lib/ipc/revision";
import type { MasteryStatus } from "@/lib/ipc/types";
import { qk } from "@/lib/query";
import { formatDate, formatDuration, relativeDays } from "@/lib/format";
import { cn } from "@/lib/cn";
import { useNow } from "@/lib/useNow";
import { percent } from "@/features/practice/practiceState";

function errMsg(e: unknown) {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

/** Accessible sparkline of independent scores (0–100%), oldest → newest. */
export function Trend({ values }: { values: number[] }) {
  if (values.length < 2) return <span className="text-caption text-fg-tertiary">{values.length === 1 ? "1 result" : "—"}</span>;
  const w = 56;
  const h = 16;
  const pts = values.map((v, i) => `${(i / (values.length - 1)) * (w - 4) + 2},${h - 2 - v * (h - 4)}`).join(" ");
  const label = `Independent scores over time: ${values.map((v) => `${Math.round(v * 100)}%`).join(", ")}`;
  return (
    <svg width={w} height={h} role="img" aria-label={label} className="overflow-visible text-fg-secondary">
      <title>{label}</title>
      <polyline points={pts} fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" strokeLinecap="round" />
      {values.map((v, i) => (
        <circle key={i} cx={(i / (values.length - 1)) * (w - 4) + 2} cy={h - 2 - v * (h - 4)} r={i === values.length - 1 ? 2 : 1.25} fill="currentColor" />
      ))}
    </svg>
  );
}

const STATUSES: MasteryStatus[] = ["relearn", "redo", "mastered_revisit", "mastered", "not_tested"];

/**
 * Revision queue. Used by Course › Revision (courseId) and the global
 * Revision page (no courseId; renders its own page chrome).
 */
export function RevisionView({ courseId }: { courseId?: string }) {
  const global = !courseId;
  const content = <RevisionContent courseId={courseId} />;
  if (!global) return content;
  return (
    <Page>
      <ToolbarSlot title="Revision" />
      {content}
    </Page>
  );
}

function RevisionContent({ courseId }: { courseId?: string }) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const tz = useTimezone();
  const now = useNow(60_000);
  const [courseFilter, setCourseFilter] = React.useState<string>(courseId ?? "");
  const [chapter, setChapter] = React.useState("");
  const [status, setStatus] = React.useState<MasteryStatus | "">("");
  const [due, setDue] = React.useState<"all" | "now" | "week">("all");
  const [manualOnly, setManualOnly] = React.useState(false);
  const [showResolved, setShowResolved] = React.useState(false);
  const [selected, setSelected] = React.useState<Set<string>>(new Set());
  const effectiveCourse = courseId ?? (courseFilter || null);
  const filter: RevisionFilter = {
    courseId: effectiveCourse,
    chapterId: chapter || null,
    status: status || null,
    dueBefore: due === "now" ? now : due === "week" ? now + 7 * 86_400_000 : null,
    manualOnly,
    includeResolved: showResolved,
  };
  const rows = useQuery({ queryKey: revisionKeys.list(filter), queryFn: () => revisionApi.list(filter) });
  const courses = useQuery({ queryKey: qk.courses(false), queryFn: () => api.courses.list(false), enabled: !courseId });
  const chapters = useQuery({ queryKey: qk.chapters(effectiveCourse ?? ""), queryFn: () => api.chapters.list(effectiveCourse!), enabled: !!effectiveCourse });
  const workload = useQuery({ queryKey: revisionKeys.workload(effectiveCourse), queryFn: () => revisionApi.workload(effectiveCourse) });

  const invalidate = () => {
    qc.invalidateQueries({ queryKey: revisionKeys.all });
    qc.invalidateQueries({ queryKey: ["revision-workload"] });
    qc.invalidateQueries({ queryKey: ["sidebar-counts"] });
  };
  const update = useMutation({
    mutationFn: (v: { id: string; action: "resolve" | "reopen" | "snooze"; until?: number }) => revisionApi.update(v.id, { action: v.action, snoozeUntil: v.until ?? null }),
    onSuccess: (_, v) => {
      invalidate();
      if (v.action === "resolve") toast.success("Marked as revised", { label: "Undo", run: () => update.mutate({ id: v.id, action: "reopen" }) });
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const dueRows = (rows.data ?? []).filter((r) => r.state === "open" && (r.dueAt === null || r.dueAt <= now));
  const review = useMutation({
    mutationFn: () => {
      const picked = selected.size ? (rows.data ?? []).filter((r) => selected.has(r.id)) : dueRows;
      const course = picked[0]?.courseId ?? effectiveCourse;
      if (!course) throw new Error("Choose items from one course.");
      if (picked.some((r) => r.courseId !== course)) throw new Error("A review round covers one course. Filter to a course first.");
      return practiceApi.createReview(course, picked.map((r) => r.id));
    },
    onSuccess: (id) => navigate(`/practice/${id}`),
    onError: (e) => toast.error(errMsg(e)),
  });
  const exportCsv = async () => {
    try {
      const path = await saveDialog({ defaultPath: "studyspace-revision.csv", filters: [{ name: "CSV", extensions: ["csv"] }] });
      if (!path) return;
      const n = await revisionApi.exportCsv(filter, path);
      toast.success(`Exported ${n} item${n === 1 ? "" : "s"}`);
    } catch (e) {
      toast.error(errMsg(e));
    }
  };

  const list = rows.data ?? [];
  const toggle = (id: string) => setSelected((s) => {
    const n = new Set(s);
    if (n.has(id)) n.delete(id);
    else n.add(id);
    return n;
  });

  return (
    <div className="flex flex-col gap-5">
      {workload.data && workload.data.openItems > 0 && (
        <p className="text-callout text-fg-secondary">
          <span className="tabular-nums text-fg">{workload.data.openItems}</span> open · <span className="tabular-nums text-fg">{workload.data.dueNow}</span> due now
          {workload.data.overdue > 0 && (
            <>
              {" "}· <span className="tabular-nums text-danger-fg">{workload.data.overdue}</span> overdue
            </>
          )}
          {workload.data.undated > 0 && (
            <>
              {" "}· <span className="tabular-nums text-fg">{workload.data.undated}</span> without a due date
            </>
          )}{" "}
          · about {formatDuration(workload.data.estimatedMinutes * 60)} of review ({workload.data.minutesPerItem} min per item — an estimate, not a plan)
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        {!courseId && (
          <Select inputSize="sm" aria-label="Course" value={courseFilter} onChange={(e) => { setCourseFilter(e.target.value); setChapter(""); }} className="w-44">
            <option value="">All courses</option>
            {(courses.data ?? []).map((c) => (
              <option key={c.id} value={c.id}>
                {c.code}
              </option>
            ))}
          </Select>
        )}
        {effectiveCourse && (
          <Select inputSize="sm" aria-label="Chapter" value={chapter} onChange={(e) => setChapter(e.target.value)} className="w-48">
            <option value="">All chapters</option>
            {(chapters.data ?? []).map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </Select>
        )}
        <Select inputSize="sm" aria-label="Status" value={status} onChange={(e) => setStatus(e.target.value as MasteryStatus | "")} className="w-44">
          <option value="">Any status</option>
          {STATUSES.map((s) => (
            <option key={s} value={s}>
              {MASTERY[s].label}
            </option>
          ))}
        </Select>
        <Select inputSize="sm" aria-label="Due" value={due} onChange={(e) => setDue(e.target.value as typeof due)} className="w-40">
          <option value="all">Any due date</option>
          <option value="now">Due now</option>
          <option value="week">Due within 7 days</option>
        </Select>
        <Checkbox checked={manualOnly} onChange={setManualOnly} label="Flagged by me" />
        <Checkbox checked={showResolved} onChange={setShowResolved} label="Show revised" />
        <div className="ml-auto flex gap-2">
          <Button size="sm" variant="ghost" icon={<Download />} onClick={exportCsv} disabled={list.length === 0}>
            Export CSV
          </Button>
          <Tooltip content={selected.size ? `Review the ${selected.size} selected item${selected.size === 1 ? "" : "s"}` : dueRows.length ? "Review everything that's due now" : "Nothing is due — select items to review early"}>
            <span>
              <Button size="sm" variant="primary" icon={<Play />} disabled={selected.size === 0 && dueRows.length === 0} loading={review.isPending} onClick={() => review.mutate()}>
                {selected.size ? `Review selected (${selected.size})` : `Review due items${dueRows.length ? ` (${dueRows.length})` : ""}`}
              </Button>
            </span>
          </Tooltip>
        </div>
      </div>

      {rows.isError ? (
        <ErrorState error={rows.error} onRetry={() => rows.refetch()} />
      ) : rows.isLoading ? (
        <Skeleton className="h-48" />
      ) : list.length === 0 ? (
        <EmptyState icon={Flag} title="Nothing due for revision">
          Questions you flag, or that need another attempt, will be queued here.
        </EmptyState>
      ) : (
        <Card className="overflow-x-auto">
          <table className="w-full min-w-[860px] text-callout">
            <caption className="sr-only">Revision items</caption>
            <thead>
              <tr className="h-9 border-b border-line-subtle text-left text-caption text-fg-tertiary">
                <th className="w-9 pl-4">
                  <span className="sr-only">Select</span>
                </th>
                <th className="font-medium">Item</th>
                <th className="font-medium">Status</th>
                <th className="font-medium">Reason</th>
                <th className="text-right font-medium">
                  <Tooltip content="Independent attempts only; assisted attempts are excluded">
                    <span tabIndex={0}>First indep.</span>
                  </Tooltip>
                </th>
                <th className="text-right font-medium">
                  <Tooltip content="Independent attempts only; assisted attempts are excluded">
                    <span tabIndex={0}>Latest indep.</span>
                  </Tooltip>
                </th>
                <th className="pl-3 font-medium">Trend</th>
                <th className="font-medium">Due</th>
                <th className="w-10 pr-2">
                  <span className="sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {list.map((r) => (
                <Row key={r.id} r={r} tz={tz} now={now} showCourse={!courseId} selected={selected.has(r.id)} onSelect={() => toggle(r.id)} onAction={(action, until) => update.mutate({ id: r.id, action, until })} />
              ))}
            </tbody>
          </table>
        </Card>
      )}
    </div>
  );
}

function Row({
  r,
  tz,
  now,
  showCourse,
  selected,
  onSelect,
  onAction,
}: {
  r: RevisionRow;
  tz: string;
  now: number;
  showCourse: boolean;
  selected: boolean;
  onSelect: () => void;
  onAction: (a: "resolve" | "reopen" | "snooze", until?: number) => void;
}) {
  const overdue = r.dueAt !== null && r.dueAt < now - 86_400_000 && r.state === "open";
  const title = r.questionText ?? r.topicTitle ?? "Untitled";
  return (
    <tr className={cn("h-12 border-b border-line-subtle last:border-0", r.state === "resolved" && "text-fg-tertiary")}>
      <td className="pl-4">
        <input type="checkbox" checked={selected} onChange={onSelect} disabled={r.state === "resolved"} aria-label={`Select “${title}”`} className="size-4 accent-[var(--accent)]" />
      </td>
      <td className="max-w-[340px] py-2 pr-3">
        <p className="line-clamp-2 text-body font-medium">{title}</p>
        <div className="mt-0.5 flex flex-wrap items-center gap-1.5">
          {showCourse && <CourseChip color={r.courseColor} code={r.courseCode} />}
          {r.origin === "manual" && <ProvenanceChip kind="flagged" />}
          <span className="text-caption font-normal text-fg-tertiary">{[r.topicTitle && r.questionText ? r.topicTitle : null, r.chapterName].filter(Boolean).join(" · ")}</span>
        </div>
      </td>
      <td>
        {r.status === "not_tested" && r.attempts > 0 && r.firstIndependent === null ? (
          <span className="inline-flex h-[22px] items-center gap-1 rounded-sm border border-warning-border bg-warning-bg px-2 text-caption text-warning-fg [&_svg]:size-3">
            <LifeBuoy aria-hidden /> Assisted only
          </span>
        ) : (
          <StatusChip status={r.status} ambiguous={r.ambiguous} />
        )}
      </td>
      <td className="text-fg-secondary">{REASON_LABELS[r.reason]}</td>
      <td className="text-right tabular-nums">{r.firstIndependent === null ? <Tooltip content="No independent attempt yet"><span tabIndex={0}>N/A</span></Tooltip> : percent(r.firstIndependent)}</td>
      <td className="text-right tabular-nums">{r.latestIndependent === null ? <Tooltip content="No independent attempt yet"><span tabIndex={0}>N/A</span></Tooltip> : percent(r.latestIndependent)}</td>
      <td className="pl-3">
        <Trend values={r.trend} />
      </td>
      <td className={cn("whitespace-nowrap tabular-nums", overdue ? "text-danger-fg" : "text-fg-secondary")}>
        {r.state === "snoozed" && r.snoozedUntil ? (
          <span className="flex items-center gap-1">
            <AlarmClock className="size-3" aria-hidden /> {formatDate(r.snoozedUntil, tz)}
          </span>
        ) : r.dueAt ? (
          <>
            {formatDate(r.dueAt, tz)}
            <span className="block text-caption font-normal text-fg-tertiary">{overdue ? "overdue" : relativeDays(r.dueAt, now, tz)}</span>
          </>
        ) : (
          "No due date"
        )}
      </td>
      <td className="pr-2">
        <Menu>
          <MenuTrigger asChild>
            <Button size="icon-sm" variant="ghost" aria-label={`Actions for “${title}”`}>
              <MoreHorizontal />
            </Button>
          </MenuTrigger>
          <MenuContent>
            {r.state !== "resolved" ? (
              <>
                <MenuItem icon={<CircleCheck />} onSelect={() => onAction("resolve")}>
                  Mark as revised
                </MenuItem>
                <MenuItem icon={<AlarmClock />} onSelect={() => onAction("snooze", now + 86_400_000)}>
                  Snooze until tomorrow
                </MenuItem>
                <MenuItem icon={<AlarmClock />} onSelect={() => onAction("snooze", now + 7 * 86_400_000)}>
                  Snooze for a week
                </MenuItem>
              </>
            ) : (
              <MenuItem icon={<RotateCcw />} onSelect={() => onAction("reopen")}>
                Reopen
              </MenuItem>
            )}
          </MenuContent>
        </Menu>
      </td>
    </tr>
  );
}
