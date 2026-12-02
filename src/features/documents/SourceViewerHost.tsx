import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, FileText, FileX, Minus, Plus, Quote, ScanText, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip } from "@/components/ui/overlay";
import { Badge } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { documentsApi } from "@/lib/ipc/documents";
import { isIpcError } from "@/lib/ipc/client";
import { useSourceViewer } from "./sourceViewer";
import { openPdf, type PdfDocument } from "./pdf";
import { useApp } from "@/app/appStore";

const WIDTH_KEY = "studyspace.viewerWidth";
const MIN_W = 420;
const MAX_W = 720;
const ZOOMS = [0.5, 0.67, 0.8, 1, 1.25, 1.5, 2, 3];

function readWidth(): number {
  try {
    const n = Number(window.localStorage.getItem(WIDTH_KEY));
    return n >= MIN_W && n <= MAX_W ? n : 520;
  } catch {
    return 520;
  }
}

function isPdf(bytes: ArrayBuffer) {
  const head = new Uint8Array(bytes.slice(0, 1024));
  return String.fromCharCode(...head).includes("%PDF-");
}

/** Device-pixel-ratio that re-renders when the window moves between Retina and 1x displays. */
function useDpr(): number {
  const [dpr, setDpr] = React.useState(() => window.devicePixelRatio || 1);
  React.useEffect(() => {
    const mq = window.matchMedia(`(resolution: ${dpr}dppx)`);
    const onChange = () => setDpr(window.devicePixelRatio || 1);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [dpr]);
  return dpr;
}

function PdfPage({ doc, pageIndex, cssWidth, zoom }: { doc: PdfDocument; pageIndex: number; cssWidth: number; zoom: "fit" | number }) {
  const canvasRef = React.useRef<HTMLCanvasElement>(null);
  const [error, setError] = React.useState<string | null>(null);
  const dpr = useDpr();
  React.useEffect(() => {
    let cancelled = false;
    let task: { cancel: () => void } | null = null;
    (async () => {
      try {
        setError(null);
        const page = await doc.getPage(pageIndex + 1);
        if (cancelled) return;
        const base = page.getViewport({ scale: 1 });
        // "Fit width" fills the pane; numeric zoom is relative to actual size (96/72 CSS px per point).
        const cssScale = zoom === "fit" ? Math.max(0.2, cssWidth / base.width) : zoom * (96 / 72);
        const viewport = page.getViewport({ scale: cssScale * dpr });
        const canvas = canvasRef.current!;
        canvas.width = Math.floor(viewport.width);
        canvas.height = Math.floor(viewport.height);
        canvas.style.width = `${Math.floor(viewport.width / dpr)}px`;
        canvas.style.height = `${Math.floor(viewport.height / dpr)}px`;
        const t = page.render({ canvas, viewport });
        task = t;
        await t.promise;
      } catch (e) {
        if (!cancelled && (e as { name?: string })?.name !== "RenderingCancelledException") setError("This page could not be rendered.");
      }
    })();
    return () => {
      cancelled = true;
      task?.cancel();
    };
  }, [doc, pageIndex, cssWidth, zoom, dpr]);
  return (
    <div className="flex min-w-fit justify-center">
      {/* The page stays white in dark mode (never inverted), framed by the inset surround. */}
      {error ? <p className="p-6 text-callout text-fg-secondary">{error}</p> : <canvas ref={canvasRef} className="rounded-xs border border-line-subtle bg-white shadow-1" aria-label={`Page ${pageIndex + 1}`} />}
    </div>
  );
}

/**
 * Global source viewer: an inline right pane next to the main content (design
 * review #2), so the answer and its cited page are readable side by side.
 * Resizable (420–720px, remembered), zoomable, shows the cited passage.
 */
export function SourceViewerHost() {
  const target = useSourceViewer((s) => s.target);
  const close = useSourceViewer((s) => s.close);
  const [width, setWidth] = React.useState(readWidth);
  const [page, setPage] = React.useState(0);
  const [showText, setShowText] = React.useState(false);
  const [zoom, setZoom] = React.useState<"fit" | number>("fit");
  const [doc, setDoc] = React.useState<PdfDocument | null>(null);
  const [pdfError, setPdfError] = React.useState<string | null>(null);
  const panelRef = React.useRef<HTMLElement>(null);
  const dragging = React.useRef(false);

  React.useEffect(() => {
    if (target) {
      setPage(target.pageIndex);
      setShowText(false);
      panelRef.current?.focus();
    }
  }, [target]);

  // Keep the reading column usable: if the window is narrow, collapse the sidebar
  // while the viewer is open and restore it on close (only if we collapsed it).
  const autoCollapsed = React.useRef(false);
  const open = !!target;
  React.useEffect(() => {
    if (open) {
      const sidebar = useApp.getState().settings?.preferences.appearance.sidebarWidth ?? 232;
      if (!useApp.getState().focusMode && window.innerWidth - sidebar - width < 600) {
        useApp.getState().setFocusMode(true);
        autoCollapsed.current = true;
      }
    } else if (autoCollapsed.current) {
      useApp.getState().setFocusMode(false);
      autoCollapsed.current = false;
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only on open/close
  }, [open]);

  const meta = useQuery({
    queryKey: ["source-meta", target?.chunkId],
    queryFn: () => documentsApi.resolveSources([target!.chunkId!]).then((r) => r[0] ?? null),
    enabled: !!target?.chunkId,
  });
  const bytes = useQuery({
    queryKey: ["source-bytes", target?.versionId],
    queryFn: () => documentsApi.readBytes(target!.versionId),
    enabled: !!target,
    staleTime: Infinity,
    gcTime: 60_000,
    retry: false,
  });
  const text = useQuery({ queryKey: ["document-text", target?.versionId], queryFn: () => documentsApi.text(target!.versionId), enabled: !!target });
  const pdf = bytes.data ? isPdf(bytes.data) : false;

  React.useEffect(() => {
    let destroyed = false;
    let opened: PdfDocument | null = null;
    setDoc(null);
    setPdfError(null);
    if (bytes.data && pdf) {
      openPdf(bytes.data.slice(0))
        .then((d) => {
          if (destroyed) return void d.loadingTask.destroy();
          opened = d;
          setDoc(d);
        })
        .catch(() => setPdfError("This PDF could not be opened."));
    }
    return () => {
      destroyed = true;
      opened?.loadingTask.destroy();
    };
  }, [bytes.data, pdf]);

  const zoomBy = React.useCallback((dir: 1 | -1) => {
    setZoom((z) => {
      const cur = z === "fit" ? 1 : z;
      const idx = ZOOMS.findIndex((v) => v >= cur - 1e-6);
      const next = ZOOMS[Math.max(0, Math.min(ZOOMS.length - 1, (idx < 0 ? 3 : idx) + dir))]!;
      return next;
    });
  }, []);

  const onKeyDown = (e: React.KeyboardEvent) => {
    const mod = document.documentElement.dataset.platform === "macos" ? e.metaKey : e.ctrlKey;
    if (e.key === "Escape") {
      e.stopPropagation();
      close();
    } else if (mod && (e.key === "=" || e.key === "+")) {
      e.preventDefault();
      zoomBy(1);
    } else if (mod && e.key === "-") {
      e.preventDefault();
      zoomBy(-1);
    } else if (mod && e.key === "0") {
      e.preventDefault();
      setZoom("fit");
    } else if (!mod && pdf && (e.key === "ArrowRight" || e.key === "PageDown")) {
      setPage((p) => Math.min((doc?.numPages ?? p + 1) - 1, p + 1));
    } else if (!mod && pdf && (e.key === "ArrowLeft" || e.key === "PageUp")) {
      setPage((p) => Math.max(0, p - 1));
    }
  };

  if (!target) return null;
  const pageCount = doc?.numPages ?? null;
  const pageText = text.data?.find((p) => p.pageIndex === page);
  // Printed label for the current page when known (never invented).
  const currentLabel = pageText?.pageLabel || (page === target.pageIndex ? meta.data?.pageLabel : null) || null;
  const unavailable = (bytes.isError && isIpcError(bytes.error) && bytes.error.code === "not_found") || meta.data?.available === false;
  const excerpt = meta.data?.excerpt;
  const contentWidth = width - 48;

  return (
    <aside
      ref={panelRef}
      tabIndex={-1}
      onKeyDown={onKeyDown}
      aria-label="Source viewer"
      className="relative flex h-full shrink-0 flex-col border-l border-line bg-surface focus:outline-none"
      style={{ width }}
    >
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize source viewer"
        aria-valuemin={MIN_W}
        aria-valuemax={MAX_W}
        aria-valuenow={width}
        tabIndex={0}
        onKeyDown={(e) => {
          const step = e.key === "ArrowLeft" ? 16 : e.key === "ArrowRight" ? -16 : 0;
          if (step) {
            const w = Math.max(MIN_W, Math.min(MAX_W, width + step));
            setWidth(w);
            try {
              window.localStorage.setItem(WIDTH_KEY, String(w));
            } catch {
              /* preference only */
            }
          }
        }}
        onPointerDown={(e) => {
          dragging.current = true;
          (e.target as HTMLElement).setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (!dragging.current) return;
          const rect = panelRef.current!.getBoundingClientRect();
          setWidth(Math.max(MIN_W, Math.min(MAX_W, Math.round(rect.right - e.clientX))));
        }}
        onPointerUp={() => {
          dragging.current = false;
          try {
            window.localStorage.setItem(WIDTH_KEY, String(width));
          } catch {
            /* preference only */
          }
        }}
        className="absolute -left-[3px] top-0 z-10 h-full w-1.5 cursor-col-resize focus-visible:bg-focus focus-visible:outline-none"
      />
      <div className="flex h-12 shrink-0 items-center gap-2 border-b border-line-subtle px-4">
        <FileText className="size-4 shrink-0 text-fg-secondary" aria-hidden />
        <h2 className="min-w-0 flex-1 truncate text-title-3 text-fg">{meta.data?.documentName ?? target.title ?? "Source"}</h2>
        {meta.data?.superseded && <Badge>Older version {meta.data.versionNo}</Badge>}
        <Tooltip content="Close (Esc)">
          <Button variant="ghost" size="icon-sm" onClick={close} aria-label="Close source viewer">
            <X />
          </Button>
        </Tooltip>
      </div>
      {unavailable ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 p-8 text-center">
          <FileX className="size-6 text-fg-tertiary" aria-hidden />
          <p className="text-title-3 text-fg">Source unavailable</p>
          <p className="max-w-80 text-callout text-fg-secondary">This document was permanently deleted. The reference is kept so your history stays accurate.</p>
        </div>
      ) : (
        <>
          {excerpt && (
            <div className="max-h-40 shrink-0 overflow-y-auto border-b border-line-subtle bg-accent-soft/50 px-4 py-3">
              <p className="mb-1 flex items-center gap-1.5 text-caption text-fg-secondary">
                <Quote className="size-3" aria-hidden /> Cited passage{target.label ? ` · ${target.label}` : ""}
                {page !== target.pageIndex && (
                  <button type="button" className="ml-auto text-accent-text hover:underline [cursor:pointer]" onClick={() => setPage(target.pageIndex)}>
                    Back to cited page
                  </button>
                )}
              </p>
              <p className="whitespace-pre-wrap font-serif text-callout leading-relaxed text-fg-secondary">{excerpt}</p>
              <p className="mt-1 text-caption font-normal text-fg-tertiary">Compare it with the page below. Highlighting on the page itself isn't available yet.</p>
            </div>
          )}
          <div className="flex h-10 shrink-0 items-center gap-1 border-b border-line-subtle px-2">
            {pdf && (
              <>
                <Button variant="ghost" size="icon-sm" aria-label="Previous page" disabled={page <= 0} onClick={() => setPage((p) => Math.max(0, p - 1))}>
                  <ChevronLeft />
                </Button>
                <span className="min-w-24 text-center text-caption tabular-nums text-fg-secondary" aria-live="polite">
                  {currentLabel ? `Page ${currentLabel}` : `Page ${page + 1}`}
                  {pageCount ? ` (${page + 1} of ${pageCount})` : ""}
                </span>
                <Button variant="ghost" size="icon-sm" aria-label="Next page" disabled={pageCount !== null && page >= pageCount - 1} onClick={() => setPage((p) => p + 1)}>
                  <ChevronRight />
                </Button>
                <span className="mx-1 h-4 w-px bg-line" aria-hidden />
                <Button variant="ghost" size="icon-sm" aria-label="Zoom out" onClick={() => zoomBy(-1)}>
                  <Minus />
                </Button>
                <Button variant={zoom === "fit" ? "secondary" : "ghost"} size="sm" onClick={() => setZoom(zoom === "fit" ? 1 : "fit")} aria-label={zoom === "fit" ? "Fit width (click for actual size)" : "Actual zoom (click to fit width)"}>
                  <span className="tabular-nums">{zoom === "fit" ? "Fit" : `${Math.round(zoom * 100)}%`}</span>
                </Button>
                <Button variant="ghost" size="icon-sm" aria-label="Zoom in" onClick={() => zoomBy(1)}>
                  <Plus />
                </Button>
              </>
            )}
            <div className="ml-auto">
              {pdf && (
                <Tooltip content="Show the text StudySpace extracted from this page">
                  <Button variant={showText ? "secondary" : "ghost"} size="sm" icon={<ScanText />} aria-pressed={showText} onClick={() => setShowText((s) => !s)}>
                    Text
                  </Button>
                </Tooltip>
              )}
            </div>
          </div>
          <div className="min-h-0 flex-1 overflow-auto bg-inset p-6">
            {bytes.isLoading && <p className="text-callout text-fg-secondary">Loading…</p>}
            {pdfError && <p className="text-callout text-danger-fg">{pdfError}</p>}
            {pdf && doc && !showText && <PdfPage doc={doc} pageIndex={page} cssWidth={contentWidth} zoom={zoom} />}
            {(!pdf || showText) && bytes.data && (
              <div className="mx-auto max-w-[68ch] rounded-md border border-line-subtle bg-surface p-5">
                {(pdf ? (pageText ? [pageText] : []) : (text.data ?? [])).map((p) => (
                  <div key={p.pageIndex} className={cn("prose-reading whitespace-pre-wrap", p.quality !== "ok" && "text-fg-secondary")}>
                    {p.quality === "garbled" && <p className="mb-2 font-sans text-caption text-warning-fg">This page's text looks garbled; it isn't used for answers.</p>}
                    {p.text}
                  </div>
                ))}
                {pdf && !pageText && <p className="text-callout text-fg-secondary">No text was extracted from this page (it may be an image or a scan).</p>}
              </div>
            )}
          </div>
        </>
      )}
    </aside>
  );
}
