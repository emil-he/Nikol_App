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
  active,
  onHoverChange,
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
  /** Highlighted because the matching inline citation is hovered/focused. */
  active?: boolean;
  onHoverChange?: (hovered: boolean) => void;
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
      onClick={() => openSource({ versionId, pageIndex, chunkId, label, title: documentName })}
      onMouseEnter={() => onHoverChange?.(true)}
      onMouseLeave={() => onHoverChange?.(false)}
      onFocus={() => onHoverChange?.(true)}
      onBlur={() => onHoverChange?.(false)}
      className={cn(
        "inline-flex h-[22px] max-w-72 items-center gap-1 rounded-sm bg-inset px-2 text-caption text-fg-secondary transition-colors hover:bg-pressed hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus [&_svg]:size-3 [&_svg]:shrink-0",
        active && "text-fg ring-1 ring-accent",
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
