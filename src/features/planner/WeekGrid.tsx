import { fmtTimeRange } from "@/lib/dates";
import * as React from "react";
import { ArrowRight, CalendarDays, CircleCheck, CircleDotDashed, ClipboardList, Flag, Lock, Minus, Moon, Play, SkipForward, TriangleAlert } from "lucide-react";
import { cn } from "@/lib/cn";
import { formatTime, minutesToHHMM } from "@/lib/format";
import { Tooltip } from "@/components/ui/overlay";
import type { BlockView, BusyView, DeadlineView, PlannerView, ProposedBlock } from "@/lib/ipc/planner";
import type { ColorKey } from "@/lib/ipc/types";
import { layoutLanes, minuteToY, segmentsForDay, snapMinutes, visibleHours } from "./geometry";
import { addDays, dateKey, dayStart, wallMinute, zonedParts } from "./zoned";

type Item =
  | { id: string; kind: "block"; start: number; end: number; block: BlockView }
  | { id: string; kind: "busy"; start: number; end: number; busy: BusyView }
  | { id: string; kind: "proposed"; start: number; end: number; proposed: ProposedBlock }
  | { id: string; kind: "ghost"; start: number; end: number; block: BlockView; moved: boolean };

const WEEKDAY_LONG = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/** "9:00 – 11:00 a.m." — app-wide locale-aware range (lib/dates). */
export function timeRange(start: number, end: number, tz: string) {
  return fmtTimeRange(start, end, tz);
}

/** Compact "11–12:30" style range (minutes only when non-zero) for narrow calendar blocks. */
export function compactRange(start: number, end: number, tz: string) {
  const t = (ms: number) => {
    const d = new Date(ms);
    const min = Number(new Intl.DateTimeFormat("en-US", { timeZone: tz, minute: "numeric" }).format(d));
    return new Intl.DateTimeFormat(undefined, { timeZone: tz, hour: "numeric", minute: min ? "2-digit" : undefined }).format(d);
  };
  return `${t(start)}–${t(end)}`;
}

const hourFmt = new Intl.DateTimeFormat(undefined, { timeZone: "UTC", hour: "numeric" });
function hourLabel(h: number): string {
  return hourFmt.format(new Date(Date.UTC(2000, 0, 1, h)));
}

function dayHeader(key: string, narrow: boolean): string {
  const d = new Date(`${key}T12:00:00Z`);
  if (narrow) return new Intl.DateTimeFormat(undefined, { timeZone: "UTC", weekday: "narrow" }).format(d);
  return new Intl.DateTimeFormat(undefined, { timeZone: "UTC", weekday: "short", day: "numeric" }).format(d);
}

function blockKindLabel(b: BlockView, now: number): string {
  if (b.conflict) return "Conflicting study block";
  if (b.state === "completed") return "Completed study block";
  if (b.state === "skipped") return "Skipped study block";
  if (b.state === "missed") return "Missed study block";
  if (b.state === "in_progress" || (b.state === "planned" && b.start <= now && now < b.end)) return "In-progress study block";
  if (b.locked) return "Locked study block";
  return "Planned study block";
}

export function blockAriaLabel(b: BlockView, tz: string, now: number): string {
  const p = zonedParts(b.start, tz);
  return `${blockKindLabel(b, now)}, ${b.title}${b.courseCode ? `, ${b.courseCode}` : ""}, ${WEEKDAY_LONG[p.weekday]} ${formatTime(b.start, tz)} to ${formatTime(b.end, tz)}`;
}

export function DeadlineIcon({ kind, className }: { kind: DeadlineView["kind"]; className?: string }) {
  return kind === "assessment" ? <Flag className={className} aria-hidden /> : <ClipboardList className={className} aria-hidden />;
}

export interface WeekGridProps {
  days: string[];
  tz: string;
  data: PlannerView;
  now: number;
  hourPx: number;
  proposal?: ProposedBlock[] | null;
  selectedId: string | null;
  /** Collapse days with no study window and nothing scheduled (used while an inspector is open). */
  compactEmptyDays?: boolean;
  onSelectBlock: (b: BlockView) => void;
  onEmptySlot: (start: number) => void;
  onMove: (b: BlockView, start: number, end: number) => void;
}

