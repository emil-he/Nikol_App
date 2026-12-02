import { FileText, FileX } from "lucide-react";
import { cn } from "@/lib/cn";
import { openSource } from "./sourceViewer";

/**
 * Clickable source reference (DESIGN_SYSTEM §6.11): opens the source viewer at
 * the cited page. Unresolvable sources stay visible as "Source unavailable".
 * Reused by the tutor and (Phase 6) by question/feedback screens.
 */
export function SourceChip({
  documentName,
  pageLabel,
  versionId,
  pageIndex,
  chunkId,
  available = true,
  label,
  className,
}: {
  documentName: string;
  pageLabel: string;
  versionId: string;
  pageIndex: number;
  chunkId?: string;
  available?: boolean;
  /** Citation label, e.g. "S2". */
  label?: string;
  className?: string;
}) {
  if (!available) {
    return (
      <span className={cn("inline-flex h-[22px] items-center gap-1 rounded-sm bg-inset px-2 text-caption text-fg-tertiary [&_svg]:size-3", className)}>
        <FileX aria-hidden />
        Source unavailable
      </span>
    );
  }
  const where = pageLabel ? `p. ${pageLabel}` : "text";
  return (
    <button
      type="button"
      onClick={() => openSource({ versionId, pageIndex, chunkId, title: documentName })}
      className={cn(
        "inline-flex h-[22px] max-w-72 items-center gap-1 rounded-sm bg-inset px-2 text-caption text-fg-secondary transition-colors hover:bg-pressed hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus [&_svg]:size-3 [&_svg]:shrink-0",
        className,
      )}
      aria-label={`Open source ${label ?? ""} ${documentName}, ${where}`}
    >
      {label && <span className="font-semibold tabular-nums text-fg-tertiary">{label}</span>}
      <FileText aria-hidden />
      <span className="truncate">
        {documentName} · {where}
      </span>
    </button>
  );
}
