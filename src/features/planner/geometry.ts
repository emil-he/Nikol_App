/** Pure layout helpers for the planner's time grid (tested in geometry.test.ts). */
import { dateKey, wallMinute } from "./zoned";

export interface Span {
  id: string;
  start: number;
  end: number;
}

export interface DaySegment<T extends { id: string }> {
  item: T;
  startMin: number;
  endMin: number;
  continuesBefore?: boolean;
  continuesAfter?: boolean;
}

/** Clip spans to one local day; minutes are wall-clock minutes after midnight. */
export function segmentsForDay<T extends Span>(items: T[], dayStartMs: number, dayEndMs: number, tz: string): DaySegment<T>[] {
  const out: DaySegment<T>[] = [];
  for (const it of items) {
    if (it.end <= dayStartMs || it.start >= dayEndMs) continue;
    const before = it.start < dayStartMs;
    const after = it.end > dayEndMs;
    const startMin = before ? 0 : wallMinute(it.start, tz);
    const endMin = after || it.end === dayEndMs ? 1440 : wallMinute(it.end, tz);
    out.push({ item: it, startMin, endMin: Math.max(endMin, startMin + 1), continuesBefore: before, continuesAfter: after });
  }
  return out;
}

export interface Laid<T extends { id: string }> {
  seg: DaySegment<T>;
  lane: number;
  lanes: number;
}

/** Side-by-side lanes for overlapping segments (deterministic: start, end, id). */
export function layoutLanes<T extends { id: string }>(segs: DaySegment<T>[]): Laid<T>[] {
  const sorted = [...segs].sort((a, b) => a.startMin - b.startMin || b.endMin - a.endMin || a.item.id.localeCompare(b.item.id));
  const out: Laid<T>[] = [];
  let cluster: Laid<T>[] = [];
  let clusterEnd = -1;
  let laneEnds: number[] = [];
  const flush = () => {
    const n = Math.max(1, laneEnds.length);
    for (const l of cluster) l.lanes = n;
    out.push(...cluster);
    cluster = [];
    laneEnds = [];
  };
  for (const s of sorted) {
    if (cluster.length && s.startMin >= clusterEnd) flush();
    let lane = laneEnds.findIndex((e) => e <= s.startMin);
    if (lane === -1) {
      lane = laneEnds.length;
      laneEnds.push(s.endMin);
    } else {
      laneEnds[lane] = s.endMin;
    }
    cluster.push({ seg: s, lane, lanes: 1 });
    clusterEnd = Math.max(clusterEnd, s.endMin);
  }
  if (cluster.length) flush();
  return out;
}

/** Hours to show: default 07–22, widened to fit study windows and blocks; a span crossing midnight shows the full day. */
export function visibleHours(spans: { start: number; end: number }[], tz: string): [number, number] {
  let lo = 7;
  let hi = 22;
  for (const s of spans) {
    if (dateKey(s.start, tz) !== dateKey(s.end - 1, tz)) return [0, 24];
    lo = Math.min(lo, Math.floor(wallMinute(s.start, tz) / 60));
    hi = Math.max(hi, Math.ceil(wallMinute(s.end - 1, tz) / 60 + 1 / 60));
  }
  return [Math.max(0, lo), Math.min(24, hi)];
}

export function minuteToY(min: number, firstHour: number, hourPx: number): number {
  return ((min - firstHour * 60) / 60) * hourPx;
}

export function yToMinute(y: number, firstHour: number, hourPx: number): number {
  return Math.round((y / hourPx) * 60 + firstHour * 60);
}

export function snapMinutes(min: number, step = 15): number {
  return Math.round(min / step) * step;
}
