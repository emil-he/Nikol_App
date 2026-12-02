/**
 * Timer and study-session IPC (mirrors src-tauri/src/services/timer.rs and
 * commands/timer.rs). Display time is derived from `snapshotAt` + `netS`;
 * the UI interval only repaints.
 */
import { call, requestId } from "./client";
import type { ColorKey } from "./types";

export type Activity = "reading" | "refresh" | "active_recall" | "review" | "mock" | "research" | "writing" | "group_work" | "other";
export const ACTIVITY_LABELS: Record<Activity, string> = {
  reading: "Reading",
  refresh: "Refresh",
  active_recall: "Active recall",
  review: "Review",
  mock: "Mock exam",
  research: "Research",
  writing: "Writing",
  group_work: "Group work",
  other: "Other",
};

export type SessionState = "running" | "paused" | "stopped_pending_save" | "saved" | "discarded";

export interface PauseDto {
  start: number;
  end: number | null;
}
export interface GapDto {
  id: string;
  start: number;
  end: number;
  reason: "app_not_running" | "suspended" | "clock_jump";
  resolution: "pending" | "included" | "excluded";
}
export interface SegmentDto {
  id: string;
  ordinal: number;
  startAt: number | null;
  endAt: number | null;
  allocationS: number;
  courseId: string | null;
  courseCode: string | null;
  courseColor: ColorKey | null;
  chapterId: string | null;
  chapterName: string | null;
  topicId: string | null;
  assignmentId: string | null;
  activity: Activity | null;
}
export interface SessionDto {
  id: string;
  title: string;
  courseId: string | null;
  courseCode: string | null;
  courseTitle: string | null;
  courseColor: ColorKey | null;
  chapterId: string | null;
  chapterName: string | null;
  topicId: string | null;
  topicTitle: string | null;
  assignmentId: string | null;
  taskId: string | null;
  plannedBlockId: string | null;
  activity: Activity;
  notes: string;
  focusGoal: string;
  state: SessionState;
  origin: "timer" | "manual" | "retroactive";
  timezone: string;
  startedAt: number;
  endedAt: number | null;
  netS: number;
  pausedS: number;
  revision: number;
  edited: boolean;
  pauses: PauseDto[];
  gaps: GapDto[];
  segments: SegmentDto[];
}
export interface TimerState {
  session: SessionDto | null;
  snapshotAt: number;
}
export interface Attribution {
  title?: string | null;
  courseId?: string | null;
  chapterId?: string | null;
  topicId?: string | null;
  assignmentId?: string | null;
  taskId?: string | null;
  plannedBlockId?: string | null;
  activity?: Activity | null;
  notes?: string | null;
  focusGoal?: string | null;
}
export interface SaveInput {
  attribution?: Attribution | null;
  taskProgress?: { taskId: string; remainingS?: number | null; status?: "in_progress" | "partial" | "completed" | null } | null;
}
export interface ManualInput {
  attribution: Attribution;
  startedAt: number;
  endedAt: number;
  breakS?: number | null;
}
export interface SessionEdit {
  expectedRevision: number;
  attribution: Attribution;
  startedAt: number;
  endedAt: number;
  reason?: string | null;
}
export interface SegmentInput {
  startAt?: number | null;
  endAt?: number | null;
  allocationS?: number | null;
  courseId?: string | null;
  chapterId?: string | null;
  topicId?: string | null;
  assignmentId?: string | null;
  activity?: Activity | null;
}

/** Copy the attribution fields of a session for an edit/save payload. */
export function attributionOf(s: SessionDto): Attribution {
  return {
    title: s.title,
    courseId: s.courseId,
    chapterId: s.chapterId,
    topicId: s.topicId,
    assignmentId: s.assignmentId,
    taskId: s.taskId,
    plannedBlockId: s.plannedBlockId,
    activity: s.activity,
    notes: s.notes,
    focusGoal: s.focusGoal,
  };
}

/** Measured seconds at wall time `now` (repaint helper; never persisted). */
export function liveSeconds(st: TimerState, now: number): number {
  const s = st.session;
  if (!s) return 0;
  const live = s.state === "running" ? Math.max(0, Math.floor((now - st.snapshotAt) / 1000)) : 0;
  return s.netS + live;
}

export function pendingGaps(s: SessionDto | null | undefined): GapDto[] {
  return (s?.gaps ?? []).filter((g) => g.resolution === "pending");
}

export const timerApi = {
  state: () => call<TimerState>("timer_state"),
  start: (attribution: Attribution, rid = requestId()) => call<TimerState>("timer_start", { requestId: rid, attribution }),
  pause: (rid = requestId()) => call<TimerState>("timer_pause", { requestId: rid }),
  resume: (rid = requestId()) => call<TimerState>("timer_resume", { requestId: rid }),
  stop: (rid = requestId()) => call<TimerState>("timer_stop", { requestId: rid }),
  save: (input: SaveInput, rid = requestId()) => call<SessionDto>("timer_save", { requestId: rid, input }),
  discard: (rid = requestId()) => call<TimerState>("timer_discard", { requestId: rid }),
  updateActive: (attribution: Attribution) => call<TimerState>("timer_update_active", { attribution }),
  setStart: (startedAt: number) => call<TimerState>("timer_set_start", { startedAt }),
  resolveGap: (gapId: string, resolution: "included" | "excluded") => call<SessionDto>("timer_resolve_gap", { gapId, resolution }),
  session: (id: string) => call<SessionDto>("session_get", { id }),
  createManual: (input: ManualInput, rid = requestId()) => call<SessionDto>("session_create_manual", { requestId: rid, input }),
  update: (id: string, edit: SessionEdit) => call<SessionDto>("session_update", { id, edit }),
  setDeleted: (id: string, deleted: boolean) => call<void>("session_set_deleted", { id, deleted }),
  setSegments: (id: string, segments: SegmentInput[]) => call<SessionDto>("session_set_segments", { id, segments }),
  closeChoice: (choice: "tray" | "quit", remember: boolean) => call<void>("app_close_choice", { choice, remember }),
  quit: (pauseFirst: boolean) => call<void>("app_quit", { pauseFirst }),
};

export const timerKeys = {
  state: ["timer"] as const,
  history: ["time-history"] as const,
  analytics: ["time-analytics"] as const,
};
