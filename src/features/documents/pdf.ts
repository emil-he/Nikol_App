/**
 * PDF.js integration (ADR-0008): text extraction for indexing and page
 * rendering for the source viewer. Uses the polyfilled *legacy* build because
 * the macOS 12 WebKit baseline lacks newer APIs (e.g. Promise.withResolvers).
 * Loaded lazily so it never weighs on app start-up (v6 does not use eval).
 */
import type { PageText } from "@/lib/ipc/documents";

type PdfLib = typeof import("pdfjs-dist/legacy/build/pdf.mjs");
export type PdfDocument = Awaited<ReturnType<PdfLib["getDocument"]>["promise"]>;

let lib: Promise<PdfLib> | null = null;

export function pdfjs(): Promise<PdfLib> {
  if (!lib) {
    lib = (async () => {
      const m = await import("pdfjs-dist/legacy/build/pdf.mjs");
      const worker = (await import("pdfjs-dist/legacy/build/pdf.worker.min.mjs?url")).default;
      m.GlobalWorkerOptions.workerSrc = worker;
      return m;
    })();
  }
  return lib;
}

export async function openPdf(bytes: ArrayBuffer): Promise<PdfDocument> {
  const m = await pdfjs();
  return m.getDocument({
    data: new Uint8Array(bytes),
    wasmUrl: "/pdfjs/wasm/",
    standardFontDataUrl: "/pdfjs/standard_fonts/",
    useSystemFonts: true,
  }).promise;
}

interface TextItemLike {
  str: string;
  hasEOL?: boolean;
  transform?: number[];
  height?: number;
}

/** Rebuild readable text from positioned items, inserting paragraph breaks on large vertical gaps. */
export function itemsToText(items: TextItemLike[]): string {
  let out = "";
  let lastY: number | null = null;
  let lastH = 0;
  for (const it of items) {
    if (typeof it.str !== "string") continue;
    const y = it.transform?.[5] ?? null;
    const h = it.height ?? lastH;
    if (lastY !== null && y !== null && out.length > 0) {
      const gap = Math.abs(lastY - y);
      if (gap > Math.max(h, lastH) * 1.8) out = out.trimEnd() + "\n\n";
      else if (gap > Math.max(h, lastH) * 0.5 && !out.endsWith("\n")) out += "\n";
    }
    out += it.str;
    if (it.hasEOL) out += "\n";
    if (y !== null) lastY = y;
    if (h) lastH = h;
  }
  return out.replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
}

/** Extract per-page text and printed page labels. Labels are only taken from the PDF; if absent, the physical number is used. */
export async function extractPages(bytes: ArrayBuffer, onProgress?: (done: number, total: number) => void, signal?: { cancelled: boolean }) {
  const doc = await openPdf(bytes);
  try {
    const total = doc.numPages;
    let labels: string[] | null = null;
    try {
      labels = await doc.getPageLabels();
    } catch {
      labels = null;
    }
    const pages: PageText[] = [];
    for (let i = 1; i <= total; i++) {
      if (signal?.cancelled) throw new Error("cancelled");
      const page = await doc.getPage(i);
      const content = await page.getTextContent();
      pages.push({ pageIndex: i - 1, label: (labels?.[i - 1] ?? String(i)).slice(0, 32), text: itemsToText(content.items as TextItemLike[]) });
      page.cleanup();
      onProgress?.(i, total);
    }
    return { pages, pageCount: total };
  } finally {
    await doc.loadingTask.destroy();
  }
}

export function describePdfError(e: unknown): string {
  const name = (e as { name?: string } | null)?.name ?? "";
  if (name === "PasswordException") return "This PDF is password-protected. Remove the password (e.g. print to PDF) and import it again.";
  if (name === "InvalidPDFException") return "This file is damaged or not a valid PDF.";
  return e instanceof Error ? e.message : "The PDF could not be read.";
}
