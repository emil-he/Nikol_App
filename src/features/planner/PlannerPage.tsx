import { SuggestionsInspector } from "./SuggestedTasks";
import { fmtMonthYearKey } from "@/lib/dates";
import * as React from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { useMutation, useQuery } from "@tanstack/react-query";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { CalendarRange, ChevronLeft, ChevronRight, CircleDotDashed, ClipboardCheck, Download, ListPlus, Plus, RefreshCw, Undo2 } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { useApp, useTimezone } from "@/app/appStore";
import { Button } from "@/components/ui/button";
import { EmptyState, ErrorState, Segmented, Skeleton } from "@/components/ui/misc";
import { Tooltip } from "@/components/ui/overlay";
import { Banner } from "@/components/ui/status";
import { CalendarStaleBanner } from "@/features/connections/GoogleCalendarCard";
import { toast } from "@/components/ui/toast";
import { formatDate, formatDuration } from "@/lib/format";
import { useNow } from "@/lib/useNow";
import { plannerApi, planKeys, type BlockView, type PlanPreview } from "@/lib/ipc/planner";
import { BlockInspector, CapacityInspector, NewBlockInspector, PreviewInspector, ReviewInspector } from "./PlannerInspector";
import { AgendaView, MonthView } from "./PlannerViews";
import { WeekGrid } from "./WeekGrid";
import { addDays, dateKey, dayStart, formatKeyLong, formatRange, weekStartKey } from "./zoned";
import { errMsg, useInvalidatePlanning } from "./shared";
import { matchesShortcut, shortcutLabel } from "@/lib/platform";

type View = "day" | "week" | "month" | "agenda";
type Panel =
  | { kind: "block"; id: string; error?: string }
  | { kind: "preview"; plan: PlanPreview }
  | { kind: "capacity" }
  | { kind: "new"; start: number }
  | { kind: "review"; date: string }
  | { kind: "suggestions" }
  | null;

function rangeFor(view: View, anchor: string, weekStart: number): string[] {
  if (view === "day") return [anchor];
  if (view === "week") {
    const s = weekStartKey(anchor, weekStart);
    return Array.from({ length: 7 }, (_, i) => addDays(s, i));
  }
  if (view === "agenda") return Array.from({ length: 14 }, (_, i) => addDays(anchor, i));
  const first = `${anchor.slice(0, 7)}-01`;
  const s = weekStartKey(first, weekStart);
  return Array.from({ length: 42 }, (_, i) => addDays(s, i));
}

function shift(view: View, anchor: string, dir: -1 | 1): string {
  if (view === "day") return addDays(anchor, dir);
  if (view === "week") return addDays(anchor, 7 * dir);
  if (view === "agenda") return addDays(anchor, 14 * dir);
  const [y, m] = anchor.split("-").map(Number);
  const d = new Date(Date.UTC(y!, m! - 1 + dir, 1));
  return `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, "0")}-01`;
}

