import * as React from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Ban, CalendarClock, CalendarDays, ChevronLeft, ChevronRight, Circle, CircleCheck, CircleEllipsis, Hourglass, Inbox, SkipForward, X } from "lucide-react";
import { Input } from "@/components/ui/field";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/overlay";
import { cn } from "@/lib/cn";
import { isIpcError } from "@/lib/ipc/client";
import { planKeys, type WorkStatus } from "@/lib/ipc/planner";
import { qk } from "@/lib/query";
import { minutesToHHMM, hhmmToMinutes } from "@/lib/format";
import { addDays, dateKey, wallMinute, weekStartKey, zonedToUtc } from "./zoned";
import { useApp, useTimezone } from "@/app/appStore";

export function errMsg(e: unknown): string {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

/** Invalidate everything planning-related plus course summaries (next assessment, sidebar counts). */
export function useInvalidatePlanning() {
  const qc = useQueryClient();
  return React.useCallback(() => {
    qc.invalidateQueries({ queryKey: planKeys.all });
    qc.invalidateQueries({ queryKey: qk.coursesAll });
    qc.invalidateQueries({ queryKey: ["sidebar-counts"] });
  }, [qc]);
}

export const WORK_STATUS: Record<WorkStatus, { label: string; Icon: React.ComponentType<{ className?: string }>; cls: string }> = {
  backlog: { label: "Backlog", Icon: Inbox, cls: "bg-inset text-fg-secondary border-transparent" },
  ready: { label: "Ready", Icon: Circle, cls: "bg-inset text-fg-secondary border-transparent" },
  scheduled: { label: "Scheduled", Icon: CalendarClock, cls: "bg-accent-soft text-accent-text border-accent-soft-border" },
  in_progress: { label: "In progress", Icon: Hourglass, cls: "bg-accent-soft text-accent-text border-accent-soft-border" },
  partial: { label: "Partly done", Icon: CircleEllipsis, cls: "bg-inset text-fg-secondary border-transparent" },
  completed: { label: "Completed", Icon: CircleCheck, cls: "bg-success-bg text-success-fg border-success-border" },
  skipped: { label: "Skipped", Icon: SkipForward, cls: "bg-inset text-fg-tertiary border-transparent" },
  cancelled: { label: "Cancelled", Icon: Ban, cls: "bg-inset text-fg-tertiary border-transparent" },
};

export function WorkStatusChip({ status, className }: { status: WorkStatus; className?: string }) {
  const s = WORK_STATUS[status];
  return (
    <span className={cn("inline-flex h-[22px] shrink-0 items-center gap-1 whitespace-nowrap rounded-sm border px-2 text-caption [&_svg]:size-3", s.cls, className)}>
      <s.Icon aria-hidden />
      {s.label}
    </span>
  );
}

/** Hours + minutes input for integer-second durations. */
export function DurationInput({ valueS, onChange, id, label }: { valueS: number; onChange: (s: number) => void; id?: string; label: string }) {
  const h = Math.floor(valueS / 3600);
  const m = Math.round((valueS % 3600) / 60);
  const set = (hh: number, mm: number) => onChange(Math.max(0, Math.round(hh) * 3600 + Math.round(mm) * 60));
  return (
    <div className="flex items-center gap-1.5" role="group" aria-label={label}>
      <Input id={id} inputMode="numeric" aria-label={`${label} hours`} className="w-14 tabular-nums" value={String(h)} onChange={(e) => set(Number(e.target.value.replace(/\D/g, "")) || 0, m)} />
      <span className="text-callout text-fg-secondary">h</span>
      <Input inputMode="numeric" aria-label={`${label} minutes`} className="w-14 tabular-nums" value={String(m)} onChange={(e) => set(h, Math.min(59, Number(e.target.value.replace(/\D/g, "")) || 0))} />
      <span className="text-callout text-fg-secondary">min</span>
    </div>
  );
}

// ------------------------------------------------------------------ dates

/** One date style for the app (design review #3, P2-4): "Mon, Dec 7" in the user's locale. */
export function formatDayKey(key: string): string {
  return new Intl.DateTimeFormat(undefined, { timeZone: "UTC", weekday: "short", month: "short", day: "numeric" }).format(new Date(`${key}T12:00:00Z`));
}

/** Token-styled date picker (replaces the native date input, which WebKit renders unstyled). */
export function DatePicker({ value, onChange, id, label, className, clearable }: { value: string | null; onChange: (k: string | null) => void; id?: string; label: string; className?: string; clearable?: boolean }) {
  const weekStart = useApp((s) => s.settings?.weekStart ?? 1);
  const tz = useTimezone();
  const today = dateKey(Date.now(), tz);
  const [open, setOpen] = React.useState(false);
  const [month, setMonth] = React.useState((value ?? today).slice(0, 7));
  React.useEffect(() => {
    if (open) setMonth((value ?? today).slice(0, 7));
  }, [open, value, today]);
  const first = `${month}-01`;
  const gridStart = weekStartKey(first, weekStart);
  const days = Array.from({ length: 42 }, (_, i) => addDays(gridStart, i));
  const shiftMonth = (d: number) => {
    const [y, m] = month.split("-").map(Number);
    const t = new Date(Date.UTC(y!, m! - 1 + d, 1));
    setMonth(`${t.getUTCFullYear()}-${String(t.getUTCMonth() + 1).padStart(2, "0")}`);
  };
  const monthLabel = new Intl.DateTimeFormat(undefined, { timeZone: "UTC", month: "long", year: "numeric" }).format(new Date(`${first}T12:00:00Z`));
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <span className={cn("relative inline-flex", className)}>
        <PopoverTrigger asChild>
          <button
            id={id}
            type="button"
            aria-label={value ? `${label}: ${formatDayKey(value)}` : `${label}: not set`}
            className="flex h-8 w-full items-center gap-2 rounded-md border border-line-strong bg-surface pl-2.5 pr-8 text-left text-body tabular-nums text-fg hover:border-fg-secondary focus-visible:outline-[3px] focus-visible:outline-offset-0 focus-visible:outline-[var(--focus-halo)]"
          >
            <CalendarDays className="size-3.5 shrink-0 text-fg-tertiary" aria-hidden />
            {value ? formatDayKey(value) : <span className="text-fg-tertiary">Choose date</span>}
          </button>
        </PopoverTrigger>
        {clearable && value && (
          <button type="button" aria-label={`Clear ${label}`} onClick={() => onChange(null)} className="absolute right-1.5 top-1/2 flex size-5 -translate-y-1/2 items-center justify-center rounded-sm text-fg-tertiary hover:bg-hover hover:text-fg">
            <X className="size-3.5" />
          </button>
        )}
      </span>
      <PopoverContent align="start" className="w-72 p-3">
        <div className="mb-2 flex items-center justify-between">
          <button type="button" aria-label="Previous month" onClick={() => shiftMonth(-1)} className="flex size-7 items-center justify-center rounded-md text-fg-secondary hover:bg-hover">
            <ChevronLeft className="size-4" />
          </button>
          <span className="text-callout font-semibold text-fg" aria-live="polite">
            {monthLabel}
          </span>
          <button type="button" aria-label="Next month" onClick={() => shiftMonth(1)} className="flex size-7 items-center justify-center rounded-md text-fg-secondary hover:bg-hover">
            <ChevronRight className="size-4" />
          </button>
        </div>
        <div className="grid grid-cols-7 gap-0.5" role="grid" aria-label={monthLabel}>
          {days.slice(0, 7).map((k) => (
            <span key={`h${k}`} className="pb-1 text-center text-micro text-fg-tertiary" aria-hidden>
              {new Intl.DateTimeFormat(undefined, { timeZone: "UTC", weekday: "narrow" }).format(new Date(`${k}T12:00:00Z`))}
            </span>
          ))}
          {days.map((k) => {
            const inMonth = k.slice(0, 7) === month;
            const sel = k === value;
            return (
              <button
                key={k}
                type="button"
                aria-label={formatDayKey(k)}
                aria-pressed={sel}
                onClick={() => {
                  onChange(k);
                  setOpen(false);
                }}
                className={cn(
                  "h-8 rounded-sm text-callout tabular-nums focus-visible:outline-2 focus-visible:outline-focus",
                  sel ? "bg-accent font-semibold text-accent-fg" : inMonth ? "text-fg hover:bg-hover" : "text-fg-disabled hover:bg-hover",
                  k === today && !sel && "font-semibold text-accent-text",
                )}
              >
                {Number(k.slice(8))}
              </button>
            );
          })}
        </div>
      </PopoverContent>
    </Popover>
  );
}

