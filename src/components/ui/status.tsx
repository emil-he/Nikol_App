import * as React from "react";
import {
  BadgeCheck,
  BookOpen,
  Bot,
  CalendarCheck,
  CircleAlert,
  CircleCheck,
  CircleDashed,
  CircleDotDashed,
  CircleHelp,
  Flag,
  FlaskConical,
  Info,
  LifeBuoy,
  OctagonAlert,
  PenLine,
  RotateCw,
  TriangleAlert,
  User,
} from "lucide-react";
import { cn } from "@/lib/cn";
import type { ColorKey, MasteryStatus, StatusCounts } from "@/lib/ipc/types";
import { Tooltip } from "./overlay";

const chipBase = "inline-flex h-[22px] shrink-0 items-center gap-1 whitespace-nowrap rounded-sm border px-2 text-caption [&_svg]:size-3 [&_svg]:stroke-2";

export const MASTERY: Record<MasteryStatus, { label: string; short: string; Icon: React.ComponentType<{ className?: string }>; cls: string }> = {
  not_tested: {
    label: "Not tested",
    short: "Not tested",
    Icon: CircleDashed,
    cls: "border-dashed border-status-not-tested-border bg-status-not-tested-bg text-status-not-tested-fg",
  },
  relearn: { label: "Relearn", short: "Relearn", Icon: BookOpen, cls: "border-status-relearn-border bg-status-relearn-bg text-status-relearn-fg" },
  redo: { label: "Redo", short: "Redo", Icon: RotateCw, cls: "border-status-redo-border bg-status-redo-bg text-status-redo-fg" },
  mastered_revisit: {
    label: "Mastered · revisit",
    short: "Revisit",
    Icon: CalendarCheck,
    cls: "border-status-revisit-border bg-status-revisit-bg text-status-revisit-fg",
  },
  mastered: { label: "Mastered", short: "Mastered", Icon: BadgeCheck, cls: "border-status-mastered-border bg-status-mastered-bg text-status-mastered-fg" },
};

/** Mastery status chip: always icon + label (DESIGN_SYSTEM §2.3, §6.6). */
export function StatusChip({ status, compact, ambiguous, className }: { status: MasteryStatus; compact?: boolean; ambiguous?: boolean; className?: string }) {
  if (ambiguous && status === "not_tested") {
    return (
      <span className={cn(chipBase, MASTERY.not_tested.cls, className)}>
        <CircleHelp aria-hidden />
        Ambiguous
      </span>
    );
  }
  const m = MASTERY[status];
  if (compact) {
    // Compact (icon-only) chips are allowed only where a column header names the status (§6.6).
    return (
      <Tooltip content={m.label}>
        <span tabIndex={0} className={cn(chipBase, m.cls, "px-1", className)}>
          <m.Icon aria-hidden />
          <span className="sr-only">{m.label}</span>
        </span>
      </Tooltip>
    );
  }
  return (
    <span className={cn(chipBase, m.cls, className)}>
      <m.Icon aria-hidden />
      {status === "mastered_revisit" ? m.label : m.short}
    </span>
  );
}

const DIST_ORDER: { key: keyof StatusCounts; status: MasteryStatus; cls: string }[] = [
  { key: "relearn", status: "relearn", cls: "bg-status-relearn-solid" },
  { key: "redo", status: "redo", cls: "bg-status-redo-solid" },
  { key: "masteredRevisit", status: "mastered_revisit", cls: "bg-status-revisit-solid" },
  { key: "mastered", status: "mastered", cls: "bg-status-mastered-solid" },
  { key: "notTested", status: "not_tested", cls: "bg-status-not-tested-solid hatch-busy" },
];

export function distributionLabel(c: StatusCounts): string {
  const total = DIST_ORDER.reduce((n, d) => n + c[d.key], 0);
  const parts = DIST_ORDER.filter((d) => c[d.key] > 0).map((d) => `${c[d.key]} ${MASTERY[d.status].label.toLowerCase()}`);
  return `${total} topic${total === 1 ? "" : "s"}: ${parts.join(", ")}`;
}

/** Per-chapter mastery distribution — never collapsed into a single status (design review #1, P1-1). */
export function MasteryDistribution({ counts, className }: { counts: StatusCounts; className?: string }) {
  const total = DIST_ORDER.reduce((n, d) => n + counts[d.key], 0);
  if (total === 0) return <span className={cn("text-caption font-normal text-fg-tertiary", className)}>No topics</span>;
  const tested = total - counts.notTested;
  return (
    <span className={cn("flex shrink-0 items-center gap-2", className)}>
      <span role="img" aria-label={distributionLabel(counts)} className="flex h-1.5 w-12 gap-px overflow-hidden rounded-pill">
        {DIST_ORDER.filter((d) => counts[d.key] > 0).map((d) => (
          <span key={d.key} className={d.cls} style={{ width: `${(counts[d.key] / total) * 100}%` }} />
        ))}
      </span>
      <span className="whitespace-nowrap text-right text-caption font-normal tabular-nums text-fg-tertiary" aria-hidden>
        {tested}/{total} tested
      </span>
    </span>
  );
}

