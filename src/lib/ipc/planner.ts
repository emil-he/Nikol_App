/**
 * Phase 3 IPC: assessments, assignments, tasks and the planner.
 * Mirrors `src-tauri/src/services/{assessments,assignments,tasks,planner}.rs` and
 * `src-tauri/src/domain/scheduler.rs` (camelCase serde).
 */
import { call } from "./client";
import type { ColorKey } from "./types";

// ---------------------------------------------------------------- assessments
export type AssessmentKind = "exam" | "midterm" | "final" | "quiz" | "presentation" | "other";
export interface Assessment {
  id: string;
  courseId: string;
  courseCode: string;
  courseColor: ColorKey;
  title: string;
  kind: AssessmentKind;
  dueAt: number;
  dateOnly: boolean;
  dueDate: string | null;
  cutoffMinute: number | null;
  timezone: string;
  weight: number | null;
  score: number | null;
  maxScore: number | null;
  format: string | null;
  scopeAll: boolean;
  chapterIds: string[];
  topicIds: string[];
  finalReviewMinutes: number;
  status: "upcoming" | "done" | "cancelled";
  notes: string;
}
export interface AssessmentInput {
  title: string;
  kind?: AssessmentKind;
  dueAt?: number | null;
  dateOnly: boolean;
  dueDate?: string | null;
  timezone?: string | null;
  weight?: number | null;
  score?: number | null;
  maxScore?: number | null;
  format?: string | null;
  scopeAll: boolean;
  chapterIds: string[];
  topicIds: string[];
  finalReviewMinutes?: number | null;
  status?: Assessment["status"];
  notes?: string | null;
}

// ---------------------------------------------------------------- assignments
export type WorkStatus = "backlog" | "ready" | "scheduled" | "in_progress" | "partial" | "completed" | "skipped" | "cancelled";
export interface Milestone {
  id: string;
  title: string;
  dueAt: number | null;
  done: boolean;
  sortOrder: number;
}
export interface Assignment {
  id: string;
  courseId: string;
  courseCode: string;
  courseColor: ColorKey;
  title: string;
  instructions: string;
  rubric: string;
  dueAt: number;
  dateOnly: boolean;
  dueDate: string | null;
  cutoffMinute: number | null;
  timezone: string;
  weight: number | null;
  score: number | null;
  maxScore: number | null;
  estimateS: number | null;
  status: WorkStatus;
  milestones: Milestone[];
  taskEstimateS: number;
  taskRemainingS: number;
  taskCount: number;
}
export interface AssignmentInput {
  title: string;
  instructions?: string | null;
  rubric?: string | null;
  dueAt?: number | null;
  dateOnly: boolean;
  dueDate?: string | null;
  timezone?: string | null;
  weight?: number | null;
  score?: number | null;
  maxScore?: number | null;
  estimateS?: number | null;
  status?: WorkStatus;
}

// ---------------------------------------------------------------- tasks
export type TaskType = "reading" | "active_recall" | "review" | "practice" | "writing" | "research" | "mock" | "final_review" | "other";
export interface Task {
  id: string;
  courseId: string;
  courseCode: string;
  courseColor: ColorKey;
  chapterId: string | null;
  topicId: string | null;
  assignmentId: string | null;
  assessmentId: string | null;
  title: string;
  completionCriteria: string;
  taskType: TaskType;
  estimateS: number;
  remainingS: number;
  earliestStartAt: number | null;
  deadlineAt: number | null;
  importance: number | null;
  splittable: boolean;
  minBlockS: number | null;
  status: WorkStatus;
  origin: "manual" | "ai" | "revision" | "system";
  prerequisiteIds: string[];
  plannedS: number;
  completedAt: number | null;
}
export interface TaskInput {
  chapterId?: string | null;
  topicId?: string | null;
  assignmentId?: string | null;
  assessmentId?: string | null;
  title: string;
  completionCriteria?: string | null;
  taskType?: TaskType;
  estimateS: number;
  remainingS?: number | null;
  earliestStartAt?: number | null;
  deadlineAt?: number | null;
  importance?: number | null;
  splittable?: boolean;
  minBlockS?: number | null;
  status?: WorkStatus;
  prerequisiteIds: string[];
}
export interface TaskFilter {
  courseId?: string | null;
  assignmentId?: string | null;
  assessmentId?: string | null;
  includeDone?: boolean;
}

