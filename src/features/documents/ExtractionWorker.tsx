import * as React from "react";
import { useQueryClient } from "@tanstack/react-query";
import { create } from "zustand";
import { documentsApi, documentKeys } from "@/lib/ipc/documents";
import { describePdfError, extractPages } from "./pdf";

/** Live extraction progress per document version (ephemeral UI state). */
interface ProgressStore {
  progress: Record<string, { done: number; total: number }>;
  set: (versionId: string, done: number, total: number) => void;
  clear: (versionId: string) => void;
}
export const useExtractionProgress = create<ProgressStore>((set) => ({
  progress: {},
  set: (versionId, done, total) => set((s) => ({ progress: { ...s.progress, [versionId]: { done, total } } })),
  clear: (versionId) =>
    set((s) => {
      const rest = { ...s.progress };
      delete rest[versionId];
      return { progress: rest };
    }),
}));

export const EXTRACTION_KICK = "studyspace:extraction-kick";

/** Ask the worker to look for queued work now (e.g. right after an import). */
export function kickExtraction() {
  window.dispatchEvent(new Event(EXTRACTION_KICK));
}

let running = false;

/**
 * Renderer-side PDF extraction queue (ADR-0008). Mounted once at app level.
 * Picks up queued/interrupted PDFs (also after a restart), extracts text with
 * PDF.js and hands pages to the backend, which chunks and indexes them.
 */
export function ExtractionWorker() {
  const qc = useQueryClient();
  const run = React.useCallback(async () => {
    if (running) return;
    running = true;
    try {
      for (;;) {
        const pending = await documentsApi.pending().catch(() => []);
        const next = pending[0];
        if (!next) break;
        const ok = await documentsApi.beginExtraction(next.versionId).catch(() => false);
        if (!ok) continue;
        qc.invalidateQueries({ queryKey: documentKeys.all });
        try {
          const bytes = await documentsApi.readBytes(next.versionId);
          const { pages, pageCount } = await extractPages(bytes, (done, total) => useExtractionProgress.getState().set(next.versionId, done, total));
          await documentsApi.ingestPages(next.versionId, pages, pageCount);
        } catch (e) {
          // Cancelled imports are rejected by the backend; anything else is a visible failure.
          await documentsApi.markFailed(next.versionId, describePdfError(e)).catch(() => {});
        } finally {
          useExtractionProgress.getState().clear(next.versionId);
          qc.invalidateQueries({ queryKey: documentKeys.all });
          qc.invalidateQueries({ queryKey: ["topics"] });
        }
      }
    } finally {
      running = false;
    }
  }, [qc]);

  React.useEffect(() => {
    run();
    const onKick = () => run();
    window.addEventListener(EXTRACTION_KICK, onKick);
    const t = window.setInterval(run, 15_000);
    return () => {
      window.removeEventListener(EXTRACTION_KICK, onKick);
      window.clearInterval(t);
    };
  }, [run]);
  return null;
}