export function Badge({ children, className }: { children: React.ReactNode; className?: string }) {
  return <span className={cn("inline-flex h-5 items-center rounded-sm bg-inset px-1.5 text-caption tabular-nums text-fg-secondary", className)}>{children}</span>;
}

/** Course identity chip: tint, dot, code (DESIGN_SYSTEM §6.6). */
export function CourseChip({ color, code, archived, className }: { color: ColorKey; code: string; archived?: boolean; className?: string }) {
  return (
    <span
      data-course={color}
      data-archived={archived || undefined}
      className={cn("inline-flex h-[22px] shrink-0 items-center gap-1.5 rounded-sm border border-course-tint-border bg-course-tint px-2 text-caption font-semibold text-course", className)}
    >
      <span className="size-1.5 rounded-pill bg-course" aria-hidden />
      {code}
    </span>
  );
}

export function CourseDot({ color, className }: { color: ColorKey; className?: string }) {
  return <span data-course={color} className={cn("inline-block size-1.5 shrink-0 rounded-pill bg-course", className)} aria-hidden />;
}

type Provenance = "generated" | "edited" | "proposed" | "demo" | "independent" | "assisted" | "retest" | "flagged";

const PROV: Record<Provenance, { label: string; Icon: React.ComponentType<{ className?: string }>; cls: string }> = {
  generated: { label: "Generated", Icon: Bot, cls: "border-transparent bg-inset text-fg-secondary" },
  edited: { label: "Edited", Icon: PenLine, cls: "border-transparent bg-inset text-fg-secondary" },
  proposed: { label: "Proposed", Icon: CircleDotDashed, cls: "border-dashed border-accent-soft-border bg-accent-soft text-accent-text" },
  demo: { label: "Demo", Icon: FlaskConical, cls: "border-warning-border bg-warning-bg text-warning-fg" },
  independent: { label: "Independent", Icon: User, cls: "border-transparent bg-inset text-fg-secondary" },
  assisted: { label: "Assisted", Icon: LifeBuoy, cls: "border-warning-border bg-warning-bg text-warning-fg" },
  retest: { label: "Retest", Icon: RotateCw, cls: "border-transparent bg-inset text-fg-secondary" },
  flagged: { label: "Flagged", Icon: Flag, cls: "border-accent-soft-border bg-accent-soft text-accent-text" },
};

export function ProvenanceChip({ kind, label, className }: { kind: Provenance; label?: string; className?: string }) {
  const p = PROV[kind];
  return (
    <span className={cn(chipBase, p.cls, className)}>
      <p.Icon aria-hidden />
      {label ?? p.label}
    </span>
  );
}

// ------------------------------------------------------------------ Banner
type Tone = "danger" | "warning" | "success" | "info";
const TONE: Record<Tone, { Icon: React.ComponentType<{ className?: string }>; cls: string; icon: string }> = {
  danger: { Icon: OctagonAlert, cls: "border-danger-border bg-danger-bg", icon: "text-danger-fg" },
  warning: { Icon: TriangleAlert, cls: "border-warning-border bg-warning-bg", icon: "text-warning-fg" },
  success: { Icon: CircleCheck, cls: "border-success-border bg-success-bg", icon: "text-success-fg" },
  info: { Icon: Info, cls: "border-info-border bg-info-bg", icon: "text-info-fg" },
};

/** Persistent inline banner for conditions that need a decision (DESIGN_SYSTEM §6.8). */
export function Banner({
  tone,
  title,
  children,
  actions,
  className,
  icon,
}: {
  tone: Tone;
  title: React.ReactNode;
  children?: React.ReactNode;
  actions?: React.ReactNode;
  className?: string;
  /** Override the tone's default icon (keeps the tone's colour). */
  icon?: React.ComponentType<{ className?: string }>;
}) {
  const t = TONE[tone];
  const Icon = icon ?? t.Icon;
  return (
    <div role={tone === "danger" ? "alert" : "status"} className={cn("flex items-start gap-3 rounded-md border px-4 py-3", t.cls, className)}>
      <Icon className={cn("mt-0.5 size-4 shrink-0", t.icon)} aria-hidden />
      <div className="min-w-0 flex-1">
        <p className="text-callout font-semibold text-fg">{title}</p>
        {children && <div className="mt-0.5 text-callout text-fg-secondary">{children}</div>}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </div>
  );
}

export function InlineNote({ tone, children, className }: { tone: Tone; children: React.ReactNode; className?: string }) {
  const t = TONE[tone];
  return (
    <p className={cn("flex items-center gap-1.5 text-caption font-normal", `text-${tone}-fg`, className)}>
      <t.Icon className="size-3 shrink-0" aria-hidden />
      {children}
    </p>
  );
}

export { CircleAlert };