/** Date + time bound to an instant in the settings time zone (not the OS zone). */
export function DateTimeInput({ value, onChange, tz, id, className }: { value: number | null; onChange: (ms: number | null) => void; tz: string; id?: string; className?: string }) {
  const key = value === null ? null : dateKey(value, tz);
  const minute = value === null ? 9 * 60 : wallMinute(value, tz);
  const [time, setTime] = React.useState(minutesToHHMM(minute));
  React.useEffect(() => setTime(minutesToHHMM(minute)), [minute]);
  return (
    <div className={cn("flex items-center gap-1.5", className)}>
      <DatePicker id={id} label="Date" value={key} clearable onChange={(k) => onChange(k ? zonedToUtc(k, minute, tz) : null)} className="min-w-0 flex-1" />
      <Input
        type="time"
        aria-label="Time"
        className="w-[104px] tabular-nums"
        value={time}
        disabled={!key}
        onChange={(e) => {
          setTime(e.target.value);
          const m = hhmmToMinutes(e.target.value);
          if (m !== null && key) onChange(zonedToUtc(key, m, tz));
        }}
      />
    </div>
  );
}

const zoneShort = (z: string) => (z === "UTC" || z === "Etc/UTC" ? "UTC" : z.split("/").pop()?.replace(/_/g, " ") ?? z);

