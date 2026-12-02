import { periodLabel } from "@/lib/dates";
import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { ChevronLeft, ChevronRight, CircleAlert, Clock, Download, MoreHorizontal, PenLine, Play, Plus, Square, Pause, Timer as TimerIcon, Trash2, TriangleAlert } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { useTimezone } from "@/app/appStore";
import { Button } from "@/components/ui/button";
import { Field, Input, Select } from "@/components/ui/field";
import { Badge, CourseChip, ProvenanceChip } from "@/components/ui/status";
import { Card, EmptyState, ErrorState, Segmented, Skeleton } from "@/components/ui/misc";
import { Dialog, DialogClose, DialogContent, Menu, MenuContent, MenuItem, MenuTrigger, Popover, PopoverContent, PopoverTrigger } from "@/components/ui/overlay";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { formatDate, formatDuration, formatTime } from "@/lib/format";
import { ACTIVITY_LABELS, attributionOf, pendingGaps, timerApi, timerKeys, type Attribution, type SessionDto } from "@/lib/ipc/timer";
import { analyticsApi, shiftAnchor, type RangeKind, type RangeSpec } from "@/lib/ipc/analytics";
import { todayIn, utcToZonedInput, zonedInputToUtc } from "@/lib/zoned";
import { AttributionFields } from "./AttributionFields";
import { ClockDigits, useLiveSeconds } from "./TimerPill";
import { errorText, useTimerActions, useTimerState } from "./useTimer";
import { ManualEntryPanel, SessionEditPanel } from "./SessionPanels";
import { GapBanner } from "./GapBanner";
import { CourseShareBar } from "@/features/analytics/charts";

function StartForm() {
  const actions = useTimerActions();
  const [draft, setDraft] = React.useState<Attribution>({ activity: "other" });
  return (
    <form
      className="mx-auto flex w-full max-w-form flex-col gap-5"
      onSubmit={(e) => {
        e.preventDefault();
        actions.start.mutate(draft);
      }}
    >
      <div className="text-center">
        <ClockDigits seconds={0} className="font-display text-timer text-fg-tertiary" />
      </div>
      <AttributionFields idPrefix="start" value={draft} onChange={setDraft} show={{ title: true, focusGoal: true }} />
      <div className="flex justify-center">
        <Button type="submit" variant="primary" size="lg" icon={<Play />} loading={actions.start.isPending}>
          Start
        </Button>
      </div>
    </form>
  );
}

function StartTimeEditor({ session }: { session: SessionDto }) {
  const tz = useTimezone();
  const [value, setValue] = React.useState(utcToZonedInput(session.startedAt, tz));
  const [open, setOpen] = React.useState(false);
  const [err, setErr] = React.useState<string | null>(null);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <span />
      </PopoverTrigger>
      <PopoverContent align="center">
        <form
          className="flex flex-col gap-3"
          onSubmit={async (e) => {
            e.preventDefault();
            const ms = zonedInputToUtc(value, tz);
            if (ms === null) return setErr("Enter a valid time.");
            try {
              await timerApi.setStart(ms);
              setOpen(false);
            } catch (x) {
              setErr(errorText(x));
            }
          }}
        >
          <Field label="Actual start time" htmlFor="adjust-start" error={err} help={`Times in ${tz}.`}>
            <Input id="adjust-start" type="datetime-local" value={value} onChange={(e) => setValue(e.target.value)} />
          </Field>
          <Button type="submit" variant="primary" size="sm">
            Update start
          </Button>
        </form>
      </PopoverContent>
      <OpenOnEvent onOpen={() => setOpen(true)} />
    </Popover>
  );
}

/** Bridges the overflow menu item to the start-time popover. */
function OpenOnEvent({ onOpen }: { onOpen: () => void }) {
  React.useEffect(() => {
    const h = () => onOpen();
    window.addEventListener("studyspace:edit-start", h);
    return () => window.removeEventListener("studyspace:edit-start", h);
  }, [onOpen]);
  return null;
}

