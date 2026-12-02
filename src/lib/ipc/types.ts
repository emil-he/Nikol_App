/**
 * IPC DTO types. These mirror the `#[serde(rename_all = "camelCase")]` structs in
 * `src-tauri/src/services/*`. When a Rust DTO changes, update the matching type
 * here (a generated-type or contract test is planned; see docs/TEST_PLAN.md).
 */

export type ColorKey = "ink" | "sky" | "lagoon" | "pine" | "moss" | "ochre" | "clay" | "rose" | "plum" | "slate";
export const COLOR_KEYS: ColorKey[] = ["ink", "sky", "lagoon", "pine", "moss", "ochre", "clay", "rose", "plum", "slate"];

export type MasteryStatus = "not_tested" | "relearn" | "redo" | "mastered_revisit" | "mastered";
export type SourcePolicy = "strict" | "exam_only" | "general";

// ---------------------------------------------------------------- settings
export interface StudyPrefs {
  simpleLanguage: boolean;
  noTables: boolean;
  examplesBeneathDefinitions: boolean;
  extraInstructions: string;
}
export interface SchedulePrefs {
  maxStudyMinutesPerDay: number;
  minBlockMinutes: number;
  maxBlockMinutes: number;
  breakMinutes: number;
  preferredStartMinute: number | null;
  preferredEndMinute: number | null;
  horizonDays: number;
  dateOnlyCutoffMinute: number;
  autoReplan: boolean;
}
export interface TimerPrefs {
  closeToTray: boolean | null;
  checkpointSeconds: number;
  gapThresholdSeconds: number;
}
export interface MasteryPrefs {
  relearnBelow: number;
  passAt: number;
  masteredMinGapHours: number;
}
export interface AppearancePrefs {
  density: "comfortable" | "compact";
  textSize: 15 | 16 | 18;
  reduceMotion: boolean;
  sidebarWidth: number;
  sidebarCollapsed: boolean;
}
export interface CalendarPrefs {
  pollMinutes: number;
}
export interface Preferences {
  study: StudyPrefs;
  schedule: SchedulePrefs;
  timer: TimerPrefs;
  mastery: MasteryPrefs;
  appearance: AppearancePrefs;
  calendar: CalendarPrefs;
}
export type Theme = "system" | "light" | "dark";
export interface Settings {
  profileName: string | null;
  timezone: string;
  theme: Theme;
  weekStart: number;
  landingPage: "overview" | "courses";
  onboardingCompleted: boolean;
  preferences: Preferences;
}
export interface SettingsPatch {
  profileName?: string | null;
  timezone?: string;
  theme?: Theme;
  weekStart?: number;
  landingPage?: "overview" | "courses";
  preferences?: Preferences;
}
export interface BootstrapInfo {
  settings: Settings;
  platform: "macos" | "windows" | "linux";
  appVersion: string;
  schemaVersion: number;
  dataDir: string;
}

// ---------------------------------------------------------------- courses
export interface Semester {
  id: string;
  label: string;
  startDate: string | null;
  endDate: string | null;
  archived: boolean;
}
export interface NextAssessment {
  id: string;
  title: string;
  kind: string;
  dueAt: number;
  dateOnly: boolean;
  dueDate: string | null;
}
export interface CourseSummary {
  id: string;
  code: string;
  title: string;
  color: ColorKey;
  semesterId: string | null;
  semesterLabel: string | null;
  pinned: boolean;
  archived: boolean;
  isExample: boolean;
  chapterCount: number;
  chaptersRead: number;
  confirmedTopics: number;
  assessedTopics: number;
  masteredTopics: number;
  nextAssessment: NextAssessment | null;
  lastOpenedAt: number | null;
  createdAt: number;
}
export interface Course {
  id: string;
  semesterId: string | null;
  code: string;
  title: string;
  professor: string | null;
  color: ColorKey;
  instructions: string;
  targetGrade: string | null;
  studyHourTargetS: number | null;
  examFormat: string | null;
  sourcePolicy: SourcePolicy;
  pinned: boolean;
  isExample: boolean;
  createdAt: number;
  updatedAt: number;
  archivedAt: number | null;
}
export interface CourseInput {
  semesterId: string | null;
  code: string;
  title: string;
  professor?: string | null;
  color?: ColorKey | null;
  instructions?: string | null;
  targetGrade?: string | null;
  studyHourTargetS?: number | null;
  examFormat?: string | null;
  sourcePolicy?: SourcePolicy | null;
}
export interface DeletePreview {
  courseId: string;
  code: string;
  counts: [string, number][];
  sessionsKeptUncategorized: number;
}
export type ReadingState = "unread" | "in_progress" | "read";
export interface Chapter {
  id: string;
  courseId: string;
  name: string;
  sortOrder: number;
  readingState: ReadingState;
  notes: string;
  archived: boolean;
  topicCount: number;
  confirmedTopics: number;
  assessedTopics: number;
  masteredTopics: number;
  statusCounts: StatusCounts;
}
export interface StatusCounts {
  notTested: number;
  relearn: number;
  redo: number;
  masteredRevisit: number;
  mastered: number;
}
export type ConceptType =
  | "definition"
  | "comparison"
  | "framework"
  | "list"
  | "case"
  | "formula"
  | "graph"
  | "procedure"
  | "exception"
  | "application"
  | "other";
export type InventoryStatus = "proposed" | "confirmed" | "rejected";
export interface Topic {
  id: string;
  courseId: string;
  chapterId: string | null;
  title: string;
  conceptType: ConceptType;
  scope: "in_scope" | "out_of_scope" | "unknown";
  difficulty: number | null;
  expectedMinutes: number | null;
  inventoryStatus: InventoryStatus;
  origin: "manual" | "ai" | "demo";
  notes: string;
  sortOrder: number;
  masteryStatus: MasteryStatus;
  masteryAmbiguous: boolean;
  sourceChunkIds: string[];
}
export interface TopicInput {
  chapterId: string | null;
  title: string;
  conceptType?: ConceptType | null;
  scope?: Topic["scope"] | null;
  difficulty?: number | null;
  expectedMinutes?: number | null;
  notes?: string | null;
  inventoryStatus?: InventoryStatus | null;
}

// ---------------------------------------------------------------- availability
export type AvailabilityKind = "study_window" | "sleep" | "commute" | "work" | "class" | "gym" | "break" | "other_busy";
export interface AvailabilityRule {
  id: string;
  kind: AvailabilityKind;
  label: string;
  /** Bit 0 = Monday … bit 6 = Sunday. */
  weekdays: number;
  startMinute: number;
  endMinute: number;
  timezone: string;
  validFrom: string | null;
  validUntil: string | null;
}
export type AvailabilityRuleInput = Omit<AvailabilityRule, "id" | "label"> & { label?: string | null };
export interface AvailabilityException {
  id: string;
  date: string;
  kind: "busy" | "available" | "day_off";
  startMinute: number | null;
  endMinute: number | null;
  label: string;
  timezone: string;
}
export type AvailabilityExceptionInput = Omit<AvailabilityException, "id" | "label"> & { label?: string | null };