export function PlannerPage() {
  const tz = useTimezone();
  const now = useNow(30_000);
  const weekStart = useApp((s) => s.settings?.weekStart ?? 1);
  const density = useApp((s) => s.settings?.preferences.appearance.density ?? "comfortable");
  const hourPx = density === "compact" ? 40 : 48;
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const [view, setView] = React.useState<View>("week");
  const [anchor, setAnchor] = React.useState(() => dateKey(Date.now(), tz));
  const [panel, setPanel] = React.useState<Panel>(() => (params.get("suggestions") === "1" ? { kind: "suggestions" } : null));
  // Deep link from the Overview ("Review N suggested tasks"): open once, then drop the param.
  React.useEffect(() => {
    if (params.get("suggestions") === "1") {
      const next = new URLSearchParams(params);
      next.delete("suggestions");
      setParams(next, { replace: true });
    }
  }, [params, setParams]);
  const invalidate = useInvalidatePlanning();

  const days = rangeFor(view, anchor, weekStart);
  const from = dayStart(days[0]!, tz);
  const to = dayStart(addDays(days[days.length - 1]!, 1), tz);
  const data = useQuery({ queryKey: planKeys.view(from, to), queryFn: () => plannerApi.planner.view(from, to), refetchInterval: 60_000 });
  const status = useQuery({ queryKey: planKeys.status, queryFn: plannerApi.planner.status, refetchInterval: 15_000 });

  const preview = useMutation({
    mutationFn: (trigger: string) => plannerApi.planner.preview(trigger),
    onSuccess: (plan) => {
      invalidate();
      setPanel({ kind: "preview", plan });
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const undo = useMutation({
    mutationFn: (planId: string) => plannerApi.planner.undo(planId),
    onSuccess: (r) => {
      invalidate();
      toast.success(r.notRestored.length ? `Restored ${r.restored} blocks; ${r.notRestored.length} no longer fit and weren't restored` : `Restored the previous plan`);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const move = useMutation({
    mutationFn: ({ b, start, end }: { b: BlockView; start: number; end: number }) => plannerApi.blocks.move(b.id, start, end),
    onSuccess: () => invalidate(),
    onError: (e, v) => {
      // Never move silently into a conflict: the block snaps back and the inspector explains why (no toast).
      const m = errMsg(e);
      setPanel({ kind: "block", id: v.b.id, error: `Couldn't move this block: ${m.charAt(0).toLowerCase()}${m.slice(1)} Nothing changed.` });
    },
  });

  // Deep link from "Review plan" actions elsewhere.
  React.useEffect(() => {
    if (params.get("preview") === "1") {
      params.delete("preview");
      setParams(params, { replace: true });
      preview.mutate("deadline changed");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Calendar.app conventions: ⌘←/⌘→ previous/next, ⌘T today, ⌘Z undo last plan.
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t?.closest("input, textarea, select, [contenteditable='true']")) return;
      if (matchesShortcut(e, "mod+ArrowLeft")) setAnchor((a) => shift(view, a, -1));
      else if (matchesShortcut(e, "mod+ArrowRight")) setAnchor((a) => shift(view, a, 1));
      else if (matchesShortcut(e, "mod+t")) setAnchor(dateKey(Date.now(), tz));
      else if (matchesShortcut(e, "mod+z") && status.data?.appliedPlanId) undo.mutate(status.data.appliedPlanId);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Debounced automatic replan (only when the user enabled it).
  const st = status.data;
  React.useEffect(() => {
    if (!st?.autoReplan || !st.outOfDate || !st.appliedPlanId || panel?.kind === "preview") return;
    const t = window.setTimeout(() => {
      plannerApi.planner
        .auto()
        .then((p) => {
          if (p) {
            invalidate();
            toast.success(`Plan updated automatically · ${p.diff.moved} moved, ${p.diff.added} added`, {
              label: "Undo",
              run: () => undo.mutate(p.planId),
            });
          }
        })
        .catch((e) => toast.error(errMsg(e)));
    }, 2000);
    return () => window.clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [st?.currentRevision, st?.outOfDate, st?.autoReplan]);

  const exportIcs = async () => {
    try {
      const path = await saveDialog({ defaultPath: "studyspace-plan.ics", filters: [{ name: "Calendar", extensions: ["ics"] }] });
      if (!path) return;
      await plannerApi.planner.exportIcs(path, from, Math.max(to, from + 28 * 86_400_000));
      toast.success("Exported study blocks to .ics");
    } catch (e) {
      toast.error(errMsg(e));
    }
  };

  const diagnostics = panel?.kind === "preview" ? panel.plan.diagnostics : st?.appliedDiagnostics ?? null;
  const shortfalls = diagnostics?.shortfalls ?? [];
  const unscheduledS = (diagnostics?.unscheduled ?? []).reduce((n, u) => n + u.unscheduledS, 0);
  const conflictBlocks = (data.data?.blocks ?? []).filter((b) => b.conflict);
  const selectedBlock = panel?.kind === "block" ? data.data?.blocks.find((b) => b.id === panel.id) : undefined;
  const today = dateKey(now, tz);

  const aside =
    panel?.kind === "block" && selectedBlock ? (
      <BlockInspector block={selectedBlock} tz={tz} now={now} error={panel.error} onClose={() => setPanel(null)} />
    ) : panel?.kind === "preview" ? (
      <PreviewInspector
        preview={panel.plan}
        tz={tz}
        onClose={() => setPanel(null)}
        onRegenerate={() => preview.mutate("refresh")}
        onFocusTime={(ms) => {
          setAnchor(dateKey(ms, tz));
          if (view === "month" || view === "agenda") setView("week");
        }}
        onApplied={(p) => {
          setPanel(null);
          toast.success(p.diff.moved + p.diff.added + p.diff.removed === 0 ? "Plan confirmed" : "Plan applied", { label: "Undo", run: () => undo.mutate(p.planId) });
        }}
      />
    ) : panel?.kind === "suggestions" ? (
      <SuggestionsInspector onClose={() => setPanel(null)} />
    ) : panel?.kind === "capacity" && diagnostics ? (
      <CapacityInspector d={diagnostics} tz={tz} onClose={() => setPanel(null)} />
    ) : panel?.kind === "new" ? (
      <NewBlockInspector start={panel.start} tz={tz} onClose={() => setPanel(null)} />
    ) : panel?.kind === "review" ? (
      <ReviewInspector date={panel.date} tz={tz} onClose={() => setPanel(null)} />
    ) : null;

  // Show the grid (not the empty state) when synced calendar busy time exists.
  const noPlanYet =
    st && !st.appliedPlanId && st.eligibleTasks === 0 && st.pendingRevisionItems === 0 && (data.data?.blocks.length ?? 0) === 0 && (data.data?.busy.length ?? 0) === 0;
  const suggestions = st?.suggestionCount ?? 0;
  const title = view === "day" ? formatKeyLong(anchor) : view === "month" ? fmtMonthYearKey(`${anchor.slice(0, 7)}-01`) : formatRange(days[0]!, days[days.length - 1]!);

  return (
    <Page width="fluid" className="flex h-full flex-col pb-4" aside={aside}>
      <ToolbarSlot
        title="Planner"
        actions={
          <>
            {st?.appliedPlanId && (
              <Tooltip content={`Undo plan change (${shortcutLabel("mod+z")})`}>
                <Button variant="ghost" size="icon-sm" aria-label="Undo plan change" onClick={() => undo.mutate(st.appliedPlanId!)}>
                  <Undo2 />
                </Button>
              </Tooltip>
            )}
            <Tooltip content="Export calendar (.ics)">
              <Button variant="ghost" size="icon-sm" aria-label="Export study blocks as .ics" onClick={exportIcs}>
                <Download />
              </Button>
            </Tooltip>
            <Button variant="secondary" size="sm" icon={<RefreshCw />} loading={preview.isPending} onClick={() => preview.mutate("manual")}>
              {st?.appliedPlanId ? "Replan" : "Generate plan"}
            </Button>
          </>
        }
      />
      <div className="flex min-h-0 flex-1 flex-col gap-3 pt-1">
        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="secondary" onClick={() => setAnchor(today)}>
            Today
          </Button>
          <Button size="icon-sm" variant="ghost" aria-label="Previous" onClick={() => setAnchor(shift(view, anchor, -1))}>
            <ChevronLeft />
          </Button>
          <Button size="icon-sm" variant="ghost" aria-label="Next" onClick={() => setAnchor(shift(view, anchor, 1))}>
            <ChevronRight />
          </Button>
          <h1 className="min-w-0 truncate text-title-3 text-fg" aria-live="polite">
            {title}
          </h1>
          <div className="ml-auto flex items-center gap-2">
            {(st?.missedBlocks ?? 0) > 0 && (
              <Button size="sm" variant="ghost" icon={<ClipboardCheck />} onClick={() => setPanel({ kind: "review", date: today })}>
                Review missed
              </Button>
            )}
            <Button size="sm" variant="ghost" icon={<Plus />} onClick={() => setPanel({ kind: "new", start: Math.ceil((now + 15 * 60_000) / 1_800_000) * 1_800_000 })}>
              Block
            </Button>
            <Segmented<View>
              label="Calendar view"
              value={view}
              onChange={setView}
              options={[
                { value: "day", label: "Day" },
                { value: "week", label: "Week" },
                { value: "month", label: "Month" },
                { value: "agenda", label: "Agenda" },
              ]}
            />
          </div>
        </div>

        <CalendarStaleBanner />
        {suggestions > 0 && !noPlanYet && panel?.kind !== "suggestions" && panel?.kind !== "preview" && (
          <Banner
            tone="info"
            title={`${suggestions === 1 ? "1 suggested study task" : `${suggestions} suggested study tasks`} for upcoming assessments`}
            actions={
              <Button size="sm" variant="secondary" icon={<ListPlus />} onClick={() => setPanel({ kind: "suggestions" })}>
                Review
              </Button>
            }
          >
            Reading and practice derived from each assessment's scope. Nothing is added until you confirm.
          </Banner>
        )}
        {st?.outOfDate && panel?.kind !== "preview" && !st.autoReplan && (
          <Banner
            tone="info"
            title={st.appliedPlanId ? "Plan out of date" : "No plan yet"}
            actions={
              <Button size="sm" variant="secondary" loading={preview.isPending} onClick={() => preview.mutate(st.reason ?? "manual")}>
                {st.appliedPlanId ? "Review changes" : "Generate plan"}
              </Button>
            }
          >
            {st.appliedPlanId ? `${st.reason ? st.reason.charAt(0).toUpperCase() + st.reason.slice(1) : "Your inputs changed"}. Review the proposed changes before anything moves.` : `${st.eligibleTasks} task${st.eligibleTasks === 1 ? "" : "s"} with remaining work can be scheduled into your study windows.`}
          </Banner>
        )}
        {shortfalls.length > 0 && (
          <Banner
            tone="warning"
            title={`${formatDuration(shortfalls[0]!.shortfallS)} short before ${shortfalls[0]!.label} (${formatDate(shortfalls[0]!.deadlineAt, tz)})`}
            actions={
              <Button size="sm" variant="secondary" onClick={() => setPanel({ kind: "capacity" })}>
                See unscheduled
              </Button>
            }
          >
            {formatDuration(unscheduledS)} of work doesn't fit{shortfalls.length > 1 ? `; ${shortfalls.length} deadlines affected` : ""}. Estimates are uncertain — consider reducing scope or changing priorities.
          </Banner>
        )}
        {shortfalls.length === 0 && unscheduledS > 0 && (
          <Banner
            tone="info"
            title={`${formatDuration(unscheduledS)} of work isn't scheduled`}
            actions={
              <Button size="sm" variant="secondary" onClick={() => setPanel({ kind: "capacity" })}>
                See why
              </Button>
            }
          />
        )}
        {conflictBlocks.length > 0 && (
          <Banner
            tone="danger"
            title={`${conflictBlocks.length} study block${conflictBlocks.length > 1 ? "s overlap" : " overlaps"} busy time`}
            actions={
              <Button size="sm" variant="secondary" onClick={() => setPanel({ kind: "block", id: conflictBlocks[0]!.id })}>
                Resolve
              </Button>
            }
          >
            Locked and hand-placed blocks are never moved automatically.
          </Banner>
        )}

        {panel?.kind === "preview" && (
          <div role="status" className="flex shrink-0 items-center gap-2 rounded-md border border-dashed border-accent-soft-border bg-accent-soft px-3 py-2 text-callout text-fg">
            <CircleDotDashed className="size-4 shrink-0 text-accent-text" aria-hidden />
            <span>
              <strong className="font-semibold">Previewing a new plan</strong> · {panel.plan.diff.added} added · {panel.plan.diff.moved} moved · {panel.plan.diff.removed} removed —
              nothing changes until you apply.
            </span>
          </div>
        )}
        {data.isError ? (
          <ErrorState error={data.error} onRetry={() => data.refetch()} />
        ) : !data.data ? (
          <Skeleton className="min-h-0 flex-1" />
        ) : noPlanYet && view !== "month" ? (
          suggestions > 0 ? (
            <EmptyState
              icon={ListPlus}
              title="Review suggested tasks"
              action={
                <>
                  <Button variant="primary" icon={<ListPlus />} onClick={() => setPanel({ kind: "suggestions" })}>
                    Review {suggestions === 1 ? "1 suggestion" : `${suggestions} suggestions`}
                  </Button>
                  <Button variant="link" onClick={() => navigate("/assignments")}>
                    Or add tasks yourself
                  </Button>
                </>
              }
            >
              You have upcoming assessments but no study tasks yet. StudySpace suggested reading and practice from their scope — review them, then generate a plan.
            </EmptyState>
          ) : (
            <EmptyState
              icon={CalendarRange}
              title="Nothing to plan yet"
              action={
                <Button variant="primary" icon={<Plus />} onClick={() => navigate("/assignments")}>
                  Add a deadline or task
                </Button>
              }
            >
              Add an assessment or assignment with a deadline, then generate a plan you can review before it's applied.
            </EmptyState>
          )
        ) : view === "month" ? (
          <MonthView
            days={days}
            monthKey={anchor}
            tz={tz}
            data={data.data}
            now={now}
            onOpenDay={(k) => {
              setAnchor(k);
              setView("day");
            }}
          />
        ) : view === "agenda" ? (
          <AgendaView days={days} tz={tz} data={data.data} now={now} onSelectBlock={(b) => setPanel({ kind: "block", id: b.id })} />
        ) : (
          <WeekGrid
            days={days}
            tz={tz}
            data={data.data}
            now={now}
            hourPx={hourPx}
            proposal={panel?.kind === "preview" ? panel.plan.proposal : null}
            selectedId={panel?.kind === "block" ? panel.id : null}
            compactEmptyDays={!!aside}
            onSelectBlock={(b) => setPanel({ kind: "block", id: b.id })}
            onEmptySlot={(start) => (start > now ? setPanel({ kind: "new", start }) : undefined)}
            onMove={(b, start, end) => move.mutate({ b, start, end })}
          />
        )}
        <p className="shrink-0 text-caption font-normal text-fg-tertiary">
          Times in {data.data?.timezone ?? tz}. Estimated workload is uncertain; the planner never shortens sleep or protected time to fit work.
        </p>
      </div>
    </Page>
  );
}
