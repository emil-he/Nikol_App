import * as React from "react";
import { CalendarDays, CircleCheck, CircleDotDashed, Flag, Lock, Moon, Play, SkipForward, TriangleAlert } from "lucide-react";
import { cn } from "@/lib/cn";
import { formatTime, minutesToHHMM } from "@/lib/format";
import type { BlockView, BusyView, DeadlineView, LabeledInterval, PlannerView, ProposedBlock } from "@/lib/ipc/planner";
import type { ColorKey } from "@/lib/ipc/types";
import { layoutLanes, minuteToY, segmentsForDay, snapMinutes, visibleHours } from "./geometry";
import { dateKey, dayStart, formatKeyShort, wallMinute, zonedParts } from "./zoned";

type Item =
  | { id: string; kind: "block"; start: number; end: number; block: BlockView }
  | { id: string; kind: "busy"; start: number; end: number; busy: BusyView }
  | { id: string; kind: "proposed"; start: number; end: number; proposed: ProposedBlock }
  | { id: string; kind: "ghost"; start: number; end: number; block: BlockView };

const WEEKDAY_LONG = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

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

export interface WeekGridProps {
  days: string[];
  tz: string;
  data: PlannerView;
  now: number;
  hourPx: number;
  proposal?: ProposedBlock[] | null;
  selectedId: string | null;
  onSelectBlock: (b: BlockView) => void;
  onSelectBusy?: (b: BusyView) => void;
  onEmptySlot: (start: number) => void;
  onMove: (b: BlockView, start: number, end: number) => void;
}

interface Drag {
  id: string;
  mode: "move" | "resize";
  originY: number;
  originX: number;
  dayIndex: number;
  startMin: number;
  endMin: number;
  dMin: number;
  dDay: number;
  dxPx: number;
}

