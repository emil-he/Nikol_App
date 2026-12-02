import { call } from "./client";
import type { MasteryStatus } from "./types";

/** Mirrors `src-tauri/src/services/{rounds,questions,practice}.rs` (Phase 6). */

export type RoundType = "definitions" | "comparisons" | "lists" | "cases" | "application" | "mock" | "review" | "mixed_weak" | "custom";
export type RoundStatus = "not_started" | "in_progress" | "paused" | "complete";
export type QuestionType = "written" | "mcq" | "case" | "calculation";
export type ItemState = "not_started" | "presenting" | "draft_answer" | "submitted" | "evaluating" | "evaluated" | "complete" | "skipped";
export type AttemptType =
  | "first_independent"
  | "independent_retest"
  | "delayed_independent_retest"
  | "mixed_independent_retest"
  | "hinted"
  | "immediate_correction"
  | "i_dont_know";

export const ROUND_LABELS: Record<RoundType, string> = {
  definitions: "Definitions & concepts",
  comparisons: "Comparisons",
  lists: "Lists, rules & procedures",
  cases: "Cases & examples",
  application: "Application scenarios",
  mock: "Cumulative mock",
  review: "Review",
  mixed_weak: "Mixed weak topics",
  custom: "Custom",
};

export const QUESTION_TYPE_LABELS: Record<QuestionType, string> = {
  written: "Written answer",
  mcq: "Multiple choice",
  case: "Case",
  calculation: "Calculation",
};

export const ATTEMPT_LABELS: Record<AttemptType, string> = {
  first_independent: "Independent · first",
  independent_retest: "Independent · retest",
  delayed_independent_retest: "Independent · delayed retest",
  mixed_independent_retest: "Independent · mixed retest",
  hinted: "Assisted",
  immediate_correction: "Immediate correction",
  i_dont_know: "I don't know",
};

export interface RoundConfig {
  questionCount: number;
  topicIds: string[];
  questionTypes: QuestionType[];
  sourcePolicy: "strict" | "exam_only" | "general" | null;
  difficulty: number | null;
  maxPoints: number;
}

export interface RoundSummary {
  id: string;
  courseId: string;
  chapterId: string | null;
  chapterName: string | null;
  roundType: RoundType;
  title: string;
  sequenceNo: number;
  status: RoundStatus;
  config: RoundConfig;
  total: number;
  attempted: number;
  independent: number;
  skipped: number;
  cursorQuestionId: string | null;
  createdAt: number;
  updatedAt: number;
  completedAt: number | null;
}

export interface GenerationOutcome {
  created: number;
  rejected: number;
  rejectedReasons: string[];
  nearDuplicates: number;
  isDemo: boolean;
  provider: string;
  questionIds: string[];
}

export interface ChoiceView {
  id: string;
  key: string;
  text: string;
}

export interface SourceLabel {
  chunkId: string;
  documentVersionId: string;
  documentId: string | null;
  documentName: string;
  pageIndex: number;
  pageLabel: string;
  available: boolean;
}

export interface TopicRef {
  id: string;
  title: string;
  status: MasteryStatus;
  ambiguous: boolean;
}

export interface RevealedAnswer {
  rubric: { id: string; expected: string; points: number }[];
  correctChoiceIds: string[];
  rationale: string;
}

export interface AttemptView {
  id: string;
  attemptType: AttemptType;
  independent: boolean;
  answerText: string;
  choiceIds: string[];
  submittedAt: number;
  status: "submitted" | "evaluating" | "evaluated" | "failed" | "cancelled";
  score: number | null;
  maxPoints: number;
  correctedScore: number | null;
  correctionReason: string | null;
  errorCode: string | null;
  errorMessage: string | null;
}

export interface RubricResultView {
  rubricItemId: string;
  expected: string;
  points: number;
  awardedPoints: number;
  correctedPoints: number | null;
  verdict: "awarded" | "partial" | "missing";
  evidenceFromAnswer: string;
  explanation: string;
}

export interface EvaluationView {
  rubricResults: RubricResultView[];
  missingElements: string[];
  feedback: string;
  correctAnswer: string;
  simpleExplanation: string;
  example: string;
  correctChoiceIds: string[];
  rationale: string;
  sources: SourceLabel[];
  suggestedFollowUp: string | null;
  confidence: "low" | "medium" | "high" | null;
  provider: string;
  model: string | null;
  isDemo: boolean;
}

export interface AttemptResult {
  attempt: AttemptView;
  evaluation: EvaluationView;
  questionStatus: MasteryStatus;
}