function ActiveTimer({ session }: { session: SessionDto }) {
  const tz = useTimezone();
  const { data } = useTimerState();
  const secs = useLiveSeconds(data);
  const actions = useTimerActions();
  const [title, setTitle] = React.useState(session.title);
  const [discardOpen, setDiscardOpen] = React.useState(false);
  const [attrOpen, setAttrOpen] = React.useState(false);
  const [attr, setAttr] = React.useState<Attribution>(attributionOf(session));
  React.useEffect(() => setTitle(session.title), [session.title]);
  React.useEffect(() => setAttr(attributionOf(session)), [session]);
  const paused = session.state === "paused";
  return (
    <div className="flex flex-col items-center text-center">
      <input
        aria-label="Session title"
        value={title}
        placeholder="Untitled session"
        onChange={(e) => setTitle(e.target.value)}
        onBlur={() => title !== session.title && actions.update.mutate({ ...attributionOf(session), title })}
        onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
        className="w-full max-w-[560px] rounded-md bg-transparent px-2 py-0.5 text-center text-title-2 text-fg placeholder:text-fg-tertiary hover:bg-hover focus:bg-surface focus-visible:outline-[3px] focus-visible:outline-[var(--focus-halo)]"
      />
      <div className="mt-2 flex flex-wrap items-center justify-center gap-1.5">
        {session.courseCode && session.courseColor ? <CourseChip color={session.courseColor} code={session.courseCode} /> : <Badge>Uncategorized</Badge>}
        {session.chapterName && <Badge>{session.chapterName}</Badge>}
        <Badge>{ACTIVITY_LABELS[session.activity]}</Badge>
        <Popover open={attrOpen} onOpenChange={setAttrOpen}>
          <PopoverTrigger asChild>
            <Button variant="ghost" size="sm" icon={<PenLine />}>
              Change
            </Button>
          </PopoverTrigger>
          <PopoverContent align="center" className="w-80">
            <form
              className="flex flex-col gap-3"
              onSubmit={(e) => {
                e.preventDefault();
                actions.update.mutate(attr, { onSuccess: () => setAttrOpen(false) });
              }}
            >
              <p className="text-caption font-normal text-fg-tertiary">Attribution only changes here — switching courses elsewhere never moves this session.</p>
              <AttributionFields compact idPrefix="active" value={attr} onChange={setAttr} show={{}} />
              <Button type="submit" variant="primary" size="sm" loading={actions.update.isPending}>
                Update session
              </Button>
            </form>
          </PopoverContent>
        </Popover>
      </div>
      {session.focusGoal && <p className="mt-2 text-callout text-fg-secondary">Goal: {session.focusGoal}</p>}
      <div className="mt-6 flex items-baseline gap-3" role="timer" aria-live="off" aria-label={`Elapsed ${Math.floor(secs / 60)} minutes`}>
        <ClockDigits seconds={secs} className={cn("font-display text-timer", paused ? "text-fg-secondary" : "text-fg")} />
      </div>
      <div className="mt-2 flex min-h-[22px] items-center gap-2 text-caption font-normal text-fg-tertiary">
        {paused && (
          <span className="inline-flex h-[22px] items-center gap-1 rounded-sm border border-warning-border bg-warning-bg px-2 text-caption text-warning-fg">
            <Pause className="size-3" aria-hidden /> Paused
          </span>
        )}
        <span>
          Started {formatTime(session.startedAt, tz)}
          {session.pausedS >= 60 ? ` · paused ${Math.floor(session.pausedS / 60)} min` : ""}
        </span>
      </div>
      <div className="mt-6 flex items-center gap-2">
        {paused ? (
          <Button variant="primary" size="lg" icon={<Play />} onClick={() => actions.resume.mutate()} loading={actions.resume.isPending}>
            Resume
          </Button>
        ) : (
          <Button variant="primary" size="lg" icon={<Pause />} onClick={() => actions.pause.mutate()} loading={actions.pause.isPending}>
            Pause
          </Button>
        )}
        <Button size="lg" icon={<Square />} onClick={() => actions.stop.mutate()} loading={actions.stop.isPending}>
          Stop
        </Button>
        <Menu>
          <MenuTrigger asChild>
            <Button size="icon-lg" variant="ghost" aria-label="More timer actions">
              <MoreHorizontal />
            </Button>
          </MenuTrigger>
          <MenuContent>
            <MenuItem icon={<Clock />} onSelect={() => window.dispatchEvent(new Event("studyspace:edit-start"))}>
              Edit start time
            </MenuItem>
            <MenuItem icon={<Trash2 />} destructive onSelect={() => setDiscardOpen(true)}>
              Discard session…
            </MenuItem>
          </MenuContent>
        </Menu>
        <StartTimeEditor session={session} />
      </div>
      <DiscardDialog open={discardOpen} onOpenChange={setDiscardOpen} />
    </div>
  );
}

function DiscardDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (v: boolean) => void }) {
  const actions = useTimerActions();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        title="Discard this session?"
        description="The time won't count toward any totals. The record is kept hidden for auditing."
        footer={
          <>
            <DialogClose asChild>
              <Button variant="secondary" autoFocus>
                Cancel
              </Button>
            </DialogClose>
            <Button variant="destructive" loading={actions.discard.isPending} onClick={() => actions.discard.mutate(undefined, { onSuccess: () => onOpenChange(false) })}>
              Discard session
            </Button>
          </>
        }
      />
    </Dialog>
  );
}

function SaveForm({ session }: { session: SessionDto }) {
  const actions = useTimerActions();
  const [attr, setAttr] = React.useState<Attribution>(attributionOf(session));
  const [discardOpen, setDiscardOpen] = React.useState(false);
  const [taskStatus, setTaskStatus] = React.useState<"" | "in_progress" | "partial" | "completed">("");
  return (
    <form
      className="mx-auto flex w-full max-w-form flex-col gap-5"
      onSubmit={(e) => {
        e.preventDefault();
        actions.save.mutate({
          attribution: attr,
          taskProgress: session.taskId && taskStatus ? { taskId: session.taskId, status: taskStatus } : null,
        });
      }}
    >
      <div className="text-center">
        <ClockDigits seconds={session.netS} className="font-display text-timer text-fg" />
        <p className="mt-1 text-caption font-normal text-fg-tertiary">Stopped — review and save. Pauses{pendingGaps(session).length ? " and uncertain time" : ""} are not counted.</p>
      </div>
      <AttributionFields idPrefix="save" value={attr} onChange={setAttr} show={{ title: true, notes: true }} />
      {session.taskId && (
        <Field label="Task progress" htmlFor="save-task" optional help="Logged time never completes a task on its own.">
          <Select id="save-task" value={taskStatus} onChange={(e) => setTaskStatus(e.target.value as typeof taskStatus)}>
            <option value="">Don't change the task</option>
            <option value="in_progress">Still in progress</option>
            <option value="partial">Partly done</option>
            <option value="completed">Completed</option>
          </Select>
        </Field>
      )}
      <div className="flex items-center justify-between">
        <Button variant="destructive-ghost" icon={<Trash2 />} onClick={() => setDiscardOpen(true)}>
          Discard…
        </Button>
        <Button type="submit" variant="primary" size="lg" loading={actions.save.isPending}>
          Save session
        </Button>
      </div>
      <DiscardDialog open={discardOpen} onOpenChange={setDiscardOpen} />
    </form>
  );
}

// ---------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------

function timeRange(s: SessionDto, tz: string) {
  const end = s.endedAt === null ? "now" : formatTime(s.endedAt, tz);
  return `${formatTime(s.startedAt, tz)}–${end}`;
}

function ActiveStateChip({ state }: { state: SessionDto["state"] }) {
  const base = "inline-flex h-[22px] items-center gap-1 rounded-sm border px-2 text-caption [&_svg]:size-3";
  if (state === "running")
    return (
      <span className={cn(base, "border-accent-soft-border bg-accent-soft text-accent-text")}>
        <Play aria-hidden /> Running
      </span>
    );
  if (state === "paused")
    return (
      <span className={cn(base, "border-warning-border bg-warning-bg text-warning-fg")}>
        <Pause aria-hidden /> Paused
      </span>
    );
  return (
    <span className={cn(base, "border-warning-border bg-warning-bg text-warning-fg")}>
      <CircleAlert aria-hidden /> Unsaved
    </span>
  );
}

