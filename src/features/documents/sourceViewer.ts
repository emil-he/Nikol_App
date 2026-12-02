import { create } from "zustand";

/**
 * Global source viewer. Any feature can open a cited source at its page:
 *   openSource({ versionId, pageIndex, chunkId })
 * The viewer (`SourceViewerHost`, mounted once at app level) renders PDF pages
 * with PDF.js or shows extracted text for text documents.
 */
export interface SourceTarget {
  versionId: string;
  pageIndex: number;
  chunkId?: string | null;
  /** Shown in the header while loading. */
  title?: string;
}

interface ViewerStore {
  target: SourceTarget | null;
  open: (t: SourceTarget) => void;
  close: () => void;
}

export const useSourceViewer = create<ViewerStore>((set) => ({
  target: null,
  open: (target) => set({ target }),
  close: () => set({ target: null }),
}));

export function openSource(t: SourceTarget) {
  useSourceViewer.getState().open(t);
}
