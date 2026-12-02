import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, FileText, FileX, ScanText, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip } from "@/components/ui/overlay";
import { Badge } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { documentsApi } from "@/lib/ipc/documents";
import { isIpcError } from "@/lib/ipc/client";
import { useSourceViewer } from "./sourceViewer";
import { openPdf, type PdfDocument } from "./pdf";

function isPdf(bytes: ArrayBuffer) {
  const head = new Uint8Array(bytes.slice(0, 1024));
  const s = String.fromCharCode(...head);
  return s.includes("%PDF-");
}

function PdfPage({ doc, pageIndex, width }: { doc: PdfDocument; pageIndex: number; width: number }) {
  const canvasRef = React.useRef<HTMLCanvasElement>(null);
  const [error, setError] = React.useState<string | null>(null);
  React.useEffect(() => {
    let cancelled = false;
    let task: { cancel: () => void } | null = null;
    (async () => {
      try {
        setError(null);
        const page = await doc.getPage(pageIndex + 1);
        if (cancelled) return;
        const base = page.getViewport({ scale: 1 });
        const dpr = window.devicePixelRatio || 1;
        const viewport = page.getViewport({ scale: (width / base.width) * dpr });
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
  }, [doc, pageIndex, width]);
  return (
    <div className="flex justify-center">
      {error ? <p className="p-6 text-callout text-fg-secondary">{error}</p> : <canvas ref={canvasRef} className="rounded-sm border border-line-subtle bg-white shadow-1" aria-label={`Page ${pageIndex + 1}`} />}
    </div>
  );
}

/** Global right-side source viewer (no scrim), opened via `openSource()`. */
export function SourceViewerHost() {
  const target = useSourceViewer((s) => s.target);
  const close = useSourceViewer((s) => s.close);
  const [page, setPage] = React.useState(0);
  const [showText, setShowText] = React.useState(false);
  const [doc, setDoc] = React.useState<PdfDocument | null>(null);
  const [pdfError, setPdfError] = React.useState<string | null>(null);
  const panelRef = React.useRef<HTMLElement>(null);
  const width = 512;

  React.useEffect(() => {
    if (target) {
      setPage(target.pageIndex);
      setShowText(false);
    }
  }, [target]);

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
  const text = useQuery({
    queryKey: ["document-text", target?.versionId],
    queryFn: () => documentsApi.text(target!.versionId),
    enabled: !!target,
  });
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

  React.useEffect(() => {
    if (!target) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("keydown", onKey);
    panelRef.current?.focus();
    return () => window.removeEventListener("keydown", onKey);
  }, [target, close]);

  if (!target) return null;
  const pageCount = doc?.numPages ?? null;
  const pageText = text.data?.find((p) => p.pageIndex === page);
  // Printed label for the current page when known (never invented).
  const currentLabel = pageText?.pageLabel || (page === target.pageIndex ? meta.data?.pageLabel : null) || null;
  const unavailable = (bytes.isError && isIpcError(bytes.error) && bytes.error.code === "not_found") || meta.data?.available === false;

  return (
    <aside
      ref={panelRef}
      tabIndex={-1}
      aria-label="Source viewer"
      className="fixed bottom-0 right-0 top-[var(--toolbar-height)] z-30 flex w-[560px] max-w-[calc(100vw-120px)] flex-col border-l border-line bg-surface shadow-3 animate-pop focus:outline-none"
    >
      <div className="flex h-12 shrink-0 items-center gap-2 border-b border-line-subtle px-4">
        <FileText className="size-4 shrink-0 text-fg-secondary" aria-hidden />
        <h2 className="min-w-0 flex-1 truncate text-title-3 text-fg">{meta.data?.documentName ?? target.title ?? "Source"}</h2>
        {meta.data?.superseded && <Badge>Older version {meta.data.versionNo}</Badge>}
        <Button variant="ghost" size="icon-sm" onClick={close} aria-label="Close source viewer">
          <X />
        </Button>
      </div>
      {unavailable ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 p-8 text-center">
          <FileX className="size-6 text-fg-tertiary" aria-hidden />
          <p className="text-title-3 text-fg">Source unavailable</p>
          <p className="max-w-80 text-callout text-fg-secondary">This document was permanently deleted. The reference is kept so your history stays accurate.</p>
        </div>
      ) : (
        <>
          <div className="flex h-10 shrink-0 items-center gap-2 border-b border-line-subtle px-3">
            {pdf && (
              <>
                <Button variant="ghost" size="icon-sm" aria-label="Previous page" disabled={page <= 0} onClick={() => setPage((p) => Math.max(0, p - 1))}>
                  <ChevronLeft />
                </Button>
                <span className="text-caption tabular-nums text-fg-secondary" aria-live="polite">
                  {currentLabel ? `p. ${currentLabel}` : `Page ${page + 1}`}
                  {pageCount ? ` · ${page + 1} of ${pageCount}` : ""}
                </span>
                <Button variant="ghost" size="icon-sm" aria-label="Next page" disabled={pageCount !== null && page >= pageCount - 1} onClick={() => setPage((p) => p + 1)}>
                  <ChevronRight />
                </Button>
              </>
            )}
            <div className="ml-auto">
              {pdf && (
                <Tooltip content="Show the text StudySpace extracted from this page">
                  <Button variant={showText ? "secondary" : "ghost"} size="sm" icon={<ScanText />} aria-pressed={showText} onClick={() => setShowText((s) => !s)}>
                    Extracted text
                  </Button>
                </Tooltip>
              )}
            </div>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto bg-inset p-6">
            {bytes.isLoading && <p className="text-callout text-fg-secondary">Loading…</p>}
            {pdfError && <p className="text-callout text-danger-fg">{pdfError}</p>}
            {pdf && doc && !showText && <PdfPage doc={doc} pageIndex={page} width={width} />}
            {(!pdf || showText) && bytes.data && (
              <div className="mx-auto max-w-[68ch] rounded-md border border-line-subtle bg-surface p-5">
                {(pdf ? (pageText ? [pageText] : []) : text.data ?? []).map((p) => (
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
