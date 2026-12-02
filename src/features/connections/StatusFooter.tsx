import type { ComponentType } from "react";
import { useNavigate } from "react-router-dom";
import { Bot, CalendarDays, CircleCheck, FlaskConical, Plug, TriangleAlert, Unplug } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip } from "@/components/ui/overlay";
import { cn } from "@/lib/cn";
import { describeAi, useAiStatus } from "./useAiStatus";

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
      {/* Google Calendar arrives in Phase 4; until then it is truthfully "Not connected". */}
      <Row Icon={CalendarDays} name="Calendar" label="Not connected" tone="off" onClick={go} />
    </div>
  );
}

export function ConnectionIndicator() {
  const navigate = useNavigate();
  const ai = useAiStatus();
  const d = describeAi(ai.data);
  return (
    <Tooltip content={`ChatGPT: ${d.label}`}>
      <Button variant="ghost" size="icon-sm" aria-label={`Connections. ChatGPT ${d.label}`} onClick={() => navigate("/settings")} className="relative">
        <Plug />
        {d.tone === "warn" && <TriangleAlert className="absolute -right-0.5 -top-0.5 !size-2.5 text-warning-fg" aria-hidden />}
      </Button>
    </Tooltip>
  );
}