/** Plain-text due description. Instants show in the user's zone first (design review #3, P1-1). */
export function dueLabel(dueAt: number, dateOnly: boolean, cutoffMinute: number | null, tz: string, itemTz?: string): string {
  const d = dueParts(dueAt, dateOnly, cutoffMinute, tz, itemTz);
  return d.alt ? `${d.main} (${d.alt})` : d.main;
}

function dueParts(dueAt: number, dateOnly: boolean, cutoffMinute: number | null, tz: string, itemTz?: string): { main: string; alt: string | null } {
  const day = (zone: string) => new Intl.DateTimeFormat(undefined, { timeZone: zone, weekday: "short", month: "short", day: "numeric" });
  const time = (zone: string) => new Intl.DateTimeFormat(undefined, { timeZone: zone, hour: "numeric", minute: "2-digit" });
  const other = itemTz && itemTz !== tz ? itemTz : null;
  if (dateOnly) {
    // A date-only deadline is a calendar date in its own zone, due at the explicit cutoff.
    const zone = itemTz ?? tz;
    const cut = cutoffMinute ?? 1439;
    const dayMs = cut >= 1440 ? dueAt - 1 : dueAt;
    const shown = cut >= 1440 ? "end of day" : `end of day (${minutesToHHMM(cut)}${other ? ` ${zoneShort(other)}` : ""})`;
    return { main: `${day(zone).format(new Date(dayMs))}, ${shown}`, alt: other ? `${day(tz).format(new Date(dueAt))} ${time(tz).format(new Date(dueAt))} your time` : null };
  }
  const main = `${day(tz).format(new Date(dueAt))} · ${time(tz).format(new Date(dueAt))}`;
  if (!other) return { main, alt: null };
  const sameDay = day(other).format(new Date(dueAt)) === day(tz).format(new Date(dueAt));
  const otherTime = `${sameDay ? "" : day(other).format(new Date(dueAt)).split(",")[0] + " "}${time(other).format(new Date(dueAt))} ${zoneShort(other)}`;
  return { main, alt: otherTime };
}

/** Due text with the source zone in tertiary when it differs from the settings zone. */
export function DueText({ dueAt, dateOnly, cutoffMinute, tz, itemTz }: { dueAt: number; dateOnly: boolean; cutoffMinute: number | null; tz: string; itemTz?: string }) {
  const d = dueParts(dueAt, dateOnly, cutoffMinute, tz, itemTz);
  return (
    <>
      {d.main}
      {d.alt && <span className="text-fg-tertiary"> ({d.alt})</span>}
    </>
  );
}
