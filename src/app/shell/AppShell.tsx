import * as React from "react";
import { Outlet, useNavigate } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { Sidebar, NAV, STUDY_NAV } from "./Sidebar";
import { Toolbar } from "./Toolbar";
import { useApp } from "@/app/appStore";
import { api } from "@/lib/ipc/api";
import { matchesShortcut } from "@/lib/platform";
import { qk } from "@/lib/query";
import { listen } from "@tauri-apps/api/event";
import { SourceViewerHost } from "@/features/documents/SourceViewerHost";
import { useSourceViewer } from "@/features/documents/sourceViewer";
import { CalendarFocusSync } from "@/features/connections/useCalendarStatus";

/** Context so pages can register as the scroll container (for the toolbar's scroll-linked border). */
export const ScrollContext = React.createContext<(scrolled: boolean) => void>(() => {});

export function AppShell() {
  const settings = useApp((s) => s.settings)!;
  const setSettings = useApp((s) => s.setSettings);
  const focusMode = useApp((s) => s.focusMode);
  const navigate = useNavigate();
  const qc = useQueryClient();
  const appearance = settings.preferences.appearance;
  const [width, setWidth] = React.useState(appearance.sidebarWidth);
  const [collapsed, setCollapsed] = React.useState(appearance.sidebarCollapsed);
  const [scrolled, setScrolled] = React.useState(false);
  const effectiveCollapsed = collapsed || focusMode;

  // Persist sidebar width/collapsed state (debounced).
  const persistTimer = React.useRef<number | undefined>(undefined);
  const persist = React.useCallback(
    (w: number, c: boolean) => {
      window.clearTimeout(persistTimer.current);
      persistTimer.current = window.setTimeout(async () => {
        const current = useApp.getState().settings;
        if (!current) return;
        const prefs = { ...current.preferences, appearance: { ...current.preferences.appearance, sidebarWidth: w, sidebarCollapsed: c } };
        try {
          const next = await api.core.updateSettings({ preferences: prefs });
          setSettings(next);
          qc.setQueryData(qk.settings, next);
        } catch {
          /* non-critical UI preference */
        }
      }, 400);
    },
    [qc, setSettings],
  );

  const toggle = React.useCallback(() => {
    setCollapsed((c) => {
      persist(width, !c);
      return !c;
    });
  }, [persist, width]);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (matchesShortcut(e, "ctrl+mod+s") || matchesShortcut(e, "mod+shift+s")) {
        e.preventDefault();
        toggle();
        return;
      }
      if (matchesShortcut(e, "mod+,")) {
        e.preventDefault();
        navigate("/settings");
        return;
      }
      const all = [...NAV, ...STUDY_NAV];
      for (const n of all) {
        if (matchesShortcut(e, `mod+${n.key}`)) {
          e.preventDefault();
          navigate(n.to);
          return;
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [navigate, toggle]);

  // macOS menu bar items (src-tauri/src/platform/menu.rs) arrive as "menu" events.
  React.useEffect(() => {
    const p = listen<string>("menu", (e) => {
      const id = e.payload;
      if (id === "view:toggle-sidebar") toggle();
      else if (id === "go:settings") navigate("/settings");
      else if (id === "go:overview") navigate("/");
      else if (id.startsWith("go:")) navigate(`/${id.slice(3)}`);
      else window.dispatchEvent(new CustomEvent("studyspace:menu", { detail: id }));
    });
    return () => {
      p.then((un) => un());
    };
  }, [navigate, toggle]);

  return (
    <div className="flex h-full w-full bg-window text-fg">
      {!effectiveCollapsed && (
        <Sidebar
          width={width}
          onResize={(w) => {
            setWidth(w);
            persist(w, collapsed);
          }}
          onCollapse={toggle}
        />
      )}
      <div className="flex min-w-0 flex-1 flex-col">
        <Toolbar sidebarCollapsed={effectiveCollapsed} onToggleSidebar={() => (focusMode ? useApp.getState().setFocusMode(false) : toggle())} scrolled={scrolled} />
        <CalendarFocusSync />
        <ScrollContext.Provider value={setScrolled}>
          <div className="flex min-h-0 flex-1">
            <main id="main" className="relative min-h-0 min-w-0 flex-1">
              <Outlet />
            </main>
            {/* documents: global source viewer, an inline right pane (Phase 5, design review #2) */}
            <SourceViewerHost />
          </div>
        </ScrollContext.Provider>
      </div>
    </div>
  );
}

/** Standard scrolling page container with width tiers (DESIGN_SYSTEM §5.4). */
export function Page({
  width = "wide",
  children,
  className,
  aside,
}: {
  width?: "reading" | "form" | "wide" | "fluid";
  children: React.ReactNode;
  className?: string;
  aside?: React.ReactNode;
}) {
  const setScrolled = React.useContext(ScrollContext);
  const viewerOpen = useSourceViewer((s) => !!s.target);
  React.useEffect(() => () => setScrolled(false), [setScrolled]);
  const max = width === "reading" ? "max-w-reading" : width === "form" ? "max-w-form" : width === "wide" ? "max-w-wide" : "";
  return (
    <div className="flex h-full">
      <div className="min-w-0 flex-1 overflow-y-auto" onScroll={(e) => setScrolled((e.target as HTMLElement).scrollTop > 0)}>
        <div className={`mx-auto w-full px-[var(--page-gutter)] pb-16 pt-4 ${max} ${className ?? ""}`}>{children}</div>
      </div>
      {/* Only one right pane at a time: the source viewer temporarily hides (not unmounts) a page inspector. */}
      {aside && <div className={viewerOpen ? "hidden" : "contents"}>{aside}</div>}
    </div>
  );
}
