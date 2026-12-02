import { create } from "zustand";

/**
 * Global source viewer. Any feature can open a cited source at its page:
 *   openSource({ versionId, pageIndex, chunkId, label })
 * `SourceViewerHost` is mounted once in the app shell as an inline right pane
 * (not an overlay) so the answer and the cited page can be read side by side.
 * Focus returns to the element that opened it when it closes.
 */
export interface SourceTarget {
  versionId: string;
  pageIndex: number;
  chunkId?: string | null;
  /** Citation label, e.g. "S2". */
  label?: string | null;
  /** Shown in the header while loading. */
  title?: string;
}

interface ViewerStore {
  target: SourceTarget | null;
  returnFocus: HTMLElement | null;
  open: (t: SourceTarget) => void;
  close: () => void;
}

export const useSourceViewer = create<ViewerStore>((set, get) => ({
  target: null,
  returnFocus: null,
  open: (target) => set({ target, returnFocus: (document.activeElement as HTMLElement | null) ?? null }),
  close: () => {
    const el = get().returnFocus;
    set({ target: null, returnFocus: null });
    window.setTimeout(() => el?.isConnected && el.focus(), 0);
  },
}));

export function openSource(t: SourceTarget) {
  useSourceViewer.getState().open(t);
}
