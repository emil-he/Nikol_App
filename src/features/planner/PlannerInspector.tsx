import { timerApi } from "@/lib/ipc/timer";
import * as React from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { ArrowRight, CircleCheck, Minus, Play, Plus, RotateCcw, SkipForward, Trash2, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox, Field, Input, Select, Switch } from "@/components/ui/field";
import { Inspector } from "@/components/ui/overlay";
import { Banner, CourseChip, InlineNote, ProvenanceChip } from "@/components/ui/status";
import { SectionLabel } from "@/components/ui/misc";
import { toast } from "@/components/ui/toast";
import { isIpcError } from "@/lib/ipc/client";
import { formatDate, formatDuration, formatTime, localDateKey, plural } from "@/lib/format";
import { fmtDateKey } from "@/lib/dates";
import { plannerApi, planKeys, type BlockView, type Diagnostics, type DiffEntry, type PlanPreview, type UnscheduledReason } from "@/lib/ipc/planner";
import type { ColorKey } from "@/lib/ipc/types";
import { DateTimeInput, errMsg, useInvalidatePlanning } from "./shared";
import { shortcutLabel } from "@/lib/platform";
import { TASK_TYPE_LABELS } from "./TaskEditor";

export const REASONS: Record<UnscheduledReason, string> = {
  no_capacity_before_deadline: "Not enough free study time before the deadline",
  prerequisite_unscheduled: "Waiting for a prerequisite that couldn't be scheduled",
  not_released_in_horizon: "Can't start until after the planning horizon",
  no_slot_for_unsplittable: "Needs one uninterrupted slot and none is long enough",
  fragments_below_min_block: "Free time exists but only in gaps shorter than the minimum block",
  beyond_horizon: "No deadline and no room left in the planning horizon",
};

function range(s: number, e: number, tz: string) {
  return `${formatDate(s, tz)} ${formatTime(s, tz)}–${formatTime(e, tz)}`;
}

// ------------------------------------------------------------------ block details


