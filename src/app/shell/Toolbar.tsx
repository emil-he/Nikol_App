import * as React from "react";
import { createPortal } from "react-dom";
import { CircleHelp, PanelLeft } from "lucide-react";
import { Button, Kbd } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger, Tooltip } from "@/components/ui/overlay";
import { shortcutLabel } from "@/lib/platform";
import { TimerPill } from "@/features/timer/TimerPill";
import { ConnectionIndicator } from "@/features/connections/StatusFooter";

const TITLE_ID = "toolbar-title-slot";
const ACTIONS_ID = "toolbar-actions-slot";

/** Pages render their toolbar title and actions through this portal. */
export function ToolbarSlot({ title, actions }: { title?: React.ReactNode; actions?: React.ReactNode }) {
  const [targets, setTargets] = React.useState<{ t: HTMLElement | null; a: HTMLElement | null }>({ t: null, a: null });
  React.useLayoutEffect(() => {
    setTargets({ t: document.getElementById(TITLE_ID), a: document.getElementById(ACTIONS_ID) });
  }, []);
  return (
    <>
      {title && targets.t && createPortal(title, targets.t)}
      {actions && targets.a && createPortal(actions, targets.a)}
    </>
  );
}

const SHORTCUTS: [string, string][] = [
  ["mod+1 … mod+8", "Go to Overview … Cheat Sheets"],
  ["mod+,", "Settings"],
  ["ctrl+mod+s", "Toggle sidebar"],
  ["mod+f", "Search on the current page"],
  ["mod+enter", "Submit answer / next question"],
  ["mod+shift+r", "Mark question for revision"],
  ["mod+shift+c", "Add to cheat sheet"],
  ["mod+shift+t", "Start or pause the timer"],
];

export function Toolbar({ sidebarCollapsed, onToggleSidebar, scrolled }: { sidebarCollapsed: boolean; onToggleSidebar: () => void; scrolled: boolean }) {
  return (
    <header
      data-tauri-drag-region
      className={
        "chrome flex h-[var(--toolbar-height)] shrink-0 items-center gap-2 bg-window pl-[var(--page-gutter)] pr-4 transition-[border-color] duration-[140ms] " +
        (scrolled ? "border-b border-line-subtle" : "border-b border-transparent")
      }
      style={sidebarCollapsed ? { paddingLeft: "calc(var(--traffic-light-inset) + 8px)" } : undefined}
    >
      {sidebarCollapsed && (
        <Tooltip content={`Show sidebar (${shortcutLabel("ctrl+mod+s")})`}>
          <Button variant="ghost" size="icon-sm" onClick={onToggleSidebar} aria-label="Show sidebar">
            <PanelLeft />
          </Button>
        </Tooltip>
      )}
      <div id={TITLE_ID} data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-2 truncate text-title-3 text-fg" />
      <div id={ACTIONS_ID} className="flex shrink-0 items-center gap-1.5" />
      {sidebarCollapsed && <ConnectionIndicator />}
      <TimerPill />
      <Popover>
        <Tooltip content="Keyboard shortcuts">
          <PopoverTrigger asChild>
            <Button variant="ghost" size="icon-sm" aria-label="Keyboard shortcuts">
              <CircleHelp />
            </Button>
          </PopoverTrigger>
        </Tooltip>
        <PopoverContent className="w-[360px]">
          <h2 className="mb-2 text-title-3 text-fg">Keyboard shortcuts</h2>
          <dl className="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-1.5">
            {SHORTCUTS.map(([k, d]) => (
              <React.Fragment key={k}>
                <dt>
                  <Kbd>{k.split(" … ").map(shortcutLabel).join(" … ")}</Kbd>
                </dt>
                <dd className="text-callout text-fg-secondary">{d}</dd>
              </React.Fragment>
            ))}
          </dl>
        </PopoverContent>
      </Popover>
    </header>
  );
}