interface Drag {
  id: string;
  mode: "move" | "resize";
  originY: number;
  dayIndex: number;
  dMin: number;
  dDay: number;
  dxPx: number;
}

export function WeekGrid({ days, tz, data, now, hourPx, proposal, selectedId, compactEmptyDays, onSelectBlock, onEmptySlot, onMove }: WeekGridProps) {
  const rangeStart = dayStart(days[0]!, tz);
  const rangeEnd = dayStart(addDays(days[days.length - 1]!, 1), tz);
  const timedBusy = data.busy.filter((b) => !b.allDay);
  const allDayBusy = data.busy.filter((b) => b.allDay);
  const previewing = !!proposal;

  const [firstHour, lastHour] = React.useMemo(() => {
    const spans = [
      ...data.windows.map(([s, e]) => ({ start: s, end: e })),
      ...data.blocks.map((b) => ({ start: b.start, end: b.end })),
      ...(proposal ?? []).map((b) => ({ start: b.start, end: b.end })),
    ].filter((s) => s.end > rangeStart && s.start < rangeEnd);
    return visibleHours(spans, tz);
  }, [data, proposal, rangeStart, rangeEnd, tz]);
  const hours = Array.from({ length: lastHour - firstHour }, (_, i) => firstHour + i);
  const height = (lastHour - firstHour) * hourPx;

  const sleep = data.protected.find((p) => p.kind === "sleep");
  const hiddenLabel = sleep ? `Sleep ${minutesToHHMM(wallMinute(sleep.start, tz))}–${minutesToHHMM(wallMinute(sleep.end, tz))}` : `Outside ${minutesToHHMM(firstHour * 60)}–${minutesToHHMM(lastHour * 60)}`;

  const colRefs = React.useRef<(HTMLDivElement | null)[]>([]);
  const [drag, setDrag] = React.useState<Drag | null>(null);

  const { replanned, movedTasks } = React.useMemo(() => {
    if (!proposal) return { replanned: new Set<string>(), movedTasks: new Set<string>() };
    const preserved = new Set(proposal.map((p) => p.preservedFrom).filter(Boolean) as string[]);
    const newTasks = new Set(proposal.filter((p) => !p.preservedFrom).map((p) => p.taskId));
    return {
      replanned: new Set(data.blocks.filter((b) => b.state === "planned" && !b.locked && b.origin === "scheduler" && b.start >= now && !preserved.has(b.id)).map((b) => b.id)),
      movedTasks: newTasks,
    };
  }, [proposal, data.blocks, now]);

  const dayItems = React.useMemo(() => {
    const out = new Map<string, Item[]>();
    for (const k of days) {
      const ds = dayStart(k, tz);
      const de = dayStart(addDays(k, 1), tz);
      const items: Item[] = [];
      for (const b of data.blocks) {
        if (b.end <= ds || b.start >= de) continue;
        if (replanned.has(b.id)) items.push({ id: `ghost:${b.id}`, kind: "ghost", start: b.start, end: b.end, block: b, moved: !!b.taskId && movedTasks.has(b.taskId) });
        else items.push({ id: b.id, kind: "block", start: b.start, end: b.end, block: b });
      }
      for (const b of timedBusy) if (b.end > ds && b.start < de) items.push({ id: `busy:${b.id}`, kind: "busy", start: b.start, end: b.end, busy: b });
      for (const p of proposal ?? []) if (!p.preservedFrom && p.end > ds && p.start < de) items.push({ id: `p:${p.taskId}:${p.start}`, kind: "proposed", start: p.start, end: p.end, proposed: p });
      out.set(k, items);
    }
    return out;
  }, [days, tz, data, proposal, replanned, movedTasks, timedBusy]);

  const windowsByDay = (k: string) =>
    segmentsForDay(
      data.windows.map(([s, e], i) => ({ id: `w${i}`, start: s, end: e })),
      dayStart(k, tz),
      dayStart(addDays(k, 1), tz),
      tz,
    );
  const collapsed = days.map((k) => !!compactEmptyDays && days.length > 1 && (dayItems.get(k)?.length ?? 0) === 0 && windowsByDay(k).length === 0);
  const cols = `56px ${days.map((_, i) => (collapsed[i] ? "40px" : "minmax(0, 1fr)")).join(" ")}`;

  const onPointerDown = (e: React.PointerEvent, b: BlockView, dayIndex: number, mode: Drag["mode"]) => {
    if (previewing || b.state !== "planned" || b.start < now || e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    setDrag({ id: b.id, mode, originY: e.clientY, dayIndex, dMin: 0, dDay: 0, dxPx: 0 });
  };
  const onPointerMove = (e: React.PointerEvent) => {
    if (!drag) return;
    const dMin = snapMinutes(((e.clientY - drag.originY) / hourPx) * 60);
    let dDay = 0;
    if (drag.mode === "move") {
      const idx = colRefs.current.findIndex((el) => {
        if (!el) return false;
        const r = el.getBoundingClientRect();
        return e.clientX >= r.left && e.clientX < r.right;
      });
      if (idx >= 0) dDay = idx - drag.dayIndex;
    }
    if (dMin !== drag.dMin || dDay !== drag.dDay) {
      const from = colRefs.current[drag.dayIndex]?.getBoundingClientRect().left ?? 0;
      const to = colRefs.current[drag.dayIndex + dDay]?.getBoundingClientRect().left ?? from;
      setDrag({ ...drag, dMin, dDay, dxPx: to - from });
    }
  };
  const finishDrag = (b: BlockView) => {
    if (!drag || drag.id !== b.id) return;
    const d = drag;
    setDrag(null);
    if (d.dMin === 0 && d.dDay === 0) return onSelectBlock(b);
    const len = b.end - b.start;
    if (d.mode === "move") {
      const start = b.start + d.dMin * 60_000 + d.dDay * 86_400_000;
      onMove(b, start, start + len);
    } else {
      onMove(b, b.start, Math.max(b.start + 15 * 60_000, b.end + d.dMin * 60_000));
    }
  };
  const onKeyDown = (e: React.KeyboardEvent, b: BlockView) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onSelectBlock(b);
      return;
    }
    if (!e.altKey || previewing || b.state !== "planned" || b.start < now) return;
    const step = 15 * 60_000;
    let start = b.start;
    let end = b.end;
    if (e.key === "ArrowUp" && e.shiftKey) end -= step;
    else if (e.key === "ArrowDown" && e.shiftKey) end += step;
    else if (e.key === "ArrowUp") (start -= step), (end -= step);
    else if (e.key === "ArrowDown") (start += step), (end += step);
    else if (e.key === "ArrowLeft") (start -= 86_400_000), (end -= 86_400_000);
    else if (e.key === "ArrowRight") (start += 86_400_000), (end += 86_400_000);
    else return;
    e.preventDefault();
    if (end - start >= 15 * 60_000) onMove(b, start, end);
  };

  const todayKey = dateKey(now, tz);
  const nowMin = wallMinute(now, tz);
  const hasDeadlines = data.deadlines.some((d) => d.dueAt >= rangeStart && d.dueAt < rangeEnd);

  return (
    <div className={cn("flex min-h-0 flex-1 select-none flex-col overflow-hidden rounded-lg border border-line bg-surface", drag && "cursor-grabbing")}>
      {/* Day header + all-day busy */}
      <div className="grid shrink-0 border-b border-line-subtle" style={{ gridTemplateColumns: cols }}>
        <div />
        {days.map((k, i) => {
          const isToday = k === todayKey;
          const ds = dayStart(k, tz);
          const allDay = allDayBusy.filter((b) => b.end > ds && b.start < dayStart(addDays(k, 1), tz));
          return (
            <div key={k} className="min-w-0 border-l border-line-subtle px-2 py-2">
              <p
                className={cn("flex items-center gap-1.5 truncate text-callout font-medium", isToday ? "text-accent-text" : "text-fg")}
                aria-current={isToday ? "date" : undefined}
                title={collapsed[i] ? dayHeader(k, false) : undefined}
              >
                {isToday && <span className="size-1.5 shrink-0 rounded-pill bg-accent" aria-hidden />}
                {dayHeader(k, collapsed[i]!)}
                {isToday && <span className="sr-only">, today</span>}
              </p>
              {!collapsed[i] &&
                allDay.map((b) => (
                  <Tooltip key={b.id} content={`${b.label} · ${b.calendar}`}>
                    <p tabIndex={0} className="hatch-busy mt-1 truncate rounded-xs bg-block-busy px-1.5 text-caption text-fg-secondary">
                      <CalendarDays className="mr-1 inline size-3 align-[-2px]" aria-hidden />
                      {b.label}
                    </p>
                  </Tooltip>
                ))}
            </div>
          );
        })}
      </div>
      {/* Sticky deadline strip: deadlines never scroll out of view (design review #3, P1-3). */}
      {hasDeadlines && (
        <div className="grid shrink-0 border-b border-line-subtle bg-window" style={{ gridTemplateColumns: cols }}>
          <span className="flex items-center justify-end pr-2 text-micro text-fg-tertiary">Due</span>
          {days.map((k, i) => {
            const ds = dayStart(k, tz);
            const ds2 = dayStart(addDays(k, 1), tz);
            const dl = data.deadlines.filter((d) => d.dueAt >= ds && d.dueAt < ds2);
            return (
              <div key={k} className="flex min-w-0 flex-col gap-0.5 border-l border-line-subtle px-1 py-1">
                {dl.map((d) => {
                  const label = `${d.kind === "assessment" ? "Assessment" : "Assignment"}: ${d.courseCode} ${d.title}, due ${d.dateOnly ? "end of day" : formatTime(d.dueAt, tz)}`;
                  return (
                    <Tooltip key={d.id} content={label}>
                      <span
                        tabIndex={0}
                        aria-label={label}
                        className={cn(
                          "flex min-w-0 items-center gap-1 truncate rounded-pill border bg-raised px-1.5 text-micro",
                          d.kind === "assessment" ? "border-danger-border text-danger-fg" : "border-warning-border text-warning-fg",
                        )}
                      >
                        <DeadlineIcon kind={d.kind} className="size-3 shrink-0" />
                        {!collapsed[i] && (
                          <span className="truncate">
                            {d.courseCode} {d.title} · {d.dateOnly ? "end of day" : formatTime(d.dueAt, tz)}
                          </span>
                        )}
                      </span>
                    </Tooltip>
                  );
                })}
              </div>
            );
          })}
        </div>
      )}
      {firstHour > 0 && (
        <div className="flex h-6 shrink-0 items-center gap-1.5 border-b border-line-subtle bg-planner-offhours pl-16 text-caption font-normal text-fg-tertiary">
          <Moon className="size-3" aria-hidden />
          {hiddenLabel} · hidden
        </div>
      )}
      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain" onPointerMove={onPointerMove}>
        <div className="relative grid" style={{ gridTemplateColumns: cols, height }}>
          <div className="relative">
            {hours.map((h) => (
              <span key={h} className="absolute right-2 -translate-y-1/2 whitespace-nowrap text-micro font-medium tabular-nums text-fg-tertiary" style={{ top: (h - firstHour) * hourPx }}>
                {h === firstHour ? "" : hourLabel(h)}
              </span>
            ))}
            {days.includes(todayKey) && nowMin >= firstHour * 60 && nowMin < lastHour * 60 && (
              <span className="absolute right-1 z-20 -translate-y-1/2 rounded-pill bg-planner-now px-1.5 text-micro font-semibold text-white" style={{ top: minuteToY(nowMin, firstHour, hourPx) }}>
                Now
              </span>
            )}
          </div>
          {days.map((k, dayIndex) => {
            const ds = dayStart(k, tz);
            const de = dayStart(addDays(k, 1), tz);
            const laid = layoutLanes(segmentsForDay(dayItems.get(k) ?? [], ds, de, tz));
            const deadlines = data.deadlines.filter((d) => d.dueAt >= ds && d.dueAt < de);
            return (
              <div
                key={k}
                ref={(el) => {
                  colRefs.current[dayIndex] = el;
                }}
                className="@container relative border-l border-line-subtle bg-planner-offhours"
                onClick={(e) => {
                  if (previewing || e.target !== e.currentTarget) return;
                  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
                  const min = Math.floor((((e.clientY - r.top) / hourPx) * 60 + firstHour * 60) / 30) * 30;
                  onEmptySlot(ds + min * 60_000);
                }}
              >
                {windowsByDay(k).map((w) => (
                  <div key={w.item.id} className="pointer-events-none absolute inset-x-0 bg-surface" style={{ top: minuteToY(w.startMin, firstHour, hourPx), height: ((w.endMin - w.startMin) / 60) * hourPx }} />
                ))}
                {hours.map((h) => (
                  <div key={h} className="pointer-events-none absolute inset-x-0 border-t border-planner-gridline" style={{ top: (h - firstHour) * hourPx }} />
                ))}
                {!collapsed[dayIndex] &&
                  laid.map(({ seg, lane, lanes }) => {
                    const it = seg.item;
                    const top = minuteToY(Math.max(seg.startMin, firstHour * 60), firstHour, hourPx);
                    const bottom = minuteToY(Math.min(seg.endMin, lastHour * 60), firstHour, hourPx);
                    if (bottom <= 0 || top >= height) return null;
                    const h = Math.max(14, bottom - top - 2);
                    let style: React.CSSProperties = { top: top + 1, height: h, left: `calc(${(lane / lanes) * 100}% + 2px)`, width: `calc(${100 / lanes}% - 4px)` };
                    if (it.kind === "block" && drag?.id === it.id) {
                      style =
                        drag.mode === "move"
                          ? { ...style, transform: `translate(${drag.dxPx}px, ${(drag.dMin / 60) * hourPx}px)`, zIndex: 30 }
                          : { ...style, height: Math.max(14, h + (drag.dMin / 60) * hourPx), zIndex: 30 };
                    }
                    if (it.kind === "busy") return <BusyChip key={it.id} b={it.busy} style={style} tz={tz} h={h} />;
                    if (it.kind === "proposed") return <ProposedChip key={it.id} p={it.proposed} style={style} tz={tz} h={h} />;
                    if (it.kind === "ghost") return <GhostChip key={it.id} b={it.block} moved={it.moved} style={style} h={h} tz={tz} />;
                    const b = it.block;
                    return (
                      <BlockChip
                        key={it.id}
                        b={b}
                        tz={tz}
                        now={now}
                        style={style}
                        h={h}
                        dimmed={previewing}
                        selected={selectedId === b.id}
                        draggable={!previewing && b.state === "planned" && b.start >= now}
                        onPointerDown={(e) => onPointerDown(e, b, dayIndex, "move")}
                        onResizeDown={(e) => onPointerDown(e, b, dayIndex, "resize")}
                        onPointerUp={() => (drag ? finishDrag(b) : onSelectBlock(b))}
                        onKeyDown={(e) => onKeyDown(e, b)}
                      />
                    );
                  })}
                {deadlines
                  .filter((d) => !d.dateOnly && wallMinute(d.dueAt, tz) >= firstHour * 60 && wallMinute(d.dueAt, tz) < lastHour * 60)
                  .map((d) => (
                    <div key={d.id} className="pointer-events-none absolute inset-x-0 z-10 py-0.5" style={{ top: minuteToY(wallMinute(d.dueAt, tz), firstHour, hourPx) - 2 }} aria-hidden>
                      <div className={cn("h-0.5 shadow-[0_0_0_2px_var(--bg-surface)]", d.kind === "assessment" ? "bg-danger-solid" : "bg-warning-solid")} />
                    </div>
                  ))}
                {k === todayKey && nowMin >= firstHour * 60 && nowMin < lastHour * 60 && (
                  <div className="pointer-events-none absolute inset-x-0 z-20 h-px bg-planner-now" style={{ top: minuteToY(nowMin, firstHour, hourPx) }} aria-hidden />
                )}
              </div>
            );
          })}
        </div>
      </div>
      {lastHour < 24 && firstHour === 0 && <div className="h-6 shrink-0 border-t border-line-subtle bg-planner-offhours px-16 text-caption leading-6 text-fg-tertiary">{hiddenLabel} · hidden</div>}
    </div>
  );
}

