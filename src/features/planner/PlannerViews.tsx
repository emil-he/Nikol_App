import { CalendarDays, CircleCheck, Lock, TriangleAlert } from "lucide-react";
import { cn } from "@/lib/cn";
import { formatDuration, formatTime } from "@/lib/format";
import { CourseDot } from "@/components/ui/status";
import type { BlockView, PlannerView } from "@/lib/ipc/planner";
import { dateKey, dayStart, formatKeyLong, addDays } from "./zoned";
import { DeadlineIcon, timeRange } from "./WeekGrid";
import { formatDayKey } from "./shared";

function overlapMs(s: number, e: number, a: number, b: number) {
  return Math.max(0, Math.min(e, b) - Math.max(s, a));
}

/** Month overview: planned study per day, deadlines and busy counts. Click a day to open it. */
export function MonthView({ days, monthKey, tz, data, now, onOpenDay }: { days: string[]; monthKey: string; tz: string; data: PlannerView; now: number; onOpenDay: (k: string) => void }) {
  const today = dateKey(now, tz);
  const month = monthKey.slice(0, 7);
  return (
    <div className="overflow-hidden rounded-lg border border-line bg-surface">
      <div className="grid grid-cols-7 border-b border-line-subtle">
        {days.slice(0, 7).map((k) => (
          <div key={k} className="px-2 py-1.5 text-micro text-fg-tertiary">
            {new Intl.DateTimeFormat(undefined, { timeZone: "UTC", weekday: "short" }).format(new Date(`${k}T00:00:00Z`))}
          </div>
        ))}
      </div>
      <div className="grid grid-cols-7">
        {days.map((k) => {
          const ds = dayStart(k, tz);
          const de = dayStart(addDays(k, 1), tz);
          const blocks = data.blocks.filter((b) => b.end > ds && b.start < de && b.state !== "skipped" && b.state !== "missed");
          const planned = blocks.reduce((n, b) => n + overlapMs(b.start, b.end, ds, de), 0) / 1000;
          const deadlines = data.deadlines.filter((d) => d.dueAt >= ds && d.dueAt < de);
          const busy = data.busy.filter((b) => b.end > ds && b.start < de).length;
          const conflicts = blocks.filter((b) => b.conflict).length;
          const courses = [...new Map(blocks.filter((b) => b.courseColor).map((b) => [b.courseColor, b.courseColor])).values()];
          const codes = [...new Set(blocks.map((b) => b.courseCode).filter(Boolean))].join(" · ");
          return (
            <button
              key={k}
              type="button"
              onClick={() => onOpenDay(k)}
              aria-label={`${formatKeyLong(k)}: ${planned ? `${codes ? codes + " — " : ""}${formatDuration(planned)} planned` : "nothing planned"}${deadlines.length ? `, ${deadlines.map((d) => `${d.kind} ${d.courseCode} ${d.title}`).join(", ")}` : ""}${busy ? `, ${busy} busy` : ""}`}
              title={planned || busy ? `${codes ? codes + " — " : ""}${formatDuration(planned)} planned${busy ? ` · ${busy} busy` : ""}` : undefined}
              className={cn(
                "flex min-h-24 flex-col items-start gap-1 border-b border-l border-line-subtle p-2 text-left hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus [&:nth-child(7n+1)]:border-l-0",
                k.slice(0, 7) !== month && "bg-planner-offhours",
              )}
            >
              <span className={cn("text-callout tabular-nums", k === today ? "rounded-pill bg-accent px-1.5 font-semibold text-accent-fg" : k.slice(0, 7) === month ? "text-fg" : "text-fg-tertiary")}>
                {Number(k.slice(8))}
              </span>
              {planned > 0 && (
                <span className="flex items-center gap-1 text-caption font-normal tabular-nums text-fg-secondary">
                  {courses.slice(0, 4).map((c) => (
                    <CourseDot key={c} color={c!} />
                  ))}
                  {formatDuration(planned)}
                </span>
              )}
              {deadlines.map((d) => (
                <span key={d.id} className={cn("flex max-w-full items-center gap-1 truncate text-caption", d.kind === "assessment" ? "text-danger-fg" : "text-warning-fg")}>
                  <DeadlineIcon kind={d.kind} className="size-3 shrink-0" />
                  <span className="truncate">
                    {d.courseCode} {d.title}
                  </span>
                </span>
              ))}
              {busy > 0 && (
                <span className="flex items-center gap-1 text-caption font-normal text-fg-tertiary">
                  <CalendarDays className="size-3" aria-hidden />
                  {busy} busy
                </span>
              )}
              {conflicts > 0 && (
                <span className="flex items-center gap-1 text-caption text-danger-fg">
                  <TriangleAlert className="size-3" aria-hidden />
                  {conflicts} conflict{conflicts > 1 ? "s" : ""}
                </span>
              )}
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Agenda: chronological list of blocks, busy time and deadlines. */
export function AgendaView({ days, tz, data, now, onSelectBlock }: { days: string[]; tz: string; data: PlannerView; now: number; onSelectBlock: (b: BlockView) => void }) {
  const today = dateKey(now, tz);
  const rows = days.map((k) => {
    const ds = dayStart(k, tz);
    const de = dayStart(addDays(k, 1), tz);
    type Row = { at: number; node: React.ReactNode; key: string };
    const items: Row[] = [];
    for (const b of data.blocks.filter((b) => b.start >= ds && b.start < de)) {
      items.push({
        at: b.start,
        key: b.id,
        node: (
          <button
            type="button"
            onClick={() => onSelectBlock(b)}
            data-course={b.courseColor ?? "slate"}
            className="flex w-full items-center gap-3 rounded-sm px-2 py-1.5 text-left hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus"
          >
            <span className="w-28 shrink-0 text-callout tabular-nums text-fg-secondary">
              {timeRange(b.start, b.end, tz)}
            </span>
            <span className="h-4 w-[3px] shrink-0 rounded-pill bg-course" aria-hidden />
            <span className="min-w-0 flex-1 truncate text-body text-fg">
              {b.courseCode && <span className="mr-1.5 font-semibold text-course">{b.courseCode}</span>}
              {b.title}
            </span>
            {b.locked && <Lock className="size-3.5 text-fg-tertiary" aria-label="Locked" />}
            <span className="w-20 shrink-0 text-right text-caption tabular-nums text-fg-tertiary">{formatDuration((b.end - b.start) / 1000)}</span>
            {b.state === "completed" && (
              <span className="flex items-center gap-1 text-caption text-success-fg">
                <CircleCheck className="size-3" aria-hidden /> Done
              </span>
            )}
            {(b.state === "skipped" || b.state === "missed") && <span className="text-caption text-fg-tertiary">{b.state === "missed" ? "Missed" : "Skipped"}</span>}
            {b.conflict && (
              <span className="flex items-center gap-1 text-caption text-danger-fg">
                <TriangleAlert className="size-3" aria-hidden /> Conflict
              </span>
            )}
          </button>
        ),
      });
    }
    for (const b of data.busy.filter((b) => b.start < de && b.end > ds)) {
      items.push({
        at: Math.max(b.start, ds),
        key: `busy:${b.id}`,
        node: (
          <div className="flex items-center gap-3 px-2 py-1.5 text-callout text-fg-secondary">
            <span className="w-28 shrink-0 tabular-nums">{b.allDay ? "All day" : timeRange(b.start, b.end, tz)}</span>
            <CalendarDays className="size-3.5 shrink-0" aria-hidden />
            <span className="truncate">
              {b.label} <span className="text-fg-tertiary">· {b.calendar}</span>
            </span>
          </div>
        ),
      });
    }
    for (const d of data.deadlines.filter((d) => d.dueAt >= ds && d.dueAt < de)) {
      items.push({
        at: d.dueAt,
        key: `dl:${d.id}`,
        node: (
          <div className={cn("flex items-center gap-3 px-2 py-1.5 text-callout", d.kind === "assessment" ? "text-danger-fg" : "text-warning-fg")}>
            <span className="w-28 shrink-0 tabular-nums">{d.dateOnly ? "End of day" : formatTime(d.dueAt, tz)}</span>
            <DeadlineIcon kind={d.kind} className="size-3.5 shrink-0" />
            <span className="truncate font-medium">
              {d.courseCode} {d.title}
            </span>
          </div>
        ),
      });
    }
    items.sort((a, b) => a.at - b.at || a.key.localeCompare(b.key));
    return { k, items };
  });
  const any = rows.some((r) => r.items.length);
  return (
    <div className="flex flex-col gap-4">
      {!any && <p className="py-2 text-center text-body text-fg-secondary">Nothing planned in the next two weeks.</p>}
      {rows
        .filter((r) => r.items.length || r.k === today)
        .map((r) => (
          <section key={r.k} aria-label={formatKeyLong(r.k)}>
            <h3 className={cn("mb-1 text-callout font-semibold", r.k === today ? "text-accent-text" : "text-fg")}>
              {formatDayKey(r.k)}
              {r.k === today && <span className="ml-1.5 font-normal">· Today</span>}
            </h3>
            <div className="rounded-lg border border-line bg-surface p-1">
              {r.items.length === 0 && <p className="px-2 py-1.5 text-callout text-fg-tertiary">Nothing planned today</p>}
              {r.items.map((i) => (
                <div key={i.key}>{i.node}</div>
              ))}
            </div>
          </section>
        ))}
    </div>
  );
}