// ---------------------------------------------------------------- planner
export interface Shortfall {
  deadlineAt: number;
  label: string;
  requiredS: number;
  capacityS: number;
  shortfallS: number;
  taskIds: string[];
}
export type UnscheduledReason =
  | "no_capacity_before_deadline"
  | "prerequisite_unscheduled"
  | "not_released_in_horizon"
  | "no_slot_for_unsplittable"
  | "fragments_below_min_block"
  | "beyond_horizon";
export interface Unscheduled {
  taskId: string;
  title: string;
  unscheduledS: number;
  reason: UnscheduledReason;
}
export interface PlanConflict {
  blockId: string;
  title: string;
  start: number;
  end: number;
  withLabel: string;
  withStart: number;
  withEnd: number;
}
export interface DayCapacity {
  date: string;
  freeS: number;
  capS: number;
  allocatedS: number;
}
export interface Diagnostics {
  shortfalls: Shortfall[];
  unscheduled: Unscheduled[];
  heuristicGapS: number;
  conflicts: PlanConflict[];
  assumptions: string[];
  capacityByDay: DayCapacity[];
}
export interface ProposedBlock {
  taskId: string;
  courseId: string;
  courseCode: string;
  courseColor: ColorKey;
  title: string;
  start: number;
  end: number;
  preservedFrom: string | null;
}
export interface DiffEntry {
  kind: "added" | "removed" | "moved" | "unchanged";
  taskId: string | null;
  title: string;
  courseCode: string;
  courseColor: ColorKey | "";
  oldStart: number | null;
  oldEnd: number | null;
  newStart: number | null;
  newEnd: number | null;
  reason: string;
}
export interface PlanDiff {
  entries: DiffEntry[];
  preservedS: number;
  addedS: number;
  removedS: number;
  added: number;
  removed: number;
  moved: number;
  unchanged: number;
}
export interface PlanPreview {
  planId: string;
  status: "preview" | "applied" | "discarded" | "superseded" | "undone";
  trigger: string;
  inputRevision: number;
  currentRevision: number;
  stale: boolean;
  generatedAt: number;
  horizonStart: number;
  horizonEnd: number;
  proposal: ProposedBlock[];
  diff: PlanDiff;
  diagnostics: Diagnostics;
}
export interface PlannerStatus {
  currentRevision: number;
  appliedPlanId: string | null;
  appliedRevision: number | null;
  appliedAt: number | null;
  outOfDate: boolean;
  reason: string | null;
  pendingPreviewId: string | null;
  autoReplan: boolean;
  eligibleTasks: number;
  missedBlocks: number;
  /** Open revision items that the next preview turns into review tasks (Phase 8). */
  pendingRevisionItems: number;
  /** Suggested study tasks for upcoming assessments awaiting review (Phase 8). */
  suggestionCount: number;
  appliedDiagnostics: Diagnostics | null;
}
export type BlockState = "planned" | "in_progress" | "completed" | "skipped" | "missed";
export interface BlockView {
  id: string;
  taskId: string | null;
  courseId: string | null;
  courseCode: string | null;
  courseColor: ColorKey | null;
  title: string;
  start: number;
  end: number;
  locked: boolean;
  state: BlockState;
  origin: "scheduler" | "manual";
  conflict: boolean;
  conflictWith: string | null;
  completionCriteria: string | null;
  taskEstimateS: number | null;
  taskRemainingS: number | null;
}
export interface BusyView {
  id: string;
  label: string;
  calendar: string;
  start: number;
  end: number;
  allDay: boolean;
}
export interface DeadlineView {
  kind: "assessment" | "assignment";
  id: string;
  title: string;
  courseCode: string;
  courseColor: ColorKey;
  dueAt: number;
  dateOnly: boolean;
}
export interface LabeledInterval {
  kind: string;
  label: string;
  start: number;
  end: number;
}
export interface PlannerView {
  timezone: string;
  blocks: BlockView[];
  busy: BusyView[];
  deadlines: DeadlineView[];
  windows: [number, number][];
  protected: LabeledInterval[];
}
export interface UndoReport {
  restored: number;
  notRestored: DiffEntry[];
}
export interface ReviewItem {
  blockId: string;
  taskId: string | null;
  title: string;
  courseCode: string | null;
  start: number;
  end: number;
  state: "missed" | "skipped";
  taskRemainingS: number | null;
}
export interface BlockCreate {
  taskId?: string | null;
  title?: string | null;
  start: number;
  end: number;
  locked?: boolean;
}

