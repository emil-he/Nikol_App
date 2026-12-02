import { Bot, Plug, Unplug } from "lucide-react";
import { Button } from "@/components/ui/button";
import { CalendarStatusRow } from "./CalendarStatusRow";

/** Interim footer: both integrations are not connected yet (truthful until Phase 4/5 wire real status). */
export function StatusFooter() {
  return (
    <div className="shrink-0 border-t border-line-subtle px-2 py-2">
      {[
        { Icon: Bot, name: "ChatGPT" },
      ].map(({ Icon, name }) => (
        <div key={name} className="flex h-[26px] items-center gap-2 px-2 text-caption text-fg-secondary">
          <Icon className="size-3.5 shrink-0" aria-hidden />
          <span className="min-w-0 truncate">{name}</span>
          <span className="ml-auto flex shrink-0 items-center gap-1 whitespace-nowrap text-fg-tertiary">
            <Unplug className="size-3" aria-hidden />
            Not connected
          </span>
        </div>
      ))}
      <CalendarStatusRow />
    </div>
  );
}

export function ConnectionIndicator() {
  return (
    <Button variant="ghost" size="icon-sm" aria-label="Connections: not connected">
      <Plug />
    </Button>
  );
}