/** Lines available for the title given the chip height (16px lines, 8px padding, optional time line). */
function titleLines(h: number, withTime: boolean): number {
  return Math.max(1, Math.floor((h - 8 - (withTime ? 16 : 0) - 14) / 16));
}

const chipBase = "absolute overflow-hidden text-left text-caption outline-none [-webkit-user-drag:none] focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus";

/**
 * Narrow columns can't afford "FIN 301 · Ch 5 Round 2 — …": the course is already
 * identified by colour, the code line and the accessible name, so show the task part.
 */
export function displayTitle(title: string, code?: string | null): string {
  if (!code) return title;
  const t = title.trimStart();
  if (!t.startsWith(code)) return title;
  const rest = t.slice(code.length).replace(/^\s*[·:—–-]\s*/, "");
  return rest.length > 0 ? rest : title;
}

function ChipBody({
  icon,
  code,
  title,
  time,
  h,
  titleClass,
  timeUnderTitle,
}: {
  icon?: React.ReactNode;
  code?: string | null;
  title: string;
  time?: string | null;
  h: number;
  titleClass?: string;
  /** Stack the time directly under the title (busy blocks) instead of pinning it to the bottom. */
  timeUnderTitle?: boolean;
}) {
  const short = h < 28;
  const showTime = !!time && h >= 56;
  return (
    <div className={cn("flex h-full flex-col pl-2 pr-1", short ? "justify-center" : "pt-1")}>
      {!short && code && <p className="hidden truncate text-micro font-semibold text-course @[110px]:block">{code}</p>}
      <p className={cn("flex items-start gap-1 font-medium leading-4", titleClass)}>
        {icon}
        <span className="min-w-0 break-words" style={{ display: "-webkit-box", WebkitBoxOrient: "vertical", WebkitLineClamp: short ? 1 : titleLines(h, showTime), overflow: "hidden" }}>
          {displayTitle(title, code)}
        </span>
      </p>
      {showTime && <p className={cn("truncate font-normal tabular-nums text-fg-secondary", timeUnderTitle ? "mt-0.5" : "mt-auto pb-1")}>{time}</p>}
    </div>
  );
}