export function BlockInspector({ block, tz, now, error, onClose }: { block: BlockView; tz: string; now: number; error?: string; onClose: () => void }) {
  const invalidate = useInvalidatePlanning();
  const run = (fn: () => Promise<unknown>, done: string) =>
    fn()
      .then(() => {
        invalidate();
        toast.success(done);
      })
      .catch((e) => toast.error(errMsg(e)));
  const lock = useMutation({ mutationFn: (v: boolean) => plannerApi.blocks.setLocked(block.id, v), onSuccess: invalidate, onError: (e) => toast.error(errMsg(e)) });
  const upcoming = block.state === "planned" && block.start >= now;
  const started = block.start <= now;
  const startTimer = async () => {
    try {
      // Attribution comes from the block/task (spec §12); the session links to this planned block.
      await timerApi.start({ title: block.title, courseId: block.courseId, taskId: block.taskId, plannedBlockId: block.id, activity: "other" });
      toast.success("Timer started");
      invalidate();
    } catch (e) {
      toast.error(errMsg(e));
    }
  };
  return (
    <Inspector
      title={block.title}
      onClose={onClose}
      footer={
        <>
          {block.origin === "manual" && upcoming && (
            <Button variant="destructive-ghost" icon={<Trash2 />} onClick={() => run(() => plannerApi.blocks.remove(block.id), "Block removed").then(onClose)}>
              Remove
            </Button>
          )}
          {(block.state === "planned" || block.state === "missed") && (
            <Button variant="secondary" icon={<SkipForward />} onClick={() => run(() => plannerApi.blocks.skip(block.id), "Skipped — the work stays on your list")}>
              Skip
            </Button>
          )}
          {started && ["planned", "in_progress", "missed"].includes(block.state) && (
            <Button variant="secondary" icon={<CircleCheck />} onClick={() => run(() => plannerApi.blocks.complete(block.id), "Marked done")}>
              Mark done
            </Button>
          )}
          {["planned", "in_progress"].includes(block.state) && block.end > now && (
            <Button variant="primary" icon={<Play />} onClick={startTimer}>
              Start timer
            </Button>
          )}
        </>
      }
    >
      <div className="flex flex-col gap-4">
        {error && (
          <Banner tone="danger" title="Not moved">
            {error}
          </Banner>
        )}
        <div className="flex flex-wrap items-center gap-2">
          {block.courseCode && <CourseChip color={(block.courseColor ?? "slate") as ColorKey} code={block.courseCode} />}
          <span className="text-callout tabular-nums text-fg-secondary">{range(block.start, block.end, tz)}</span>
        </div>
        {block.conflict && (
          <Banner tone="danger" title="Conflict">
            This block overlaps {block.conflictWith ?? "busy time"}. Nothing is moved automatically — move it, unlock it and replan, or skip it.
          </Banner>
        )}
        {block.state === "completed" && <InlineNote tone="success">Done. Completed blocks are never moved by replanning.</InlineNote>}
        {block.state === "missed" && <InlineNote tone="warning">This session was missed. Its work stays on your list until you skip or reschedule it.</InlineNote>}
        {block.completionCriteria && (
          <div>
            <SectionLabel>Done when</SectionLabel>
            <p className="mt-1 text-body text-fg">{block.completionCriteria}</p>
          </div>
        )}
        {block.taskEstimateS !== null && (
          <div>
            <SectionLabel>Task estimate</SectionLabel>
            <p className="mt-1 text-body tabular-nums text-fg">
              {formatDuration(block.taskRemainingS ?? 0)} left of {formatDuration(block.taskEstimateS)}
            </p>
            <p className="text-caption font-normal text-fg-tertiary">Estimates are uncertain; adjust them in the task.</p>
          </div>
        )}
        {["planned", "in_progress"].includes(block.state) && (
          <Switch
            label="Lock this block"
            description="Locked blocks are never moved by replanning. If something overlaps them, you'll see a conflict."
            checked={block.locked}
            onChange={(v) => lock.mutate(v)}
          />
        )}
        {upcoming && (
          <p className="text-caption font-normal text-fg-tertiary">
            Drag to move, drag the bottom edge to resize, or focus the block and use {shortcutLabel("alt")} + arrow keys ({shortcutLabel("alt+shift")} to resize). Moved
            blocks keep their new time.
          </p>
        )}
        <p className="text-caption font-normal text-fg-tertiary">{block.origin === "manual" ? "Placed by you." : "Placed by the planner."}</p>
      </div>
    </Inspector>
  );
}

// ------------------------------------------------------------------ preview / diff

/** Group diff entries by local day (design review #8, P2-7); the most common reason is stated once. */
export function groupDiffByDay(entries: DiffEntry[], tz: string): { key: string; label: string; entries: DiffEntry[]; seconds: number; commonReason: string | null }[] {
  const groups = new Map<string, DiffEntry[]>();
  for (const e of entries) {
    const at = e.newStart ?? e.oldStart;
    const key = at === null ? "unscheduled" : localDateKey(at, tz);
    groups.set(key, [...(groups.get(key) ?? []), e]);
  }
  return [...groups.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([key, es]) => {
      const counts = new Map<string, number>();
      for (const e of es) counts.set(e.reason, (counts.get(e.reason) ?? 0) + 1);
      const [top, n] = [...counts.entries()].sort((a, b) => b[1] - a[1])[0] ?? [null, 0];
      const seconds = es.reduce((s, e) => s + ((e.newEnd ?? e.oldEnd ?? 0) - (e.newStart ?? e.oldStart ?? 0)) / 1000, 0);
      return { key, label: key === "unscheduled" ? "Other" : fmtDateKey(key), entries: es, seconds, commonReason: es.length > 1 && n > 1 ? top : null };
    });
}

