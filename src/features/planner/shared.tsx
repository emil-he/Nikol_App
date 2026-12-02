import * as React from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Ban, CalendarClock, Circle, CircleCheck, Hourglass, Inbox, Play, SkipForward } from "lucide-react";
import { Input } from "@/components/ui/field";
import { cn } from "@/lib/cn";
import { isIpcError } from "@/lib/ipc/client";
import { planKeys, type WorkStatus } from "@/lib/ipc/planner";
import { qk } from "@/lib/query";
import { minutesToHHMM } from "@/lib/format";
import { dateKey, wallMinute, zonedToUtc } from "./zoned";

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
  in_progress: { label: "In progress", Icon: Play, cls: "bg-accent-soft text-accent-text border-accent-soft-border" },
  partial: { label: "Partly done", Icon: Hourglass, cls: "bg-inset text-fg-secondary border-transparent" },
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
      <Input
        id={id}
        inputMode="numeric"
        aria-label={`${label} hours`}
        className="w-14 tabular-nums"
        value={String(h)}
        onChange={(e) => set(Number(e.target.value.replace(/\D/g, "")) || 0, m)}
      />
      <span className="text-callout text-fg-secondary">h</span>
      <Input
        inputMode="numeric"
        aria-label={`${label} minutes`}
        className="w-14 tabular-nums"
        value={String(m)}
        onChange={(e) => set(h, Math.min(59, Number(e.target.value.replace(/\D/g, "")) || 0))}
      />
      <span className="text-callout text-fg-secondary">min</span>
    </div>
  );
}

/** `datetime-local` bound to an instant in the settings time zone (not the OS zone). */
export function DateTimeInput({ value, onChange, tz, id, className }: { value: number | null; onChange: (ms: number | null) => void; tz: string; id?: string; className?: string }) {
  const str = value === null ? "" : `${dateKey(value, tz)}T${minutesToHHMM(wallMinute(value, tz))}`;
  return (
    <Input
      id={id}
      type="datetime-local"
      className={cn("tabular-nums", className)}
      value={str}
      onChange={(e) => {
        const v = e.target.value;
        if (!v) return onChange(null);
        const [d, t] = v.split("T");
        const [hh, mm] = (t ?? "00:00").split(":").map(Number);
        onChange(zonedToUtc(d!, (hh ?? 0) * 60 + (mm ?? 0), tz));
      }}
    />
  );
}

/** Explicit description of a due time; date-only deadlines always show their cutoff. */
export function dueLabel(dueAt: number, dateOnly: boolean, cutoffMinute: number | null, tz: string, itemTz?: string): string {
  const zone = itemTz ?? tz;
  const day = new Intl.DateTimeFormat(undefined, { timeZone: zone, weekday: "short", day: "numeric", month: "short" });
  if (dateOnly) {
    const cut = cutoffMinute ?? 1439;
    const shown = cut >= 1440 ? "end of day" : `end of day (${minutesToHHMM(cut)})`;
    // A 24:00 cutoff resolves to the next midnight: show the calendar day it belongs to.
    const dayMs = cut >= 1440 ? dueAt - 1 : dueAt;
    return `${day.format(new Date(dayMs))}, ${shown}`;
  }
  const time = new Intl.DateTimeFormat(undefined, { timeZone: zone, hour: "numeric", minute: "2-digit" }).format(new Date(dueAt));
  const suffix = itemTz && itemTz !== tz ? ` ${itemTz.split("/").pop()?.replace("_", " ")}` : "";
  return `${day.format(new Date(dueAt))} · ${time}${suffix}`;
}
