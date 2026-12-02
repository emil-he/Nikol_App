import { call } from "./client";
import type { ColorKey, MasteryStatus } from "./types";

/** Mirrors `src-tauri/src/services/revision.rs` (Phase 6). */

export type RevisionReason = "flagged" | "incorrect" | "partial" | "guided" | "scheduled_review" | "final_review";

export const REASON_LABELS: Record<RevisionReason, string> = {
  flagged: "Flagged by you",
  incorrect: "Incorrect",
  partial: "Partly right",
  guided: "Answered with help",
  scheduled_review: "Scheduled review",
  final_review: "Final review",
};

export interface RevisionRow {
  id: string;
  courseId: string;
  courseCode: string;
  courseColor: ColorKey;
  questionId: string | null;
  questionText: string | null;
  topicId: string | null;
  topicTitle: string | null;
  chapterId: string | null;
  chapterName: string | null;
  origin: "manual" | "automatic";
  reason: RevisionReason;
  priority: number;
  dueAt: number | null;
  state: "open" | "snoozed" | "resolved";
  snoozedUntil: number | null;
  note: string;
  status: MasteryStatus;
  ambiguous: boolean;
  firstIndependent: number | null;
  latestIndependent: number | null;
  trend: number[];
  attempts: number;
  createdAt: number;
}

export interface RevisionFilter {
  courseId?: string | null;
  chapterId?: string | null;
  topicId?: string | null;
  roundId?: string | null;
  status?: MasteryStatus | null;
  dueBefore?: number | null;
  manualOnly?: boolean;
  includeResolved?: boolean;
}

export interface Workload {
  openItems: number;
  dueNow: number;
  undated: number;
  overdue: number;
  dueNext7Days: number;
  estimatedMinutes: number;
  minutesPerItem: number;
}

export const revisionApi = {
  flag: (questionId: string, flagged: boolean, note?: string) => call<boolean>("revision_flag", { questionId, flagged, note: note ?? null }),
  list: (filter: RevisionFilter) => call<RevisionRow[]>("revision_list", { filter }),
  update: (id: string, update: { action: "resolve" | "reopen" | "snooze" | "update"; snoozeUntil?: number | null; priority?: number | null; note?: string | null }) =>
    call<void>("revision_update", { id, update }),
  workload: (courseId: string | null) => call<Workload>("revision_workload", { courseId }),
  exportCsv: (filter: RevisionFilter, grant: string) => call<number>("revision_export_csv", { filter, grant }),
  overrideMastery: (subjectKind: "topic" | "question", subjectId: string, status: MasteryStatus, reason: string) =>
    call<void>("mastery_override", { subjectKind, subjectId, status, reason }),
};

export const revisionKeys = {
  list: (filter: RevisionFilter) => ["revision", filter] as const,
  all: ["revision"] as const,
  workload: (courseId: string | null) => ["revision-workload", courseId] as const,
};
