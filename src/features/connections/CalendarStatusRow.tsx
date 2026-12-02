import { CalendarDays, CircleCheck, TriangleAlert, Unplug } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { calendarStatusLine } from "@/lib/ipc/calendar";
import { useNow } from "@/lib/useNow";
import { cn } from "@/lib/cn";
import { useCalendarStatus } from "./useCalendarStatus";

/** Sidebar footer row for Google Calendar (live). Never claims "Synced" before the backend confirms. */
export function CalendarStatusRow() {
  const now = useNow(30_000);
  const { data } = useCalendarStatus();
  const navigate = useNavigate();
  const line = calendarStatusLine(data, now);
  const Icon = line.tone === "ok" ? CircleCheck : line.tone === "warn" ? TriangleAlert : Unplug;
  return (
    <button
      type="button"
      onClick={() => navigate("/settings")}
      title="Google Calendar — open Settings › Connections"
      className="flex h-[26px] w-full items-center gap-2 rounded-sm px-2 text-caption text-fg-secondary hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus"
    >
      <CalendarDays className="size-3.5 shrink-0" aria-hidden />
      <span className="min-w-0 truncate">Calendar</span>
      <span
        className={cn(
          "ml-auto flex min-w-0 shrink items-center gap-1 truncate whitespace-nowrap",
          line.tone === "ok" ? "text-fg-tertiary" : line.tone === "warn" ? "text-warning-fg" : "text-fg-tertiary",
        )}
      >
        <Icon className={cn("size-3 shrink-0", line.tone === "ok" && "text-success-fg")} aria-hidden />
        <span className="truncate tabular-nums">{line.text}</span>
      </span>
    </button>
  );
}