function HistoryRow({ entry, onOpen }: { entry: { session: SessionDto; secondsInDay: number }; onOpen: () => void }) {
  const tz = useTimezone();
  const s = entry.session;
  const active = s.state !== "saved";
  const gaps = pendingGaps(s).length;
  return (
    <li>
      <button
        type="button"
        onClick={active ? undefined : onOpen}
        disabled={active}
        className="grid min-h-10 w-full grid-cols-[156px_minmax(0,1fr)_auto_96px] @max-[559px]:grid-cols-[112px_minmax(0,1fr)_auto_88px] items-center gap-3 rounded-sm px-2 py-1.5 text-left hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus disabled:hover:bg-transparent"
        aria-label={`${s.title || "Untitled session"}, ${timeRange(s, tz)}, ${formatDuration(entry.secondsInDay)}${active ? ", in progress" : ", edit"}`}
      >
        <span className="whitespace-nowrap text-callout tabular-nums text-fg-secondary">{timeRange(s, tz)}</span>
        <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
          <span className="min-w-[10rem] flex-1 truncate text-body text-fg @min-[560px]:flex-none">{s.title || "Untitled session"}</span>
          <span className="hidden @max-[559px]:inline-flex">
            {s.courseCode && s.courseColor ? <CourseChip color={s.courseColor} code={s.courseCode} /> : <Badge>Uncategorized</Badge>}
          </span>
          {s.edited && <ProvenanceChip kind="edited" />}
          {gaps > 0 && (
            <span className="inline-flex h-[22px] shrink-0 items-center gap-1 rounded-sm border border-warning-border bg-warning-bg px-2 text-caption text-warning-fg">
              <TriangleAlert className="size-3" aria-hidden /> Uncertain time
            </span>
          )}
        </span>
        <span className="flex shrink-0 items-center gap-1.5 @max-[559px]:hidden">
          {s.courseCode && s.courseColor ? <CourseChip color={s.courseColor} code={s.courseCode} /> : <Badge>Uncategorized</Badge>}
          <span className="w-24 truncate text-caption font-normal text-fg-tertiary @max-[680px]:hidden">{ACTIVITY_LABELS[s.activity]}</span>
        </span>
        <span className="flex justify-end text-right text-callout tabular-nums text-fg">
          {active ? <ActiveStateChip state={s.state} /> : formatDuration(entry.secondsInDay)}
        </span>
      </button>
      {s.segments.length > 0 && (
        <ul className="pb-1 pl-8" aria-label="Split">
          {s.segments.map((g) => (
            <li key={g.id} className="flex h-7 items-center gap-2 text-caption font-normal text-fg-secondary">
              <span className="text-fg-tertiary" aria-hidden>
                ↳
              </span>
              <span className="truncate">{[g.courseCode, g.chapterName, g.activity ? ACTIVITY_LABELS[g.activity] : null].filter(Boolean).join(" · ") || "Session attribution"}</span>
              <span className="ml-auto pr-2 tabular-nums">{formatDuration(g.allocationS)}</span>
            </li>
          ))}
          {(() => {
            const rest = s.netS - s.segments.reduce((a, g) => a + g.allocationS, 0);
            return rest > 0 ? (
              <li className="flex h-7 items-center gap-2 text-caption font-normal text-fg-tertiary">
                <span aria-hidden>↳</span>
                <span>Unallocated · counts toward the session's own course</span>
                <span className="ml-auto pr-2 tabular-nums">{formatDuration(rest)}</span>
              </li>
            ) : null;
          })()}
        </ul>
      )}
    </li>
  );
}