function BlockChip({
  b,
  tz,
  now,
  style,
  h,
  dimmed,
  selected,
  draggable,
  onPointerDown,
  onResizeDown,
  onPointerUp,
  onKeyDown,
}: {
  b: BlockView;
  tz: string;
  now: number;
  style: React.CSSProperties;
  h: number;
  dimmed: boolean;
  selected: boolean;
  draggable: boolean;
  onPointerDown: (e: React.PointerEvent) => void;
  onResizeDown: (e: React.PointerEvent) => void;
  onPointerUp: () => void;
  onKeyDown: (e: React.KeyboardEvent) => void;
}) {
  const inProgress = b.state === "in_progress" || (b.state === "planned" && b.start <= now && now < b.end);
  const done = b.state === "completed";
  const skipped = b.state === "skipped" || b.state === "missed";
  const color = (b.courseColor ?? "slate") as ColorKey;
  let cls: string;
  if (b.conflict) cls = "hatch-conflict bg-danger-bg border-[1.5px] border-danger-solid text-fg";
  else if (done) cls = "bg-inset border border-line text-fg-secondary";
  else if (skipped) cls = "bg-transparent border border-dashed border-line text-fg-tertiary";
  else if (b.locked) cls = "bg-course-tint border-[1.5px] border-course text-fg";
  else if (inProgress) cls = "bg-course-tint border border-accent text-fg";
  else cls = "bg-course-tint border border-course-tint-border text-fg";
  const icon = b.conflict ? (
    <TriangleAlert className="mt-0.5 size-3 shrink-0 text-danger-fg" aria-hidden />
  ) : done ? (
    <CircleCheck className="mt-0.5 size-3 shrink-0 text-success-fg" aria-hidden />
  ) : skipped ? (
    <SkipForward className="mt-0.5 size-3 shrink-0" aria-hidden />
  ) : inProgress ? (
    <Play className="mt-0.5 size-3 shrink-0 text-accent-text" aria-hidden />
  ) : b.locked ? (
    <Lock className="mt-0.5 size-3 shrink-0 text-fg-secondary" aria-hidden />
  ) : undefined;
  const suffix = b.conflict && b.conflictWith ? ` · overlaps ${b.conflictWith}` : done ? " · Done" : skipped ? (b.state === "missed" ? " · Missed" : " · Skipped") : inProgress ? " · Now" : "";
  return (
    <div
      role="button"
      tabIndex={0}
      data-course={color}
      aria-label={blockAriaLabel(b, tz, now)}
      aria-pressed={selected}
      onPointerDown={onPointerDown}
      onPointerUp={onPointerUp}
      onKeyDown={onKeyDown}
      className={cn(chipBase, h < 30 ? "rounded-xs" : "rounded-sm", cls, selected && "border-accent shadow-2", draggable && "touch-none", dimmed && "opacity-60")}
      style={style}
    >
      {!skipped && <span className={cn("absolute inset-y-0 left-0 w-[3px] bg-course", done && "opacity-50")} aria-hidden />}
      <ChipBody icon={icon} code={b.courseCode} title={b.title} time={`${timeRange(b.start, b.end, tz)}${suffix}`} h={h} />
      {draggable && h >= 28 && <span onPointerDown={onResizeDown} className="absolute inset-x-0 bottom-0 h-1.5 cursor-ns-resize" aria-hidden />}
    </div>
  );
}