export interface PresentedQuestion {
  roundId: string;
  questionId: string;
  position: number;
  followUpOf: string | null;
  text: string;
  qtype: QuestionType;
  maxPoints: number;
  difficulty: number | null;
  choices: ChoiceView[];
  sources: SourceLabel[];
  topics: TopicRef[];
  origin: "ai" | "manual" | "demo";
  isDemo: boolean;
  state: ItemState;
  draftAnswer: string;
  draftChoiceIds: string[];
  draftSavedAt: number | null;
  hintUsed: boolean;
  hintText: string | null;
  answerRevealed: boolean;
  correction: boolean;
  flagged: boolean;
  revealed: RevealedAnswer | null;
  result: AttemptResult | null;
  pendingAttempt: AttemptView | null;
}

export interface ItemBrief {
  questionId: string;
  position: number;
  followUpOf: string | null;
  state: ItemState;
  independent: boolean | null;
}

export interface PracticeSession {
  round: RoundSummary;
  course: { id: string; code: string; title: string; color: import("./types").ColorKey; sourcePolicy: string };
  policy: "strict" | "exam_only" | "general";
  items: ItemBrief[];
  current: PresentedQuestion | null;
  resumed: boolean;
}

export interface ResumeTarget {
  round: RoundSummary;
  position: number;
  hasDraft: boolean;
}

export interface ManualQuestionInput {
  text: string;
  qtype: QuestionType;
  rubric: { expected: string; points: number; topicId: string | null }[];
  choices: string[];
  correctChoices: number[];
  topicIds: string[];
  rationale: string;
}

export interface RoundInput {
  chapterId: string | null;
  roundType: RoundType;
  title?: string | null;
  config?: RoundConfig | null;
}

export const practiceApi = {
  rounds: (courseId: string, chapterId?: string | null) => call<RoundSummary[]>("round_list", { courseId, chapterId: chapterId ?? null }),
  round: (id: string) => call<RoundSummary>("round_get", { id }),
  createRound: (courseId: string, input: RoundInput) => call<string>("round_create", { courseId, input }),
  createDefaultPlan: (courseId: string, chapterId: string) => call<string[]>("round_create_default_plan", { courseId, chapterId }),
  createReview: (courseId: string, revisionItemIds: string[]) => call<string>("round_create_review", { courseId, revisionItemIds }),
  createMixedWeak: (courseId: string) => call<string>("round_create_mixed_weak", { courseId }),
  updateRound: (id: string, patch: { title?: string; config?: RoundConfig }) => call<RoundSummary>("round_update", { id, patch }),
  archiveRound: (id: string) => call<void>("round_archive", { id }),
  pauseRound: (id: string) => call<void>("round_pause", { id }),
  generate: (roundId: string, requestId: string, count?: number) => call<GenerationOutcome>("question_generate", { roundId, count: count ?? null, requestId }),
  createManual: (roundId: string, input: ManualQuestionInput) => call<string>("question_create_manual", { roundId, input }),
  history: (questionId: string) => call<AttemptView[]>("question_history", { questionId }),
  open: (roundId: string) => call<PracticeSession>("practice_open", { roundId }),
  goto: (roundId: string, questionId: string) => call<PracticeSession>("practice_goto", { roundId, questionId }),
  saveDraft: (roundId: string, questionId: string, answer: string, choiceIds: string[]) =>
    call<number>("practice_save_draft", { roundId, questionId, answer, choiceIds }),
  hint: (roundId: string, questionId: string) => call<PresentedQuestion>("practice_hint", { roundId, questionId }),
  reveal: (roundId: string, questionId: string) => call<PresentedQuestion>("practice_reveal", { roundId, questionId }),
  skip: (roundId: string, questionId: string) => call<PracticeSession>("practice_skip", { roundId, questionId }),
  next: (roundId: string) => call<PracticeSession>("practice_next", { roundId }),
  tryAgain: (roundId: string, questionId: string) => call<PresentedQuestion>("practice_try_again", { roundId, questionId }),
  followUp: (roundId: string, questionId: string) => call<PracticeSession>("practice_follow_up", { roundId, questionId }),
  submit: (roundId: string, questionId: string, input: { answer: string; choiceIds: string[]; iDontKnow: boolean; requestId: string }) =>
    call<PresentedQuestion>("practice_submit", { roundId, questionId, input }),
  retryEvaluation: (roundId: string, questionId: string, attemptId: string) =>
    call<PresentedQuestion>("practice_retry_evaluation", { roundId, questionId, attemptId }),
  cancelEvaluation: (attemptId: string) => call<void>("practice_cancel_evaluation", { attemptId }),
  dispute: (attemptId: string, reason: string, rubricOverrides: { rubricItemId: string; points: number }[]) =>
    call<void>("attempt_dispute", { attemptId, input: { reason, rubricOverrides } }),
  resumeTarget: (courseId: string) => call<ResumeTarget | null>("practice_resume_target", { courseId }),
};

export const practiceKeys = {
  rounds: (courseId: string) => ["rounds", courseId] as const,
  session: (roundId: string) => ["practice-session", roundId] as const,
  resume: (courseId: string) => ["practice-resume", courseId] as const,
};
