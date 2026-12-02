import * as React from "react";
import { Tabs as RT } from "radix-ui";
import { OctagonAlert, Copy } from "lucide-react";
import { cn } from "@/lib/cn";
import { Button } from "./button";
import type { IpcError } from "@/lib/ipc/client";

// ------------------------------------------------------------------ Empty state
export function EmptyState({
  icon: Icon,
  title,
  children,
  action,
  className,
}: {
  icon: React.ComponentType<{ className?: string }>;
  title: React.ReactNode;
  children?: React.ReactNode;
  action?: React.ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("mx-auto flex max-w-[400px] flex-col items-center px-4 pt-[14vh] text-center", className)}>
      <div className="flex size-10 items-center justify-center rounded-lg border border-line-subtle bg-inset">
        <Icon className="size-5 text-fg-tertiary" aria-hidden />
      </div>
      <h2 className="mt-3 text-title-3 text-fg">{title}</h2>
      {children && <p className="mt-1 text-body text-fg-secondary">{children}</p>}
      {action && <div className="mt-4 flex flex-col items-center gap-2">{action}</div>}
    </div>
  );
}

export function ErrorState({ error, onRetry, className }: { error: unknown; onRetry?: () => void; className?: string }) {
  const e = error as Partial<IpcError> | undefined;
  return (
    <div className={cn("mx-auto flex max-w-[420px] flex-col items-center px-4 pt-[14vh] text-center", className)}>
      <div className="flex size-10 items-center justify-center rounded-lg border border-line-subtle bg-inset">
        <OctagonAlert className="size-5 text-danger-fg" aria-hidden />
      </div>
      <h2 className="mt-3 text-title-3 text-fg">This couldn't be loaded</h2>
      <p className="mt-1 text-body text-fg-secondary">{e?.message ?? "Something went wrong."}</p>
      <div className="mt-4 flex gap-2">
        {onRetry && e?.retryable !== false && (
          <Button variant="secondary" onClick={onRetry}>
            Retry
          </Button>
        )}
        {e?.correlationId && (
          <Button variant="ghost" icon={<Copy />} onClick={() => navigator.clipboard?.writeText(`${e.code} ${e.correlationId}`)}>
            Copy details
          </Button>
        )}
      </div>
    </div>
  );
}

/** Static skeleton block (no shimmer; soft pulse disabled under reduced motion). */
export function Skeleton({ className }: { className?: string }) {
  return <div className={cn("rounded-md bg-inset pulse-soft", className)} aria-hidden />;
}

// ------------------------------------------------------------------ Meter
export function Meter({
  label,
  value,
  max,
  display,
  tone,
  icon: Icon,
  naHint,
}: {
  label: string;
  value: number;
  max: number;
  display: string;
  tone: "reading" | "coverage" | "mastery";
  icon?: React.ComponentType<{ className?: string }>;
  naHint?: string;
}) {
  const na = max <= 0;
  const pct = na ? 0 : Math.max(0, Math.min(1, value / max)) * 100;
  const fill = tone === "reading" ? "bg-meter-reading" : tone === "coverage" ? "bg-meter-coverage" : "bg-meter-mastery";
  return (
    <div className="flex items-center gap-2" title={na ? naHint : undefined}>
      {Icon && <Icon className="size-3.5 shrink-0 text-fg-tertiary" aria-hidden />}
      <span className="w-[68px] shrink-0 text-caption text-fg-secondary">{label}</span>
      <div
        role="meter"
        aria-label={na ? `${label} not available. ${naHint ?? ""}` : `${label} ${display}, ${value} of ${max}`}
        aria-valuemin={0}
        aria-valuemax={na ? undefined : max}
        aria-valuenow={na ? undefined : value}
        className="h-1 min-w-0 flex-1 overflow-hidden rounded-pill bg-meter-track"
      >
        {!na && <div className={cn("h-full rounded-pill", fill)} style={{ width: `${pct}%` }} />}
      </div>
      <span className={cn("w-10 shrink-0 text-right text-caption tabular-nums", na ? "text-fg-tertiary" : "text-fg")}>{na ? "N/A" : display}</span>
    </div>
  );
}

// ------------------------------------------------------------------ Tabs
export function Tabs({
  value,
  onValueChange,
  items,
  className,
}: {
  value: string;
  onValueChange: (v: string) => void;
  items: { value: string; label: string; count?: number }[];
  className?: string;
}) {
  return (
    <RT.Root value={value} onValueChange={onValueChange} activationMode="manual">
      <RT.List aria-label="Sections" className={cn("chrome flex h-10 items-stretch gap-1 overflow-x-auto overflow-y-hidden border-b border-line-subtle [scrollbar-width:none] [&::-webkit-scrollbar]:hidden", className)}>
        {items.map((it) => (
          <RT.Trigger
            key={it.value}
            value={it.value}
            className="relative flex shrink-0 items-center gap-1.5 px-3 text-callout font-medium text-fg-secondary transition-colors duration-[140ms] hover:text-fg focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus data-[state=active]:text-fg data-[state=active]:after:absolute data-[state=active]:after:inset-x-2 data-[state=active]:after:-bottom-px data-[state=active]:after:h-0.5 data-[state=active]:after:rounded-pill data-[state=active]:after:bg-accent"
          >
            {it.label}
            {it.count ? <span className="text-caption tabular-nums text-fg-tertiary">{it.count}</span> : null}
          </RT.Trigger>
        ))}
      </RT.List>
    </RT.Root>
  );
}

// ------------------------------------------------------------------ Segmented
export function Segmented<T extends string>({
  value,
  onChange,
  options,
  label,
  className,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: string }[];
  label: string;
  className?: string;
}) {
  return (
    <div role="radiogroup" aria-label={label} className={cn("chrome inline-flex h-7 items-center rounded-md border border-line bg-inset p-0.5", className)}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          className={cn(
            "h-full rounded-sm px-2.5 text-callout font-medium transition-colors duration-[140ms] focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus",
            value === o.value ? "bg-surface text-fg shadow-1" : "text-fg-secondary hover:text-fg",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ Card / Section
export function Card({ children, className, ...props }: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div className={cn("rounded-lg border border-line bg-surface", className)} {...props}>
      {children}
    </div>
  );
}

export function CardHeader({ title, actions, className }: { title: React.ReactNode; actions?: React.ReactNode; className?: string }) {
  return (
    <div className={cn("flex min-h-12 items-center justify-between gap-2 border-b border-line-subtle px-5 py-2", className)}>
      <h2 className="text-title-3 text-fg">{title}</h2>
      {actions && <div className="flex items-center gap-1">{actions}</div>}
    </div>
  );
}

export function PageHeader({ title, subtitle, actions }: { title: React.ReactNode; subtitle?: React.ReactNode; actions?: React.ReactNode }) {
  return (
    <div className="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div className="min-w-0">
        <h1 className="font-display text-title-1 text-fg">{title}</h1>
        {subtitle && <p className="mt-1 text-body text-fg-secondary">{subtitle}</p>}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  );
}

export function SectionLabel({ children, className }: { children: React.ReactNode; className?: string }) {
  return <h3 className={cn("text-micro text-fg-tertiary", className)}>{children}</h3>;
}
