import type { ComponentType } from "react";
import { useNavigate } from "react-router-dom";
import { Bot, CircleCheck, FlaskConical, Plug, TriangleAlert, Unplug } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip } from "@/components/ui/overlay";
import { cn } from "@/lib/cn";
import { describeAi, useAiStatus } from "./useAiStatus";
import { CalendarStatusRow } from "./CalendarStatusRow";
import { useCalendarStatus } from "./useCalendarStatus";
import { calendarStatusLine } from "@/lib/ipc/calendar";
import { useNow } from "@/lib/useNow";

function Row({ Icon, name, label, tone, onClick, demo }: { Icon: ComponentType<{ className?: string }>; name: string; label: string; tone: "ok" | "warn" | "off"; onClick?: () => void; demo?: boolean }) {
  const StateIcon = demo ? FlaskConical : tone === "ok" ? CircleCheck : tone === "warn" ? TriangleAlert : Unplug;
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex h-[26px] w-full items-center gap-2 rounded-sm px-2 text-left text-caption text-fg-secondary hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus"
    >
      <Icon className="size-3.5 shrink-0" aria-hidden />
      <span className="min-w-0 truncate">{name}</span>
      <span
        className={cn(
          "ml-auto flex shrink-0 items-center gap-1 whitespace-nowrap",
          tone === "ok" ? "text-fg-secondary" : tone === "warn" ? "text-warning-fg" : "text-fg-tertiary",
        )}
      >
        <StateIcon className={cn("size-3", tone === "ok" && "text-success-fg")} aria-hidden />
        {label}
      </span>
    </button>
  );
}

/** Sidebar connection status — never shows "Connected" before the backend confirms. */
export function StatusFooter() {
  const navigate = useNavigate();
  const ai = useAiStatus();
  const d = describeAi(ai.data);
  const go = () => {
    navigate("/settings");
    window.setTimeout(() => document.getElementById("settings-connections")?.scrollIntoView(), 50);
  };
  return (
    <div className="shrink-0 border-t border-line-subtle px-2 py-2">
      <Row Icon={Bot} name="ChatGPT" label={ai.data?.isDemo && d.tone === "off" ? "Demo mode" : d.label} tone={d.tone} onClick={go} demo={!!ai.data?.isDemo && d.tone === "off"} />
      <CalendarStatusRow />
    </div>
  );
}

/** Shown in the toolbar while the sidebar is collapsed: one icon summarising both connections (design §5.3). */
export function ConnectionIndicator() {
  const navigate = useNavigate();
  const now = useNow(30_000);
  const ai = useAiStatus();
  const cal = useCalendarStatus();
  const d = describeAi(ai.data);
  const aiLabel = ai.data?.isDemo && d.tone === "off" ? "Demo mode" : d.label;
  const c = calendarStatusLine(cal.data, now);
  const needsAttention = d.tone === "warn" || c.tone === "warn";
  const summary = `ChatGPT: ${aiLabel}. Calendar: ${c.text}.`;
  return (
    <Tooltip content={summary}>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={`Connections${needsAttention ? ", needs attention" : ""}. ${summary}`}
        onClick={() => {
          navigate("/settings");
          window.setTimeout(() => document.getElementById("settings-connections")?.scrollIntoView(), 50);
        }}
        className="relative"
      >
        <Plug />
        {needsAttention && <TriangleAlert className="absolute -right-0.5 -top-0.5 !size-2.5 text-warning-fg" aria-hidden />}
      </Button>
    </Tooltip>
  );
}