function DiffRow({ e, tz, onFocusTime, hideReason }: { e: DiffEntry; tz: string; onFocusTime?: (ms: number) => void; hideReason?: boolean }) {
  const icon = e.kind === "added" ? <Plus className="size-3.5 text-success-fg" aria-hidden /> : e.kind === "removed" ? <Minus className="size-3.5 text-danger-fg" aria-hidden /> : <ArrowRight className="size-3.5 text-accent-text" aria-hidden />;
  const label = e.kind === "added" ? "Added" : e.kind === "removed" ? "Removed" : "Moved";
  const at = e.newStart ?? e.oldStart;
  return (
    <li>
      <button
        type="button"
        onClick={() => at !== null && onFocusTime?.(at)}
        className="flex w-full gap-2 rounded-sm px-1 py-2 text-left hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus"
      >
      <span className="mt-0.5">{icon}</span>
      <div className="min-w-0 flex-1">
        <p className="truncate text-callout font-medium text-fg">
          {e.courseCode && <span className="mr-1 text-fg-secondary">{e.courseCode}</span>}
          {e.title}
        </p>
        <p className="text-caption font-normal tabular-nums text-fg-secondary">
          <span className="sr-only">{label}: </span>
          {e.oldStart !== null && e.oldEnd !== null && <span className={e.kind !== "added" ? "line-through decoration-fg-tertiary" : ""}>{range(e.oldStart, e.oldEnd, tz)}</span>}
          {e.kind === "moved" && " → "}
          {e.newStart !== null && e.newEnd !== null && <span>{range(e.newStart, e.newEnd, tz)}</span>}
        </p>
        {!hideReason && <p className="text-caption font-normal text-fg-tertiary">{e.reason}</p>}
      </div>
      </button>
    </li>
  );
}