export function WeekGrid({ days, tz, data, now, hourPx, proposal, selectedId, onSelectBlock, onSelectBusy, onEmptySlot, onMove }: WeekGridProps) {
  const rangeStart = dayStart(days[0]!, tz);
  const rangeEnd = dayStart(nextKey(days[days.length - 1]!), tz);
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

  // Sleep band label (collapsed hours above/below the grid).
  const sleep = data.protected.find((p) => p.kind === "sleep");
  const hiddenLabel = sleep ? `Sleep ${minutesToHHMM(wallMinute(sleep.start, tz))}–${minutesToHHMM(wallMinute(sleep.end, tz))}` : `Outside ${minutesToHHMM(firstHour * 60)}–${minutesToHHMM(lastHour * 60)}`;

  const colRefs = React.useRef<(HTMLDivElement | null)[]>([]);
  const [drag, setDrag] = React.useState<Drag | null>(null);

  const replannedIds = React.useMemo(() => {
    if (!proposal) return new Set<string>();
    const preserved = new Set(proposal.map((p) => p.preservedFrom).filter(Boolean) as string[]);
    return new Set(data.blocks.filter((b) => b.state === "planned" && !b.locked && b.origin === "scheduler" && b.start >= now && !preserved.has(b.id)).map((b) => b.id));
  }, [proposal, data.blocks, now]);

  const itemsForDay = (key: string): Item[] => {
    const items: Item[] = [];
    for (const b of data.blocks) {
      if (replannedIds.has(b.id)) items.push({ id: `ghost:${b.id}`, kind: "ghost", start: b.start, end: b.end, block: b });
      else items.push({ id: b.id, kind: "block", start: b.start, end: b.end, block: b });
    }
    for (const b of timedBusy) items.push({ id: `busy:${b.id}`, kind: "busy", start: b.start, end: b.end, busy: b });
    for (const p of proposal ?? []) if (!p.preservedFrom) items.push({ id: `p:${p.taskId}:${p.start}`, kind: "proposed", start: p.start, end: p.end, proposed: p });
    const ds = dayStart(key, tz);
    return segmentsForDay(items, ds, dayStart(nextKey(key), tz), tz).map((s) => s.item);
  };

  const onPointerDown = (e: React.PointerEvent, b: BlockView, dayIndex: number, startMin: number, endMin: number, mode: Drag["mode"]) => {
    if (previewing || b.state !== "planned" || b.start < now || e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    setDrag({ id: b.id, mode, originY: e.clientY, originX: e.clientX, dayIndex, startMin, endMin, dMin: 0, dDay: 0, dxPx: 0 });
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
      const end = Math.max(b.start + 15 * 60_000, b.end + d.dMin * 60_000);
      onMove(b, b.start, end);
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

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border border-line bg-surface">
      {/* Header: days + all-day lane */}
      <div className="grid shrink-0 border-b border-line-subtle" style={{ gridTemplateColumns: `56px repeat(${days.length}, minmax(0, 1fr))` }}>
        <div />
        {days.map((k) => {
          const isToday = k === todayKey;
          const allDay = allDayBusy.filter((b) => b.end > dayStart(k, tz) && b.start < dayStart(nextKey(k), tz));
          return (
            <div key={k} className="min-w-0 border-l border-line-subtle px-2 py-2">
              <p className={cn("text-callout font-medium", isToday ? "text-accent-text" : "text-fg")} aria-current={isToday ? "date" : undefined}>
                {formatKeyShort(k)}
                {isToday && <span className="ml-1.5 text-caption text-accent-text">Today</span>}
              </p>
              {allDay.map((b) => (
                <p key={b.id} className="hatch-busy mt-1 truncate rounded-xs bg-block-busy px-1.5 text-caption text-fg-secondary" title={`${b.label} · ${b.calendar}`}>
                  <CalendarDays className="mr-1 inline size-3 align-[-2px]" aria-hidden />
                  {b.label}
                </p>
              ))}
            </div>
          );
        })}
      </div>
      {firstHour > 0 && (
        <div className="grid h-6 shrink-0 border-b border-line-subtle bg-planner-offhours" style={{ gridTemplateColumns: `56px 1fr` }}>
          <span />
          <span className="flex items-center gap-1.5 px-2 text-caption font-normal text-fg-tertiary">
            <Moon className="size-3" aria-hidden />
            {hiddenLabel} · hidden
          </span>
        </div>
      )}
      <div className="min-h-0 flex-1 overflow-y-auto" onPointerMove={onPointerMove}>
        <div className="relative grid" style={{ gridTemplateColumns: `56px repeat(${days.length}, minmax(0, 1fr))`, height }}>
          {/* Hour gutter */}
          <div className="relative">
            {hours.map((h) => (
              <span key={h} className="absolute right-2 -translate-y-1/2 text-micro font-medium tabular-nums text-fg-tertiary" style={{ top: (h - firstHour) * hourPx }}>
                {h === firstHour ? "" : minutesToHHMM(h * 60)}
              </span>
            ))}
            {days.includes(todayKey) && nowMin >= firstHour * 60 && nowMin < lastHour * 60 && (
              <span
                className="absolute right-1 z-20 -translate-y-1/2 rounded-pill bg-planner-now px-1.5 text-micro font-semibold text-white"
                style={{ top: minuteToY(nowMin, firstHour, hourPx) }}
              >
                Now
              </span>
            )}
          </div>
          {days.map((k, dayIndex) => {
            const ds = dayStart(k, tz);
            const de = dayStart(nextKey(k), tz);
            const windowSegs = segmentsForDay(
              data.windows.map(([s, e], i) => ({ id: `w${i}`, start: s, end: e })),
              ds,
              de,
              tz,
            );
            const items = itemsForDay(k);
            const laid = layoutLanes(segmentsForDay(items, ds, de, tz));
            const deadlines = data.deadlines.filter((d) => d.dueAt >= ds && d.dueAt < de);
            return (
              <div
                key={k}
                ref={(el) => {
                  colRefs.current[dayIndex] = el;
                }}
                className="relative border-l border-line-subtle bg-planner-offhours"
                onClick={(e) => {
                  if (previewing || e.target !== e.currentTarget) return;
                  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
                  const min = Math.floor((((e.clientY - r.top) / hourPx) * 60 + firstHour * 60) / 30) * 30;
                  onEmptySlot(ds + min * 60_000);
                }}
              >
                {windowSegs.map((w) => (
                  <div
                    key={w.item.id}
                    className="pointer-events-none absolute inset-x-0 bg-surface"
                    style={{ top: minuteToY(w.startMin, firstHour, hourPx), height: ((w.endMin - w.startMin) / 60) * hourPx }}
                  />
                ))}
                {hours.map((h) => (
                  <div key={h} className="pointer-events-none absolute inset-x-0 border-t border-planner-gridline" style={{ top: (h - firstHour) * hourPx }} />
                ))}
                {laid.map(({ seg, lane, lanes }) => {
                  const it = seg.item;
                  const top = minuteToY(Math.max(seg.startMin, firstHour * 60), firstHour, hourPx);
                  const bottom = minuteToY(Math.min(seg.endMin, lastHour * 60), firstHour, hourPx);
                  if (bottom <= 0 || top >= height) return null;
                  let style: React.CSSProperties = {
                    top: top + 1,
                    height: Math.max(14, bottom - top - 2),
                    left: `calc(${(lane / lanes) * 100}% + 2px)`,
                    width: `calc(${100 / lanes}% - 4px)`,
                  };
                  if (it.kind === "block" && drag?.id === it.id) {
                    style = drag.mode === "move"
                      ? { ...style, transform: `translate(${drag.dxPx}px, ${(drag.dMin / 60) * hourPx}px)`, zIndex: 30 }
                      : { ...style, height: Math.max(14, (style.height as number) + (drag.dMin / 60) * hourPx) , zIndex: 30 };
                  }
                  const short = seg.endMin - seg.startMin < 30;
                  if (it.kind === "busy") return <BusyChip key={it.id} b={it.busy} style={style} tz={tz} short={short} onClick={onSelectBusy} />;
                  if (it.kind === "proposed") return <ProposedChip key={it.id} p={it.proposed} style={style} tz={tz} short={short} />;
                  if (it.kind === "ghost") return <GhostChip key={it.id} b={it.block} style={style} short={short} />;
                  const b = it.block;
                  return (
                    <BlockChip
                      key={it.id}
                      b={b}
                      tz={tz}
                      now={now}
                      style={style}
                      short={short}
                      selected={selectedId === b.id}
                      draggable={!previewing && b.state === "planned" && b.start >= now}
                      onPointerDown={(e) => onPointerDown(e, b, dayIndex, seg.startMin, seg.endMin, "move")}
                      onResizeDown={(e) => onPointerDown(e, b, dayIndex, seg.startMin, seg.endMin, "resize")}
                      onPointerUp={() => (drag ? finishDrag(b) : onSelectBlock(b))}
                      onKeyDown={(e) => onKeyDown(e, b)}
                    />
                  );
                })}
                {deadlines.map((d) => (
                  <DeadlineMarker key={d.id} d={d} tz={tz} top={minuteToY(Math.min(Math.max(wallMinute(d.dueAt, tz), firstHour * 60), lastHour * 60 - 1), firstHour, hourPx)} />
                ))}
                {k === todayKey && nowMin >= firstHour * 60 && nowMin < lastHour * 60 && (
                  <div className="pointer-events-none absolute inset-x-0 z-20 h-px bg-planner-now" style={{ top: minuteToY(nowMin, firstHour, hourPx) }} aria-hidden />
                )}
              </div>
            );
          })}
        </div>
      </div>
      {lastHour < 24 && firstHour === 0 && (
        <div className="h-6 shrink-0 border-t border-line-subtle bg-planner-offhours px-16 text-caption leading-6 text-fg-tertiary">{hiddenLabel} · hidden</div>
      )}
    </div>
  );
}

function nextKey(k: string): string {
  const [y, m, d] = k.split("-").map(Number);
  const t = new Date(Date.UTC(y!, m! - 1, d! + 1));
  return `${t.getUTCFullYear()}-${String(t.getUTCMonth() + 1).padStart(2, "0")}-${String(t.getUTCDate()).padStart(2, "0")}`;
}

function timeRange(start: number, end: number, tz: string) {
  return `${formatTime(start, tz)}–${formatTime(end, tz)}`;
}

function BlockChip({
  b,
  tz,
  now,
  style,
  short,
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
  short: boolean;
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
  const base = "absolute overflow-hidden text-left text-caption outline-none focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus";
  let cls: string;
  if (b.conflict) cls = "hatch-conflict bg-danger-bg border-[1.5px] border-danger-solid text-fg";
  else if (done) cls = "bg-inset border border-line text-fg-secondary";
  else if (skipped) cls = "bg-transparent border border-dashed border-line text-fg-tertiary";
  else if (b.locked) cls = "bg-course-tint border-[1.5px] border-course text-fg";
  else if (inProgress) cls = "bg-course-tint border border-accent text-fg";
  else cls = "bg-course-tint border border-course-tint-border text-fg";
  const statusIcon = b.conflict ? (
    <TriangleAlert className="size-3 shrink-0 text-danger-fg" aria-hidden />
  ) : done ? (
    <CircleCheck className="size-3 shrink-0 text-success-fg" aria-hidden />
  ) : skipped ? (
    <SkipForward className="size-3 shrink-0" aria-hidden />
  ) : inProgress ? (
    <Play className="size-3 shrink-0 text-accent-text" aria-hidden />
  ) : b.locked ? (
    <Lock className="size-3 shrink-0 text-fg-secondary" aria-hidden />
  ) : null;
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
      className={cn(base, short ? "rounded-xs" : "rounded-sm", cls, selected && "ring-2 ring-focus ring-offset-1 ring-offset-surface", draggable && "touch-none")}
      style={style}
    >
      {!skipped && <span className={cn("absolute inset-y-0 left-0 w-[3px] bg-course", done && "opacity-50")} aria-hidden />}
      <div className={cn("flex h-full flex-col pl-2 pr-1", short ? "justify-center" : "pt-1")}>
        <p className="flex items-center gap-1 truncate font-medium">
          {statusIcon}
          {!short && b.courseCode && <span className="shrink-0 font-semibold text-course">{b.courseCode}</span>}
          <span className="truncate">{b.title}</span>
        </p>
        {!short && (
          <p className="truncate font-normal tabular-nums text-fg-secondary">
            {timeRange(b.start, b.end, tz)}
            {b.conflict && b.conflictWith ? ` · overlaps ${b.conflictWith}` : done ? " · Done" : skipped ? (b.state === "missed" ? " · Missed" : " · Skipped") : inProgress ? " · Now" : ""}
          </p>
        )}
      </div>
      {draggable && !short && (
        <span onPointerDown={onResizeDown} className="absolute inset-x-0 bottom-0 h-1.5 cursor-ns-resize" aria-hidden />
      )}
    </div>
  );
}

function BusyChip({ b, style, tz, short, onClick }: { b: BusyView; style: React.CSSProperties; tz: string; short: boolean; onClick?: (b: BusyView) => void }) {
  return (
    <div
      role="note"
      aria-label={`Busy, ${b.label}, ${b.calendar}, ${timeRange(b.start, b.end, tz)}`}
      title={`${b.label} · ${b.calendar}`}
      onClick={() => onClick?.(b)}
      className="hatch-busy absolute overflow-hidden rounded-sm bg-block-busy px-1.5 text-caption text-fg-secondary"
      style={style}
    >
      <p className={cn("flex items-center gap-1 truncate", short ? "h-full" : "pt-1")}>
        <CalendarDays className="size-3 shrink-0" aria-hidden />
        <span className="truncate">{b.label}</span>
      </p>
      {!short && <p className="truncate font-normal tabular-nums">{timeRange(b.start, b.end, tz)}</p>}
    </div>
  );
}

function ProposedChip({ p, style, tz, short }: { p: ProposedBlock; style: React.CSSProperties; tz: string; short: boolean }) {
  return (
    <div
      role="note"
      data-course={p.courseColor}
      aria-label={`Proposed study block, ${p.title}, ${p.courseCode}, ${timeRange(p.start, p.end, tz)}`}
      className="absolute overflow-hidden rounded-sm border-[1.5px] border-dashed border-accent bg-accent-soft/60 px-1.5 text-caption text-fg"
      style={style}
    >
      <p className={cn("flex items-center gap-1 truncate font-medium", short ? "h-full" : "pt-1")}>
        <CircleDotDashed className="size-3 shrink-0 text-accent-text" aria-hidden />
        {!short && <span className="shrink-0 font-semibold text-course">{p.courseCode}</span>}
        <span className="truncate">{p.title}</span>
      </p>
      {!short && <p className="truncate font-normal tabular-nums text-fg-secondary">Proposed · {timeRange(p.start, p.end, tz)}</p>}
    </div>
  );
}

function GhostChip({ b, style, short }: { b: BlockView; style: React.CSSProperties; short: boolean }) {
  return (
    <div
      role="note"
      aria-label={`Moving or removed: ${b.title}`}
      className="absolute overflow-hidden rounded-sm border border-dashed border-line px-1.5 text-caption text-fg-tertiary"
      style={style}
    >
      <p className={cn("truncate line-through decoration-fg-tertiary/60", short ? "flex h-full items-center" : "pt-1")}>{b.title}</p>
    </div>
  );
}

function DeadlineMarker({ d, tz, top }: { d: DeadlineView; tz: string; top: number }) {
  const exam = d.kind === "assessment";
  return (
    <div className="pointer-events-none absolute inset-x-0 z-10" style={{ top }}>
      <div className={cn("h-0.5", exam ? "bg-danger-solid" : "bg-warning-solid")} />
      <span
        data-course={d.courseColor}
        className={cn(
          "absolute left-1 top-0.5 inline-flex max-w-[calc(100%-8px)] items-center gap-1 truncate rounded-pill border bg-raised px-1.5 text-micro",
          exam ? "border-danger-border text-danger-fg" : "border-warning-border text-warning-fg",
        )}
      >
        <Flag className="size-3 shrink-0" aria-hidden />
        <span className="truncate">
          {d.courseCode} {d.title} {d.dateOnly ? "· end of day" : formatTime(d.dueAt, tz)}
        </span>
      </span>
    </div>
  );
}

export type { LabeledInterval };