function BusyChip({ b, style, tz, h }: { b: BusyView; style: React.CSSProperties; tz: string; h: number }) {
  return (
    <Tooltip content={`${b.label} · ${b.calendar} · ${timeRange(b.start, b.end, tz)}`}>
      <div role="note" tabIndex={-1} aria-label={`Busy, ${b.label}, ${b.calendar}, ${timeRange(b.start, b.end, tz)}`} className={cn(chipBase, "hatch-busy rounded-sm bg-block-busy text-fg-secondary")} style={style}>
        <ChipBody icon={<CalendarDays className="mt-0.5 size-3 shrink-0" aria-hidden />} title={b.label} time={compactRange(b.start, b.end, tz)} h={h} titleClass="font-normal" timeUnderTitle />
      </div>
    </Tooltip>
  );
}

function ProposedChip({ p, style, tz, h }: { p: ProposedBlock; style: React.CSSProperties; tz: string; h: number }) {
  return (
    <div
      role="note"
      data-course={p.courseColor}
      aria-label={`Proposed study block, ${p.title}, ${p.courseCode}, ${timeRange(p.start, p.end, tz)}`}
      className={cn(chipBase, "rounded-sm border-[1.5px] border-dashed border-course bg-surface text-fg")}
      style={style}
    >
      <ChipBody icon={<CircleDotDashed className="mt-0.5 size-3 shrink-0 text-course" aria-hidden />} code={p.courseCode} title={p.title} time={timeRange(p.start, p.end, tz)} h={h} />
    </div>
  );
}

function GhostChip({ b, moved, style, h, tz }: { b: BlockView; moved: boolean; style: React.CSSProperties; h: number; tz: string }) {
  return (
    <div
      role="note"
      aria-label={`${moved ? "Moving to a new time" : "Removed"}: ${b.title}, ${timeRange(b.start, b.end, tz)}`}
      className={cn(chipBase, "rounded-sm border border-dashed border-line text-fg-tertiary")}
      style={style}
    >
      <ChipBody
        icon={moved ? <ArrowRight className="mt-0.5 size-3 shrink-0" aria-hidden /> : <Minus className="mt-0.5 size-3 shrink-0" aria-hidden />}
        title={b.title}
        h={h}
        titleClass={cn("font-normal", !moved && "line-through decoration-fg-tertiary/60")}
      />
    </div>
  );
}
