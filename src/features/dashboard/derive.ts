/** Pure derivations for the Overview dashboard (unit-tested; no I/O). */
import { formatDuration } from "@/lib/format";
import type { RevisionRow } from "@/lib/ipc/revision";
import type { TodaySummary } from "@/lib/ipc/insights";

/** "3 h 20 min available today · 2 h 10 min planned · 0 h 42 min logged" — or honest gaps. */
export function todayHeadline(t: TodaySummary, loggedS: number): string {
  const parts: string[] = [];
  parts.push(t.hasStudyWindows ? `${formatDuration(t.availableS)} available today` : "No study time available today");
  parts.push(`${formatDuration(t.plannedS)} planned`);
  parts.push(`${formatDuration(loggedS)} logged`);
  return parts.join(" · ");
}

export interface RevisionSummary {
  /** Dated items that are due now, oldest first. */
  due: RevisionRow[];
  overdue: number;
  /** The course with the most due items (ties: earliest due), for a one-click review round. */
  topCourse: { courseId: string; courseCode: string; itemIds: string[] } | null;
  /** Every course with due items, most items first (one review button per course). */
  byCourse: { courseId: string; courseCode: string; courseColor: RevisionRow["courseColor"]; itemIds: string[] }[];
}

/** Same "due now" definition as the Revision page and the sidebar badge: dated, open, due ≤ now. */
export function buildRevisionSummary(rows: RevisionRow[], now: number): RevisionSummary {
  const due = rows
    .filter((r) => r.state !== "resolved" && r.dueAt !== null && r.dueAt <= now && (r.state === "open" || (r.snoozedUntil ?? 0) <= now))
    .sort((a, b) => a.dueAt! - b.dueAt! || a.id.localeCompare(b.id));
  const overdue = due.filter((r) => r.dueAt! < now - 86_400_000).length;
  const byCourse = new Map<string, RevisionRow[]>();
  for (const r of due) byCourse.set(r.courseId, [...(byCourse.get(r.courseId) ?? []), r]);
  let top: RevisionSummary["topCourse"] = null;
  let best: RevisionRow[] = [];
  for (const [courseId, items] of byCourse) {
    if (items.length > best.length || (items.length === best.length && best[0] && items[0]!.dueAt! < best[0].dueAt!)) {
      best = items;
      top = { courseId, courseCode: items[0]!.courseCode, itemIds: items.map((i) => i.id) };
    }
  }
  const groups = [...byCourse.entries()]
    .map(([courseId, items]) => ({ courseId, courseCode: items[0]!.courseCode, courseColor: items[0]!.courseColor, itemIds: items.map((i) => i.id), first: items[0]!.dueAt! }))
    .sort((a, b) => b.itemIds.length - a.itemIds.length || a.first - b.first || a.courseCode.localeCompare(b.courseCode))
    .map(({ courseId, courseCode, courseColor, itemIds }) => ({ courseId, courseCode, courseColor, itemIds }));
  return { due, overdue, topCourse: top, byCourse: groups };
}

/**
 * The one block in today's plan that offers "Start" (design review #8a): the block in
 * progress now, otherwise the next upcoming one. Completed/skipped/missed never qualify.
 */
export function actionableBlockId(blocks: { id: string; start: number; end: number; state: string }[], now: number): string | null {
  const open = blocks.filter((b) => (b.state === "planned" || b.state === "in_progress") && b.end > now);
  const current = open.find((b) => b.start <= now);
  if (current) return current.id;
  const next = [...open].sort((a, b) => a.start - b.start)[0];
  return next?.id ?? null;
}
