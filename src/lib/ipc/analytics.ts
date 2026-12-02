/** Time analytics + history IPC (mirrors services/time_analytics.rs). */
import { call } from "./client";
import type { ColorKey } from "./types";
import type { SessionDto } from "./timer";

export type RangeKind = "day" | "week" | "month" | "semester" | "custom";
export interface RangeSpec {
  kind: RangeKind;
  anchor?: string | null;
  start?: string | null;
  end?: string | null;
  semesterId?: string | null;
  includeArchived?: boolean;
  /** Restrict to one course (Course › Analytics). Global views exclude the example course. */
  courseId?: string | null;
}
export interface ResolvedRange {
  kind: RangeKind;
  startDate: string;
  endDate: string;
  startMs: number;
  endMs: number;
  timezone: string;
  label: string;
}
export interface Bucket {
  key: string;
  label: string;
  sublabel: string | null;
  color: ColorKey | null;
  seconds: number;
  percent: number;
}
export interface DayPoint {
  date: string;
  totalS: number;
  plannedS: number;
  byCourse: Record<string, number>;
}
export interface PlannedVsActual {
  hasPlan: boolean;
  blockCount: number;
  plannedS: number;
  linkedActualS: number;
  unlinkedActualS: number;
}
export interface TimeAnalytics {
  range: ResolvedRange;
  totalS: number;
  uncategorizedS: number;
  sessionCount: number;
  includesActiveSession: boolean;
  byCourse: Bucket[];
  byChapter: Bucket[];
  byActivity: Bucket[];
  daily: DayPoint[];
  plannedVsActual: PlannedVsActual;
}
export interface HistoryEntry {
  session: SessionDto;
  secondsInDay: number;
}
export interface HistoryDay {
  date: string;
  totalS: number;
  entries: HistoryEntry[];
}
export interface History {
  range: ResolvedRange;
  totalS: number;
  days: HistoryDay[];
}

export const analyticsApi = {
  time: (spec: RangeSpec) => call<TimeAnalytics>("time_analytics", { spec }),
  history: (spec: RangeSpec) => call<History>("time_history", { spec }),
  exportCsv: (spec: RangeSpec, grant: string) => call<number>("time_export_csv", { spec, grant }),
};

/** Shift an anchor date (YYYY-MM-DD) by one period. Pure date math in UTC to avoid DST drift. */
export function shiftAnchor(anchor: string, kind: RangeKind, dir: -1 | 1): string {
  const [y, m, d] = anchor.split("-").map(Number) as [number, number, number];
  const dt = new Date(Date.UTC(y, m - 1, d));
  if (kind === "day") dt.setUTCDate(dt.getUTCDate() + dir);
  else if (kind === "week") dt.setUTCDate(dt.getUTCDate() + 7 * dir);
  else if (kind === "month") {
    dt.setUTCDate(1);
    dt.setUTCMonth(dt.getUTCMonth() + dir);
  }
  return dt.toISOString().slice(0, 10);
}