export function DiagnosticsList({ d, tz }: { d: Diagnostics; tz: string }) {
  return (
    <div className="flex flex-col gap-4">
      {d.shortfalls.length > 0 && (
        <div>
          <SectionLabel>Not enough time</SectionLabel>
          <ul className="mt-1 flex flex-col gap-1.5">
            {d.shortfalls.map((s) => (
              <li key={s.deadlineAt} className="text-callout text-fg">
                <span className="font-semibold tabular-nums text-danger-fg">{formatDuration(s.shortfallS)} short</span> before {s.label} ({formatDate(s.deadlineAt, tz)})
                <span className="block text-caption font-normal tabular-nums text-fg-tertiary">
                  Needs {formatDuration(s.requiredS)}; {formatDuration(s.capacityS)} of usable study time available.
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {d.unscheduled.length > 0 && (
        <div>
          <SectionLabel>Unscheduled work · {formatDuration(d.unscheduled.reduce((n, u) => n + u.unscheduledS, 0))}</SectionLabel>
          <ul className="mt-1 divide-y divide-line-subtle">
            {d.unscheduled.map((u) => (
              <li key={u.taskId} className="py-1.5">
                <p className="flex justify-between gap-2 text-callout text-fg">
                  <span className="truncate">{u.title}</span>
                  <span className="shrink-0 tabular-nums text-fg-secondary">{formatDuration(u.unscheduledS)}</span>
                </p>
                <p className="text-caption font-normal text-fg-tertiary">{REASONS[u.reason]}</p>
              </li>
            ))}
          </ul>
          {d.heuristicGapS > 0 && (
            <p className="mt-1 text-caption font-normal text-fg-tertiary">
              {formatDuration(d.heuristicGapS)} of this could fit in principle; the planner's placement rules (block sizes, prerequisites) left it out. That isn't proof it's impossible.
            </p>
          )}
          <p className="mt-2 text-caption font-normal text-fg-secondary">
            To fit more: reduce scope, lower estimates you're confident about, add study windows, or change priorities. Sleep and protected time are never reduced.
          </p>
        </div>
      )}
      {d.conflicts.length > 0 && (
        <div>
          <SectionLabel>Conflicts</SectionLabel>
          <ul className="mt-1 flex flex-col gap-1">
            {d.conflicts.map((c, i) => (
              <li key={`${c.blockId}${i}`} className="flex items-start gap-1.5 text-callout text-fg">
                <TriangleAlert className="mt-0.5 size-3.5 shrink-0 text-danger-fg" aria-hidden />
                <span>
                  {c.title} ({range(c.start, c.end, tz)}) overlaps {c.withLabel}. Not moved.
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {d.assumptions.length > 0 && (
        <div>
          <SectionLabel>Assumptions</SectionLabel>
          <ul className="mt-1 list-disc pl-4 text-caption font-normal text-fg-secondary">
            {d.assumptions.map((a) => (
              <li key={a}>{a}</li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

export function PreviewInspector({
  preview,
  tz,
  onClose,
  onRegenerate,
  onApplied,
  onFocusTime,
}: {
  preview: PlanPreview;
  tz: string;
  onClose: () => void;
  onRegenerate: () => void;
  onApplied: (p: PlanPreview) => void;
  onFocusTime?: (ms: number) => void;
}) {
  const invalidate = useInvalidatePlanning();
  const apply = useMutation({
    mutationFn: () => plannerApi.planner.apply(preview.planId),
    onSuccess: (p) => {
      invalidate();
      onApplied(p);
    },
    onError: (e) => {
      if (isIpcError(e) && e.code === "stale_revision") onRegenerate();
      else toast.error(errMsg(e));
    },
  });
  const discard = useMutation({
    mutationFn: () => plannerApi.planner.discard(preview.planId),
    onSuccess: () => {
      invalidate();
      onClose();
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const d = preview.diff;
  const changes = d.entries.filter((e) => e.kind !== "unchanged");
  const nothing = changes.length === 0;
  return (
    <Inspector
      title="Review plan changes"
      onClose={() => discard.mutate()}
      footer={
        <>
          <Button variant="secondary" onClick={() => discard.mutate()} loading={discard.isPending}>
            Discard
          </Button>
          <Button variant="primary" onClick={() => apply.mutate()} loading={apply.isPending} disabled={preview.stale}>
            {nothing ? "Keep plan" : "Apply changes"}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <div className="flex items-center gap-2">
          <ProvenanceChip kind="proposed" />
          <span className="text-caption font-normal text-fg-tertiary">Nothing changes until you apply.</span>
        </div>
        {preview.stale && (
          <Banner
            tone="warning"
            title="Your plans changed since this preview"
            actions={
              <Button size="sm" variant="secondary" icon={<RotateCcw />} onClick={onRegenerate}>
                Refresh
              </Button>
            }
          >
            Generate a fresh preview before applying.
          </Banner>
        )}
        <p className="text-callout tabular-nums text-fg-secondary">
          {d.moved} moved · {d.added} added · {d.removed} removed · {formatDuration(d.preservedS)} kept as is
        </p>
        {nothing ? (
          <p className="text-body text-fg-secondary">Your current plan already fits. No blocks need to change.</p>
        ) : (
          <div className="flex flex-col gap-3" aria-label="Proposed changes">
            {groupDiffByDay(changes, tz).map((g) => (
              <section key={g.key} aria-label={g.label}>
                <h3 className="sticky top-0 z-10 bg-surface py-1 text-caption font-semibold text-fg-secondary">
                  {g.label} <span className="font-normal tabular-nums text-fg-tertiary">· {plural(g.entries.length, "block")} · {formatDuration(g.seconds)}</span>
                </h3>
                {g.commonReason && <p className="text-caption font-normal text-fg-tertiary">{g.commonReason}</p>}
                <ul className="divide-y divide-line-subtle">
                  {g.entries.map((e, i) => (
                    <DiffRow key={`${e.taskId}-${i}`} e={e} tz={tz} onFocusTime={onFocusTime} hideReason={e.reason === g.commonReason} />
                  ))}
                </ul>
              </section>
            ))}
          </div>
        )}
        <DiagnosticsList d={preview.diagnostics} tz={tz} />
        <p className="text-caption font-normal text-fg-tertiary">
          Completed and in-progress sessions, locked blocks and blocks you placed yourself are never moved.
        </p>
      </div>
    </Inspector>
  );
}

export function CapacityInspector({ d, tz, onClose }: { d: Diagnostics; tz: string; onClose: () => void }) {
  return (
    <Inspector title="Plan feasibility" onClose={onClose}>
      <DiagnosticsList d={d} tz={tz} />
      {d.shortfalls.length === 0 && d.unscheduled.length === 0 && d.conflicts.length === 0 && (
        <p className="text-body text-fg-secondary">All planned work fits before its deadlines.</p>
      )}
    </Inspector>
  );
}

// ------------------------------------------------------------------ new block

export function NewBlockInspector({ start, tz, onClose }: { start: number; tz: string; onClose: () => void }) {
  const invalidate = useInvalidatePlanning();
  const tasks = useQuery({ queryKey: planKeys.tasks({}), queryFn: () => plannerApi.tasks.list({}) });
  const [taskId, setTaskId] = React.useState("");
  const [title, setTitle] = React.useState("");
  const [s, setS] = React.useState<number | null>(start);
  const [e, setE] = React.useState<number | null>(start + 60 * 60_000);
  const [locked, setLocked] = React.useState(true);
  const [error, setError] = React.useState<string | null>(null);
  const create = useMutation({
    mutationFn: () => plannerApi.blocks.create({ taskId: taskId || null, title: taskId ? null : title, start: s!, end: e!, locked }),
    onSuccess: () => {
      invalidate();
      toast.success("Block added");
      onClose();
    },
    onError: (err) => setError(errMsg(err)),
  });
  return (
    <Inspector
      title="Add study block"
      onClose={onClose}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" loading={create.isPending} disabled={!s || !e || (!taskId && !title.trim())} onClick={() => create.mutate()}>
            Add block
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <Field label="Task" htmlFor="nb-task">
          <Select id="nb-task" value={taskId} onChange={(ev) => setTaskId(ev.target.value)}>
            <option value="">No task — free block</option>
            {(tasks.data ?? []).map((t) => (
              <option key={t.id} value={t.id}>
                {t.courseCode} · {t.title} ({TASK_TYPE_LABELS[t.taskType]})
              </option>
            ))}
          </Select>
        </Field>
        {!taskId && (
          <Field label="Title" htmlFor="nb-title">
            <Input id="nb-title" value={title} onChange={(ev) => setTitle(ev.target.value)} placeholder="Group study" />
          </Field>
        )}
        <Field label="Starts" htmlFor="nb-start">
          <DateTimeInput id="nb-start" value={s} onChange={setS} tz={tz} />
        </Field>
        <Field label="Ends" htmlFor="nb-end">
          <DateTimeInput id="nb-end" value={e} onChange={setE} tz={tz} />
        </Field>
        <Checkbox label="Lock this block" description="The planner won't move it." checked={locked} onChange={setLocked} />
        {error && (
          <Banner tone="danger" title="Can't place this block">
            {error}
          </Banner>
        )}
      </div>
    </Inspector>
  );
}

// ------------------------------------------------------------------ end-of-day review

export function ReviewInspector({ date, tz, onClose }: { date: string; tz: string; onClose: () => void }) {
  const invalidate = useInvalidatePlanning();
  const items = useQuery({ queryKey: ["planning", "review", date], queryFn: () => plannerApi.planner.review(date) });
  const tasks = [...new Map((items.data ?? []).filter((i) => i.taskId).map((i) => [i.taskId!, i])).values()];
  const [drop, setDrop] = React.useState<Set<string>>(new Set());
  const confirm = useMutation({
    mutationFn: () =>
      plannerApi.planner.carryForward(
        tasks.map((t) => t.taskId!).filter((id) => !drop.has(id)),
        [...drop],
      ),
    onSuccess: () => {
      invalidate();
      toast.success("Review saved — replan to place carried-forward work");
      onClose();
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <Inspector
      title="Review unfinished work"
      onClose={onClose}
      footer={
        <Button variant="primary" loading={confirm.isPending} onClick={() => confirm.mutate()} disabled={tasks.length === 0}>
          Confirm
        </Button>
      }
    >
      {tasks.length === 0 ? (
        <p className="text-body text-fg-secondary">Nothing was missed or skipped on this day.</p>
      ) : (
        <div className="flex flex-col gap-3">
          <p className="text-callout text-fg-secondary">Unfinished work carries forward by default. Untick anything you've decided to drop.</p>
          {tasks.map((t) => (
            <Checkbox
              key={t.taskId}
              checked={!drop.has(t.taskId!)}
              onChange={(keep) =>
                setDrop((d) => {
                  const n = new Set(d);
                  if (keep) n.delete(t.taskId!);
                  else n.add(t.taskId!);
                  return n;
                })
              }
              label={`${t.courseCode ? t.courseCode + " · " : ""}${t.title}`}
              description={`${t.state === "missed" ? "Missed" : "Skipped"} ${range(t.start, t.end, tz)}${t.taskRemainingS !== null ? ` · ${formatDuration(t.taskRemainingS)} left` : ""}`}
            />
          ))}
        </div>
      )}
    </Inspector>
  );
}