export const plannerApi = {
  assessments: {
    list: (courseId?: string | null, from?: number | null, to?: number | null) =>
      call<Assessment[]>("assessment_list", { courseId: courseId ?? null, from: from ?? null, to: to ?? null }),
    save: (id: string | null, courseId: string, input: AssessmentInput) => call<Assessment>("assessment_save", { id, courseId, input }),
    archive: (id: string) => call<void>("assessment_archive", { id }),
  },
  assignments: {
    list: (courseId: string | null, includeDone: boolean) => call<Assignment[]>("assignment_list", { courseId, includeDone }),
    save: (id: string | null, courseId: string, input: AssignmentInput) => call<Assignment>("assignment_save", { id, courseId, input }),
    archive: (id: string) => call<void>("assignment_archive", { id }),
    addMilestone: (assignmentId: string, title: string, dueAt: number | null) => call<string>("milestone_add", { assignmentId, title, dueAt }),
    setMilestoneDone: (id: string, done: boolean) => call<void>("milestone_set_done", { id, done }),
    deleteMilestone: (id: string) => call<void>("milestone_delete", { id }),
  },
  tasks: {
    list: (filter: TaskFilter) => call<Task[]>("task_list", { filter: { includeDone: false, ...filter } }),
    save: (id: string | null, courseId: string, input: TaskInput) => call<Task>("task_save", { id, courseId, input }),
    setStatus: (id: string, status: WorkStatus) => call<Task>("task_set_status", { id, status }),
    archive: (id: string) => call<void>("task_archive", { id }),
  },
  planner: {
    view: (from: number, to: number) => call<PlannerView>("planner_view", { from, to }),
    status: () => call<PlannerStatus>("planner_status"),
    preview: (trigger = "manual") => call<PlanPreview>("planner_preview", { trigger }),
    get: (planId: string) => call<PlanPreview>("planner_get_plan", { planId }),
    apply: (planId: string) => call<PlanPreview>("planner_apply", { planId }),
    discard: (planId: string) => call<void>("planner_discard", { planId }),
    undo: (planId: string) => call<UndoReport>("planner_undo", { planId }),
    auto: () => call<PlanPreview | null>("planner_auto"),
    review: (date: string) => call<ReviewItem[]>("planner_review", { date }),
    carryForward: (carryTaskIds: string[], dropTaskIds: string[]) => call<void>("planner_carry_forward", { carryTaskIds, dropTaskIds }),
    exportIcs: (grant: string, from: number, to: number) => call<void>("planner_export_ics", { grant, from, to }),
  },
  blocks: {
    create: (input: BlockCreate) => call<string>("block_create", { input }),
    move: (id: string, start: number, end: number) => call<void>("block_move", { id, start, end }),
    setLocked: (id: string, locked: boolean) => call<void>("block_set_locked", { id, locked }),
    skip: (id: string) => call<void>("block_skip", { id }),
    complete: (id: string) => call<void>("block_complete", { id }),
    remove: (id: string) => call<void>("block_delete", { id }),
  },
};

/** Query keys for Phase 3 data; invalidate `planKeys.all` after any planning write. */
export const planKeys = {
  all: ["planning"] as const,
  assessments: (courseId: string | null) => ["planning", "assessments", courseId] as const,
  assignments: (courseId: string | null) => ["planning", "assignments", courseId] as const,
  tasks: (f: TaskFilter) => ["planning", "tasks", f] as const,
  view: (from: number, to: number) => ["planning", "view", from, to] as const,
  status: ["planning", "status"] as const,
};