export function TimerPage() {
  const tz = useTimezone();
  const { data: timer, isLoading } = useTimerState();
  const [kind, setKind] = React.useState<Exclude<RangeKind, "semester" | "custom">>("week");
  const [anchor, setAnchor] = React.useState(() => todayIn(tz));
  const [panel, setPanel] = React.useState<{ mode: "manual" } | { mode: "edit"; id: string } | null>(null);
  const spec: RangeSpec = { kind, anchor, includeArchived: true };
  const history = useQuery({ queryKey: [...timerKeys.history, spec], queryFn: () => analyticsApi.history(spec) });
  const analytics = useQuery({ queryKey: [...timerKeys.analytics, spec], queryFn: () => analyticsApi.time(spec) });
  const session = timer?.session ?? null;
  const isToday = anchor === todayIn(tz);

  const exportCsv = async () => {
    try {
      const path = await saveDialog({ defaultPath: `studyspace-time-${history.data?.range.startDate ?? anchor}.csv`, filters: [{ name: "CSV", extensions: ["csv"] }] });
      if (!path) return;
      const rows = await analyticsApi.exportCsv(spec, path);
      toast.success(`Exported ${rows} session${rows === 1 ? "" : "s"}`);
    } catch (e) {
      toast.error(errorText(e, "Export failed."));
    }
  };

  const aside = panel ? (
    panel.mode === "manual" ? (
      <ManualEntryPanel onClose={() => setPanel(null)} />
    ) : (
      <SessionEditPanel id={panel.id} onClose={() => setPanel(null)} />
    )
  ) : null;

  return (
    <Page aside={aside}>
      <ToolbarSlot title="Timer" />
      <div className="flex flex-col gap-4 pt-2">
        {session && <GapBanner session={session} onEdit={() => window.dispatchEvent(new Event("studyspace:edit-start"))} />}
        <Card className="px-8 py-10">
          {isLoading ? (
            <Skeleton className="mx-auto h-24 w-72" />
          ) : !session ? (
            <StartForm />
          ) : session.state === "stopped_pending_save" ? (
            <SaveForm session={session} />
          ) : (
            <ActiveTimer session={session} />
          )}
        </Card>
      </div>

      <section className="mt-10" aria-labelledby="history-title">
        <div className="mb-3 flex flex-wrap items-center gap-3">
          <h2 id="history-title" className="text-title-2 text-fg">
            History
          </h2>
          <Segmented
            label="History range"
            value={kind}
            onChange={(k) => setKind(k)}
            options={[
              { value: "day", label: "Day" },
              { value: "week", label: "Week" },
              { value: "month", label: "Month" },
            ]}
          />
          <div className="flex items-center gap-1">
            <Button size="icon-sm" variant="ghost" aria-label="Previous period" onClick={() => setAnchor(shiftAnchor(anchor, kind, -1))}>
              <ChevronLeft />
            </Button>
            <span className="min-w-40 text-center text-callout font-medium tabular-nums text-fg">{history.data?.range ? periodLabel(history.data.range) : " "}</span>
            <Button size="icon-sm" variant="ghost" aria-label="Next period" onClick={() => setAnchor(shiftAnchor(anchor, kind, 1))}>
              <ChevronRight />
            </Button>
            {!isToday && (
              <Button size="sm" variant="ghost" onClick={() => setAnchor(todayIn(tz))}>
                Today
              </Button>
            )}
          </div>
          <div className="ml-auto flex items-center gap-2">
            <Button size="sm" variant="ghost" icon={<Download />} onClick={exportCsv} disabled={!history.data?.days.length}>
              Export CSV
            </Button>
            <Button size="sm" variant="secondary" icon={<Plus />} onClick={() => setPanel({ mode: "manual" })}>
              Add manually
            </Button>
          </div>
        </div>

        {history.isError ? (
          <ErrorState error={history.error} onRetry={() => history.refetch()} className="pt-6" />
        ) : !history.data ? (
          <Skeleton className="h-40" />
        ) : history.data.days.length === 0 ? (
          <EmptyState icon={TimerIcon} title="No study time logged in this period" className="pt-8">
            Start the timer from anywhere, or add a session you forgot to time.
          </EmptyState>
        ) : (
          <Card className="@container px-3 py-2">
            {history.data.days.map((d) => {
              const dayMs = Date.parse(d.date + "T12:00:00Z");
              const label = d.date === todayIn(tz) ? "Today" : formatDate(dayMs, "UTC");
              return (
                <section key={d.date} aria-label={label} className="border-b border-line-subtle py-2 last:border-0">
                  <header className="flex h-8 items-center justify-between px-2">
                    <h3 className="text-callout font-semibold text-fg">{label}</h3>
                    <span className="text-callout tabular-nums text-fg-secondary">{formatDuration(d.totalS)}</span>
                  </header>
                  <ul>
                    {d.entries.map((e) => (
                      <HistoryRow key={`${d.date}-${e.session.id}`} entry={e} onOpen={() => setPanel({ mode: "edit", id: e.session.id })} />
                    ))}
                  </ul>
                </section>
              );
            })}
          </Card>
        )}
        {analytics.data && analytics.data.totalS > 0 && (
          <div className="mt-6">
            <CourseShareBar data={analytics.data} title={`Hours by course · ${history.data?.range ? periodLabel(history.data.range) : ""}`} />
          </div>
        )}
      </section>
    </Page>
  );
}
