import { call, requestId } from "./client";

/** Mirrors `src-tauri/src/services/cheatsheets.rs` DTOs. */
export type CheatCategory = "definition" | "comparison" | "list" | "procedure" | "formula" | "case" | "explanation" | "mnemonic" | "custom";
export const CHEAT_CATEGORIES: CheatCategory[] = ["definition", "comparison", "list", "procedure", "formula", "case", "explanation", "mnemonic", "custom"];
export const CATEGORY_LABELS: Record<CheatCategory, string> = {
  definition: "Definition",
  comparison: "Comparison",
  list: "List",
  procedure: "Procedure",
  formula: "Formula",
  case: "Case",
  explanation: "Explanation",
  mnemonic: "Mnemonic",
  custom: "Note",
};
export type CheatOrigin = "user" | "ai_feedback" | "chat" | "question" | "question_placeholder" | "correct_answer";
export type CheatView = "all" | "chapters" | "weak" | "formulas" | "definitions" | "condensed";

export interface CheatSheet {
  id: string;
  courseId: string;
  courseCode: string;
  courseColor: string;
  chapterId: string | null;
  chapterName: string | null;
  title: string;
  isCourseSheet: boolean;
  entryCount: number;
}

export interface SourceRef {
  documentVersionId: string;
  chunkId: string;
  pageIndex: number;
}

export interface SourceDisplay extends SourceRef {
  documentName: string | null;
  pageLabel: string | null;
  available: boolean;
}

export interface CheatEntry {
  id: string;
  sheetId: string;
  courseId: string;
  chapterId: string | null;
  topicId: string | null;
  topicTitle: string | null;
  topicMastery: string | null;
  category: CheatCategory;
  title: string;
  bodyHtml: string;
  bodyText: string;
  pinned: boolean;
  sortOrder: number;
  sources: SourceDisplay[];
  origin: CheatOrigin;
  originQuestionId: string | null;
  originAttemptId: string | null;
  originMessageId: string | null;
  isDemo: boolean;
  edited: boolean;
  editVersion: number;
  isPlaceholder: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface CheatDraft {
  courseId: string;
  chapterId: string | null;
  topicId: string | null;
  category: CheatCategory;
  title: string;
  bodyHtml: string;
  sources: SourceRef[];
  origin: CheatOrigin;
  originQuestionId: string | null;
  originAttemptId: string | null;
  originMessageId: string | null;
  isDemo: boolean;
  requiresPreview: boolean;
  provider: string | null;
}

export type DraftSource =
  | { kind: "question"; courseId: string; questionId: string; attemptId: string | null; mode: "placeholder" | "with_answer" }
  | { kind: "feedback"; courseId: string; attemptId: string }
  | { kind: "chat"; courseId: string; messageId: string; text: string };

export interface SaveOutcome {
  status: "created" | "duplicate";
  entry: CheatEntry | null;
  existing: CheatEntry | null;
}

export interface EntryQuery {
  courseId: string;
  sheetId?: string | null;
  view?: CheatView;
  chapterIds?: string[];
  search?: string | null;
}

export interface EntryUpdate {
  title: string;
  bodyHtml: string;
  category: CheatCategory;
  topicId: string | null;
  chapterId: string | null;
  sheetId: string | null;
  expectedVersion: number;
}

export interface SuggestInput {
  courseId: string;
  chapterId?: string | null;
  topicId?: string | null;
  material?: string | null;
  entryId?: string | null;
}

export const cheatApi = {
  sheets: (courseId: string | null) => call<CheatSheet[]>("cheat_sheet_list", { courseId }),
  createSheet: (courseId: string, chapterId: string | null, title: string) => call<string>("cheat_sheet_create", { courseId, chapterId, title }),
  renameSheet: (id: string, title: string) => call<void>("cheat_sheet_rename", { id, title }),
  archiveSheet: (id: string) => call<void>("cheat_sheet_archive", { id }),
  entries: (query: EntryQuery) =>
    call<CheatEntry[]>("cheat_entry_list", { query: { view: "all", chapterIds: [], sheetId: null, search: null, ...query } }),
  get: (id: string) => call<CheatEntry>("cheat_entry_get", { id }),
  lookup: (courseId: string, ids: { questionId?: string | null; attemptId?: string | null; messageId?: string | null }) =>
    call<CheatEntry | null>("cheat_entry_lookup", {
      courseId,
      questionId: ids.questionId ?? null,
      attemptId: ids.attemptId ?? null,
      messageId: ids.messageId ?? null,
    }),
  draft: (source: DraftSource) => call<CheatDraft>("cheat_entry_draft", { source }),
  /** Idempotent by request id: pass the same id when retrying the same save. */
  save: (draft: CheatDraft, opts?: { sheetId?: string | null; keepBoth?: boolean; requestId?: string }) =>
    call<SaveOutcome>("cheat_entry_save", {
      input: { requestId: opts?.requestId ?? requestId(), sheetId: opts?.sheetId ?? null, draft, duplicatePolicy: opts?.keepBoth ? "keep_both" : null },
    }),
  merge: (existingId: string, draft: CheatDraft, rid = requestId()) => call<CheatEntry>("cheat_entry_merge", { existingId, requestId: rid, draft }),
  update: (id: string, update: EntryUpdate) => call<CheatEntry>("cheat_entry_update", { id, update }),
  addAnswer: (id: string) => call<CheatEntry>("cheat_entry_add_answer", { id }),
  setPinned: (id: string, pinned: boolean) => call<void>("cheat_entry_set_pinned", { id, pinned }),
  reorder: (sheetId: string, orderedIds: string[]) => call<void>("cheat_entry_reorder", { sheetId, orderedIds }),
  archive: (id: string, archived: boolean) => call<void>("cheat_entry_archive", { id, archived }),
  suggest: (input: SuggestInput, rid = requestId()) =>
    call<CheatDraft>("cheat_entry_suggest", {
      input: { chapterId: null, topicId: null, material: null, entryId: null, ...input },
      requestId: rid,
    }),
  exportMarkdown: (query: EntryQuery, heading: string, grant: string) =>
    call<number>("cheat_export_markdown", { query: { view: "all", chapterIds: [], sheetId: null, search: null, ...query }, heading, grant }),
};

export const cheatKeys = {
  all: ["cheat"] as const,
  sheets: (courseId: string | null) => ["cheat", "sheets", courseId] as const,
  entries: (q: EntryQuery) => ["cheat", "entries", q] as const,
  lookup: (courseId: string, key: string) => ["cheat", "lookup", courseId, key] as const,
};

/** Blank draft for a user-authored entry. */
export function blankDraft(courseId: string, chapterId: string | null = null): CheatDraft {
  return {
    courseId,
    chapterId,
    topicId: null,
    category: "definition",
    title: "",
    bodyHtml: "",
    sources: [],
    origin: "user",
    originQuestionId: null,
    originAttemptId: null,
    originMessageId: null,
    isDemo: false,
    requiresPreview: false,
    provider: null,
  };
}
