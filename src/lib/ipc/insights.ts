/** Phase 8 IPC: dashboard, learning analytics, suggested tasks, example course. Mirrors `commands/insights.rs`. */
import { call, requestId } from "./client";
import type { ColorKey, StatusCounts } from "./types";
import type { Workload } from "./revision";

export interface TodaySummary {
  date: string;
  dayStart: number;
  dayEnd: number;
  availableS: number;
  remainingAvailableS: number;
  dailyMaxS: number;
  plannedS: number;
  completedPlannedS: number;
  hasStudyWindows: boolean;
}

export interface Accuracy {
  questions: number;
  earned: number;
  possible: number;
  ratio: number | null;
}

/** Mutually exclusive revision buckets that sum to `open`. */
export interface Backlog {
  overdue: number;
  dueToday: number;
  next7Days: number;
  later: number;
  undated: number;
  open: number;
}

export interface ChapterLearning {
  chapterId: string;
  number: number;
  name: string;
  confirmedTopics: number;
  assessedTopics: number;
  masteredTopics: number;
  firstIndependent: Accuracy;
  latestIndependent: Accuracy;
}

export interface LearningAnalytics {
  courseId: string | null;
  questionCount: number;
  gradedAttempts: number;
  independentAttempts: number;
  assistedAttempts: number;
  firstIndependent: Accuracy;
  latestIndependent: Accuracy;
  confirmedTopics: number;
  assessedTopics: number;
  masteredTopics: number;
  ambiguousTopics: number;
  /** Statuses set without graded evidence (manual override / prior progress). */
  unearnedTopics: number;
  mastery: StatusCounts;
  backlog: Backlog;
  revision: Workload;
  chapters: ChapterLearning[];
  disclosure: string;
  excludesExampleCourse: boolean;
}

export type SuggestionOrigin = "suggested" | "ai";

export interface Suggestion {
  key: string;
  courseId: string;
  courseCode: string;
  courseColor: ColorKey;
  assessmentId: string | null;
  assignmentId: string | null;
  chapterId: string | null;
  topicId: string | null;
  title: string;
  completionCriteria: string;
  taskType: string;
  estimateS: number;
  rationale: string;
  prerequisiteKey: string | null;
  origin: SuggestionOrigin;
  isDemo: boolean;
}

export interface SuggestionSet {
  courseId: string;
  courseCode: string;
  courseColor: ColorKey;
  assessmentId: string | null;
  assignmentId: string | null;
  title: string;
  dueAt: number;
  items: Suggestion[];
  /** Free study time from now until the deadline (other open work also competes for it). */
  availableBeforeS: number;
  notes: string[];
}

export type ConfirmItem = Omit<Suggestion, "courseCode" | "courseColor" | "rationale" | "isDemo">;

export interface ConfirmResult {
  createdTaskIds: string[];
  skipped: string[];
}

export function toConfirmItem(s: Suggestion, edits?: { title?: string; estimateS?: number }): ConfirmItem {
  return {
    key: s.key,
    courseId: s.courseId,
    assessmentId: s.assessmentId,
    assignmentId: s.assignmentId,
    chapterId: s.chapterId,
    topicId: s.topicId,
    title: edits?.title ?? s.title,
    completionCriteria: s.completionCriteria,
    taskType: s.taskType,
    estimateS: edits?.estimateS ?? s.estimateS,
    prerequisiteKey: s.prerequisiteKey,
    origin: s.origin,
  };
}

export const insightsApi = {
  today: () => call<TodaySummary>("dashboard_today"),
  learning: (courseId: string | null) => call<LearningAnalytics>("learning_analytics", { courseId }),
  suggestions: (courseId: string | null) => call<SuggestionSet[]>("suggestions_list", { courseId }),
  suggestionsForAssessment: (assessmentId: string) => call<SuggestionSet>("suggestions_for_assessment", { assessmentId }),
  confirm: (items: ConfirmItem[], rid = requestId()) => call<ConfirmResult>("suggestions_confirm", { requestId: rid, items }),
  proposeForAssignment: (assignmentId: string, rid = requestId()) => call<SuggestionSet>("assignment_propose_tasks", { assignmentId, requestId: rid }),
  exampleStatus: () => call<string | null>("example_course_status"),
  createExample: () => call<string>("example_course_create"),
  removeExample: () => call<void>("example_course_remove"),
};

export const insightKeys = {
  today: ["insights", "today"] as const,
  learning: (courseId: string | null) => ["insights", "learning", courseId] as const,
  suggestions: (courseId: string | null) => ["insights", "suggestions", courseId] as const,
  example: ["insights", "example"] as const,
};
