import { call } from "./client";

/** Mirrors `src-tauri/src/services/documents.rs`. */
export type DocumentCategory = "exam_slides" | "lecture_slides" | "textbook" | "notes" | "rubric" | "past_exam" | "other";
export type ExtractionStatus = "queued" | "extracting" | "indexing" | "ready" | "partial" | "failed" | "cancelled";

export const CATEGORY_LABELS: Record<DocumentCategory, string> = {
  exam_slides: "Exam slides",
  lecture_slides: "Lecture slides",
  textbook: "Textbook",
  notes: "Notes",
  rubric: "Rubric",
  past_exam: "Past exam",
  other: "Other",
};

export interface VersionInfo {
  id: string;
  documentId: string;
  versionNo: number;
  originalFilename: string;
  mediaType: string;
  sizeBytes: number;
  pageCount: number | null;
  extractionStatus: ExtractionStatus;
  extractionError: string | null;
  scanSuspected: boolean;
  lowTextPages: number;
  garbledPages: number;
  manualText: boolean;
  chunkCount: number;
  importedAt: number;
  purged: boolean;
}

export interface DocumentSummary {
  id: string;
  courseId: string;
  displayName: string;
  category: DocumentCategory;
  examinable: boolean;
  retrievalEnabled: boolean;
  chapterIds: string[];
  activeVersion: VersionInfo | null;
  latestVersion: VersionInfo | null;
  versionCount: number;
  deleted: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface ImportOptions {
  category?: DocumentCategory | null;
  examinable?: boolean | null;
  chapterId?: string | null;
  replacesDocumentId?: string | null;
}

export interface ImportOutcome {
  outcome: "imported" | "new_version" | "duplicate";
  documentId: string;
  versionId: string;
  displayName: string;
  needsRendererExtraction: boolean;
}

export interface DocumentPatch {
  displayName?: string;
  category?: DocumentCategory;
  examinable?: boolean;
  retrievalEnabled?: boolean;
  chapterIds?: string[];
}

export interface PendingExtraction {
  versionId: string;
  documentId: string;
  mediaType: string;
  displayName: string;
}

export interface PageText {
  pageIndex: number;
  label: string;
  text: string;
}

export interface IngestResult {
  status: ExtractionStatus;
  chunks: number;
  pages: number;
  lowTextPages: number;
  garbledPages: number;
  scanSuspected: boolean;
}

export interface PageChunkText {
  pageIndex: number;
  pageLabel: string;
  text: string;
  quality: "ok" | "low_text" | "garbled";
}

export interface Evidence {
  label: string;
  chunkId: string;
  documentVersionId: string;
  documentId: string;
  documentName: string;
  pageIndex: number;
  pageLabel: string;
  examinable: boolean;
  text: string;
}

export interface SearchHit {
  evidence: Evidence;
  rank: number;
}

export interface SourceResolution {
  chunkId: string;
  documentId: string | null;
  documentVersionId: string | null;
  documentName: string | null;
  pageIndex: number | null;
  pageLabel: string | null;
  versionNo: number | null;
  available: boolean;
  superseded: boolean;
  /** The cited passage text (truncated), when available. */
  excerpt: string | null;
}

export const documentsApi = {
  list: (courseId: string, chapterId?: string | null, includeDeleted = false) =>
    call<DocumentSummary[]>("document_list", { courseId, chapterId: chapterId ?? null, includeDeleted }),
  versions: (documentId: string) => call<VersionInfo[]>("document_versions", { documentId }),
  /** `grant` comes from `filesApi.pickOpen(…)` or the `files://dropped` event — never a path. */
  importFile: (courseId: string, grant: string, options?: ImportOptions) => call<ImportOutcome>("document_import", { courseId, grant, options: options ?? null }),
  update: (id: string, patch: DocumentPatch) => call<void>("document_update", { id, patch }),
  setDeleted: (id: string, deleted: boolean) => call<void>("document_set_deleted", { id, deleted }),
  purge: (id: string) => call<void>("document_purge", { id }),
  pending: () => call<PendingExtraction[]>("document_pending"),
  beginExtraction: (versionId: string) => call<boolean>("document_begin_extraction", { versionId }),
  readBytes: (versionId: string) => call<ArrayBuffer>("document_read_bytes", { versionId }),
  ingestPages: (versionId: string, pages: PageText[], pageCount: number) => call<IngestResult>("document_ingest_pages", { versionId, pages, pageCount }),
  ingestManualText: (versionId: string, pageIndex: number | null, text: string) =>
    call<IngestResult>("document_ingest_manual_text", { versionId, pageIndex, text }),
  markFailed: (versionId: string, message: string) => call<void>("document_mark_failed", { versionId, message }),
  cancel: (versionId: string) => call<void>("document_cancel", { versionId }),
  retry: (versionId: string) => call<void>("document_retry", { versionId }),
  text: (versionId: string) => call<PageChunkText[]>("document_text", { versionId }),
  search: (courseId: string, query: string, limit = 10) => call<SearchHit[]>("document_search", { courseId, query, limit }),
  resolveSources: (chunkIds: string[]) => call<SourceResolution[]>("source_resolve", { chunkIds }),
};

export const documentKeys = {
  list: (courseId: string) => ["documents", courseId] as const,
  all: ["documents"] as const,
  text: (versionId: string) => ["document-text", versionId] as const,
};

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}
