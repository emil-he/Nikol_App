import { call } from "./client";

/** Mirrors `services::calendar_sync` DTOs (camelCase). */
export interface CalendarDto {
  id: string;
  summary: string;
  timeZone: string | null;
  accessRole: string | null;
  primary: boolean;
  selected: boolean;
  tentativeBusy: boolean;
  allDayBusy: boolean;
  privacyGeneric: boolean;
  removed: boolean;
  lastSuccessAt: number | null;
  syncStatus: "never" | "ok" | "error" | "resyncing";
  error: string | null;
  eventCount: number;
}

export interface CalendarAccount {
  id: string;
  email: string | null;
  status: "connected" | "needs_reauth" | "disconnected";
  lastError: string | null;
  connectedAt: number;
  calendars: CalendarDto[];
}

export type CalendarState = "not_configured" | "not_connected" | "connected" | "needs_reauth" | "error";

export interface CalendarStatus {
  configured: boolean;
  clientIdHint: string | null;
  hasClientSecret: boolean;
  state: CalendarState;
  accounts: CalendarAccount[];
  lastSuccessAt: number | null;
  lastAttemptAt: number | null;
  lastError: string | null;
  stale: boolean;
  offline: boolean;
  /** Kind of the last failure: network, Google rate limiting, or a Google-side problem. */
  errorKind: "offline" | "rate_limited" | "provider" | null;
  eventsCached: number;
  calendarsSynced: number;
  windowEndAt: number | null;
  syncing: boolean;
  pollMinutes: number;
}

export interface SyncReport {
  skipped: boolean;
  accounts: number;
  calendarsSynced: number;
  fullSyncs: number;
  incrementalSyncs: number;
  availabilityChanged: boolean;
  errors: string[];
}

export const calendarKeys = {
  status: ["calendar", "status"] as const,
};

export const calendarApi = {
  status: () => call<CalendarStatus>("calendar_status"),
  setClient: (clientId: string, clientSecret: string | null) => call<CalendarStatus>("calendar_set_client", { clientId, clientSecret }),
  clearClient: () => call<CalendarStatus>("calendar_clear_client"),
  /** Opens the browser and resolves after the user finishes (or cancels) Google sign-in. */
  connect: () => call<CalendarStatus>("calendar_connect"),
  cancelConnect: () => call<void>("calendar_connect_cancel"),
  syncNow: () => call<SyncReport>("calendar_sync_now"),
  focus: () => call<void>("calendar_focus"),
  setSelected: (calendarId: string, selected: boolean) => call<CalendarStatus>("calendar_set_selected", { calendarId, selected }),
  setPolicy: (calendarId: string, p: { tentativeBusy: boolean; allDayBusy: boolean; privacyGeneric: boolean }) =>
    call<CalendarStatus>("calendar_set_policy", { calendarId, ...p }),
  disconnect: (accountId: string, purge: boolean) => call<CalendarStatus>("calendar_disconnect", { accountId, purge }),
};

/** Short, honest one-line status for the sidebar footer. */
export function calendarStatusLine(s: CalendarStatus | undefined, now: number): { text: string; tone: "ok" | "warn" | "off" } {
  if (!s || s.state === "not_configured" || s.state === "not_connected") return { text: "Not connected", tone: "off" };
  if (s.state === "needs_reauth") return { text: "Needs sign-in", tone: "warn" };
  if (s.syncing && !s.lastSuccessAt) return { text: "Syncing…", tone: "off" };
  if (s.offline) return { text: "Offline · cached", tone: "warn" };
  if (s.state === "error") return { text: s.errorKind === "rate_limited" ? "Retrying soon" : "Sync problem", tone: "warn" };
  if (!s.lastSuccessAt) return { text: "Not synced yet", tone: "off" };
  const min = Math.max(0, Math.round((now - s.lastSuccessAt) / 60_000));
  const ago = min < 1 ? "just now" : min < 60 ? `${min} min ago` : `${Math.round(min / 60)} h ago`;
  return { text: `Synced ${ago}`, tone: s.stale ? "warn" : "ok" };
}
