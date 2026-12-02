import { describe, expect, it } from "vitest";
import { calendarStatusLine, type CalendarStatus } from "./calendar";

const base: CalendarStatus = {
  configured: true,
  clientIdHint: "123…",
  hasClientSecret: false,
  state: "connected",
  accounts: [],
  lastSuccessAt: null,
  lastAttemptAt: null,
  lastError: null,
  stale: false,
  offline: false,
  errorKind: null,
  eventsCached: 0,
  calendarsSynced: 0,
  windowEndAt: null,
  syncing: false,
  pollMinutes: 5,
};

describe("calendarStatusLine", () => {
  const now = Date.parse("2026-12-07T12:00:00Z");
  it("never claims synced before a confirmed success", () => {
    expect(calendarStatusLine(base, now).text).toBe("Not synced yet");
    expect(calendarStatusLine(undefined, now)).toEqual({ text: "Not connected", tone: "off" });
    expect(calendarStatusLine({ ...base, state: "not_configured" }, now).text).toBe("Not connected");
  });
  it("reports age, staleness, offline and reauth honestly", () => {
    expect(calendarStatusLine({ ...base, lastSuccessAt: now - 4 * 60_000 }, now)).toEqual({ text: "Synced 4 min ago", tone: "ok" });
    expect(calendarStatusLine({ ...base, lastSuccessAt: now - 3 * 3_600_000, stale: true }, now)).toEqual({ text: "Synced 3 h ago", tone: "warn" });
    expect(calendarStatusLine({ ...base, offline: true, state: "error", lastSuccessAt: now }, now).text).toBe("Offline · cached");
    expect(calendarStatusLine({ ...base, state: "needs_reauth" }, now).tone).toBe("warn");
  });
});
