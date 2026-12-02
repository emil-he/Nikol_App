import { call } from "./client";
import type {
  BootstrapInfo,
  Chapter,
  Course,
  CourseInput,
  CourseSummary,
  DeletePreview,
  ReadingState,
  Semester,
  Settings,
  SettingsPatch,
  Topic,
  TopicInput,
  InventoryStatus,
  AvailabilityRule,
  AvailabilityRuleInput,
  AvailabilityException,
  AvailabilityExceptionInput,
} from "./types";

/** Typed wrappers for backend commands, grouped by feature. */
export const api = {
  core: {
    bootstrap: (clientTimezone: string) => call<BootstrapInfo>("app_bootstrap", { clientTimezone }),
    settings: () => call<Settings>("settings_get"),
    updateSettings: (patch: SettingsPatch) => call<Settings>("settings_update", { patch }),
    completeOnboarding: () => call<Settings>("onboarding_complete"),
  },
  semesters: {
    list: () => call<Semester[]>("semester_list"),
    create: (label: string, startDate: string | null, endDate: string | null) =>
      call<Semester>("semester_create", { label, startDate, endDate }),
  },
  courses: {
    list: (includeArchived: boolean) => call<CourseSummary[]>("course_list", { includeArchived }),
    get: (id: string) => call<Course>("course_get", { id }),
    create: (input: CourseInput) => call<Course>("course_create", { input }),
    update: (id: string, input: CourseInput) => call<Course>("course_update", { id, input }),
    setPinned: (id: string, pinned: boolean) => call<Course>("course_set_pinned", { id, pinned }),
    touch: (id: string) => call<void>("course_touch", { id }),
    setArchived: (id: string, archived: boolean) => call<Course>("course_set_archived", { id, archived }),
    deletePreview: (id: string) => call<DeletePreview>("course_delete_preview", { id }),
    deletePermanently: (id: string, confirmCode: string) => call<void>("course_delete_permanently", { id, confirmCode }),
  },
  chapters: {
    list: (courseId: string, includeArchived = false) => call<Chapter[]>("chapter_list", { courseId, includeArchived }),
    create: (courseId: string, name: string) => call<string>("chapter_create", { courseId, name }),
    update: (id: string, patch: { name?: string; readingState?: ReadingState; notes?: string }) =>
      call<void>("chapter_update", { id, patch }),
    reorder: (courseId: string, orderedIds: string[]) => call<void>("chapter_reorder", { courseId, orderedIds }),
    setArchived: (id: string, archived: boolean) => call<void>("chapter_set_archived", { id, archived }),
  },
  topics: {
    list: (courseId: string, chapterId?: string | null) => call<Topic[]>("topic_list", { courseId, chapterId: chapterId ?? null }),
    create: (courseId: string, input: TopicInput) => call<string>("topic_create", { courseId, input }),
    update: (id: string, input: TopicInput) => call<void>("topic_update", { id, input }),
    setStatus: (courseId: string, ids: string[], status: InventoryStatus) => call<void>("topic_set_status", { courseId, ids, status }),
    archive: (id: string) => call<void>("topic_archive", { id }),
  },
  availability: {
    list: () => call<AvailabilityRule[]>("availability_list"),
    create: (input: AvailabilityRuleInput) => call<string>("availability_create", { input }),
    update: (id: string, input: AvailabilityRuleInput) => call<void>("availability_update", { id, input }),
    remove: (id: string) => call<void>("availability_delete", { id }),
    exceptions: (fromDate: string) => call<AvailabilityException[]>("availability_exception_list", { fromDate }),
    createException: (input: AvailabilityExceptionInput) => call<string>("availability_exception_create", { input }),
    removeException: (id: string) => call<void>("availability_exception_delete", { id }),
  },
};
