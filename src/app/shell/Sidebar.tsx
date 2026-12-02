import * as React from "react";
import { NavLink, useLocation } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import {
  ChartNoAxesColumn,
  CalendarRange,
  Flag,
  House,
  Library,
  ListTodo,
  NotebookPen,
  PanelLeft,
  Settings as SettingsIcon,
  Timer,
} from "lucide-react";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { Button } from "@/components/ui/button";
import { Tooltip } from "@/components/ui/overlay";
import { CourseDot } from "@/components/ui/status";
import { shortcutLabel } from "@/lib/platform";
import { StatusFooter } from "@/features/connections/StatusFooter";
import { useSidebarCounts } from "./sidebarCounts";

export const NAV = [
  { to: "/", label: "Overview", icon: House, key: "1", end: true },
  { to: "/courses", label: "Courses", icon: Library, key: "2" },
  { to: "/planner", label: "Planner", icon: CalendarRange, key: "3" },
  { to: "/assignments", label: "Assignments", icon: ListTodo, key: "4", count: "assignments" as const },
  { to: "/timer", label: "Timer", icon: Timer, key: "5" },
  { to: "/analytics", label: "Analytics", icon: ChartNoAxesColumn, key: "6" },
] as const;

export const STUDY_NAV = [
  { to: "/revision", label: "Revision", icon: Flag, key: "7", count: "revision" as const },
  { to: "/cheatsheets", label: "Cheat Sheets", icon: NotebookPen, key: "8" },
] as const;

function NavItem({
  to,
  label,
  icon: Icon,
  end,
  count,
  shortcut,
}: {
  to: string;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  end?: boolean;
  count?: number;
  shortcut?: string;
}) {
  return (
    <NavLink
      to={to}
      end={end}
      title={shortcut ? `${label} (${shortcutLabel(shortcut)})` : label}
      className={({ isActive }) =>
        cn(
          "group flex h-[30px] items-center gap-2 rounded-sm px-2 text-callout text-fg outline-none transition-colors duration-[140ms] hover:bg-hover active:bg-pressed focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus [cursor:default]",
          isActive && "bg-selected font-medium hover:bg-selected",
        )
      }
    >
      {({ isActive }) => (
        <>
          <Icon className={cn("size-4 shrink-0 stroke-[1.75]", isActive ? "text-accent-text" : "text-fg-secondary")} aria-hidden />
          <span className="min-w-0 flex-1 truncate">{label}</span>
          {count ? <span className="text-caption tabular-nums text-fg-tertiary">{count}</span> : null}
        </>
      )}
    </NavLink>
  );
}

export function Sidebar({ width, onResize, onCollapse }: { width: number; onResize: (w: number) => void; onCollapse: () => void }) {
  const { data: courses } = useQuery({ queryKey: qk.courses(false), queryFn: () => api.courses.list(false) });
  const counts = useSidebarCounts();
  const pinned = (courses ?? []).filter((c) => c.pinned).slice(0, 6);
  const location = useLocation();

  const dragging = React.useRef(false);
  const onPointerDown = (e: React.PointerEvent) => {
    dragging.current = true;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    if (!dragging.current) return;
    onResize(Math.max(200, Math.min(320, Math.round(e.clientX))));
  };
  const onPointerUp = () => {
    dragging.current = false;
  };

  return (
    <nav
      aria-label="Main"
      className="chrome relative flex h-full shrink-0 flex-col border-r border-line-subtle bg-sidebar"
      style={{ width }}
    >
      <div data-tauri-drag-region className="flex h-[var(--toolbar-height)] shrink-0 items-center justify-end px-2" style={{ paddingLeft: "var(--traffic-light-inset)" }}>
        <Tooltip content={`Hide sidebar (${shortcutLabel("ctrl+mod+s")})`}>
          <Button variant="ghost" size="icon-sm" onClick={onCollapse} aria-label="Hide sidebar">
            <PanelLeft />
          </Button>
        </Tooltip>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        <div className="flex flex-col gap-px">
          {NAV.map((n) => (
            <NavItem
              key={n.to}
              to={n.to}
              label={n.label}
              icon={n.icon}
              end={"end" in n ? n.end : false}
              shortcut={`mod+${n.key}`}
              count={"count" in n ? counts[n.count] : undefined}
            />
          ))}
        </div>
        <h2 className="px-2 pb-1 pt-3 text-micro text-fg-tertiary">Study</h2>
        <div className="flex flex-col gap-px">
          {STUDY_NAV.map((n) => (
            <NavItem
              key={n.to}
              to={n.to}
              label={n.label}
              icon={n.icon}
              shortcut={`mod+${n.key}`}
              count={"count" in n ? counts[n.count] : undefined}
            />
          ))}
        </div>
        {pinned.length > 0 && (
          <>
            <h2 className="px-2 pb-1 pt-3 text-micro text-fg-tertiary">Pinned courses</h2>
            <div className="flex flex-col gap-px">
              {pinned.map((c) => {
                const active = location.pathname.startsWith(`/courses/${c.id}`);
                return (
                  <NavLink
                    key={c.id}
                    to={`/courses/${c.id}`}
                    className={cn(
                      "flex h-[30px] items-center gap-2 rounded-sm px-2 text-callout text-fg outline-none hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus [cursor:default]",
                      active && "bg-selected font-medium hover:bg-selected",
                    )}
                    aria-current={active ? "page" : undefined}
                  >
                    <span className="flex w-4 justify-center">
                      <CourseDot color={c.color} />
                    </span>
                    <span className="min-w-0 flex-1 truncate">
                      <span className="font-medium">{c.code}</span> <span className="text-fg-secondary">{c.title}</span>
                    </span>
                  </NavLink>
                );
              })}
            </div>
          </>
        )}
      </div>
      <div className="shrink-0 px-2 pb-1">
        <NavItem to="/settings" label="Settings" icon={SettingsIcon} shortcut="mod+," />
      </div>
      <StatusFooter />
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize sidebar"
        aria-valuemin={200}
        aria-valuemax={320}
        aria-valuenow={width}
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft") onResize(Math.max(200, width - 8));
          if (e.key === "ArrowRight") onResize(Math.min(320, width + 8));
        }}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        className="absolute -right-[3px] top-0 h-full w-1.5 cursor-col-resize focus-visible:bg-focus focus-visible:outline-none"
      />
    </nav>
  );
}
