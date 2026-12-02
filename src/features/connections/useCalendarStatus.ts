import * as React from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { calendarApi, calendarKeys, type CalendarStatus } from "@/lib/ipc/calendar";

/** Live Google Calendar status: query + `calendar://status` / `calendar://changed` events. */
export function useCalendarStatus() {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: calendarKeys.status, queryFn: calendarApi.status, staleTime: 30_000 });
  React.useEffect(() => {
    const un1 = listen<CalendarStatus>("calendar://status", (e) => qc.setQueryData(calendarKeys.status, e.payload));
    // Busy time changed: planner views and plan status must refresh.
    const un2 = listen("calendar://changed", () => qc.invalidateQueries({ queryKey: ["planning"] }));
    return () => {
      un1.then((u) => u());
      un2.then((u) => u());
    };
  }, [qc]);
  return q;
}

/** Ask the backend to sync when the window regains focus (debounced in Rust). Mount once. */
export function CalendarFocusSync() {
  React.useEffect(() => {
    const onFocus = () => {
      calendarApi.focus().catch(() => {});
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);
  useCalendarStatus();
  return null;
}
