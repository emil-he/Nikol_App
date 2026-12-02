import * as React from "react";
import { Dialog as D, Popover as P, Tooltip as T, DropdownMenu as M } from "radix-ui";
import { X } from "lucide-react";
import { cn } from "@/lib/cn";
import { Button } from "./button";

// ------------------------------------------------------------------ Dialog
// Used sparingly: destructive confirmation, timer-gap resolution, unsaved
// changes, OAuth hand-off (DESIGN_SYSTEM §6.9).

export const Dialog = D.Root;
export const DialogTrigger = D.Trigger;

export function DialogContent({
  title,
  description,
  children,
  footer,
  size = "md",
  className,
  onOpenAutoFocus,
}: {
  title: React.ReactNode;
  description?: React.ReactNode;
  children?: React.ReactNode;
  footer?: React.ReactNode;
  size?: "md" | "lg";
  className?: string;
  onOpenAutoFocus?: (e: Event) => void;
}) {
  return (
    <D.Portal>
      <D.Overlay className="fixed inset-0 z-40 bg-overlay animate-pop" />
      <D.Content
        onOpenAutoFocus={onOpenAutoFocus}
        className={cn(
          "fixed left-1/2 top-1/2 z-50 max-h-[85vh] w-[calc(100vw-48px)] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-xl border border-line bg-raised p-6 shadow-4 animate-dialog focus:outline-none",
          size === "lg" ? "max-w-[640px]" : "max-w-[480px]",
          className,
        )}
      >
        <D.Title className="text-title-2 text-fg">{title}</D.Title>
        {description ? (
          <D.Description className="mt-1.5 text-body text-fg-secondary">{description}</D.Description>
        ) : (
          <D.Description className="sr-only">{typeof title === "string" ? title : "Dialog"}</D.Description>
        )}
        {children && <div className="mt-4">{children}</div>}
        {footer && <div className="mt-6 flex justify-end gap-2">{footer}</div>}
        <D.Close asChild>
          <Button variant="ghost" size="icon-sm" className="absolute right-3 top-3" aria-label="Close">
            <X />
          </Button>
        </D.Close>
      </D.Content>
    </D.Portal>
  );
}
export const DialogClose = D.Close;

// ------------------------------------------------------------------ Popover
export const Popover = P.Root;
export const PopoverTrigger = P.Trigger;
export const PopoverAnchor = P.Anchor;
export function PopoverContent({
  children,
  className,
  align = "end",
  side = "bottom",
  ...props
}: React.ComponentProps<typeof P.Content>) {
  return (
    <P.Portal>
      <P.Content
        align={align}
        side={side}
        sideOffset={6}
        collisionPadding={12}
        className={cn("z-50 w-80 rounded-lg border border-line bg-raised p-4 shadow-3 animate-pop focus:outline-none", className)}
        {...props}
      >
        {children}
      </P.Content>
    </P.Portal>
  );
}

// ------------------------------------------------------------------ Tooltip
export const TooltipProvider = T.Provider;
export function Tooltip({ content, children, side = "bottom" }: { content: React.ReactNode; children: React.ReactElement; side?: "top" | "bottom" | "left" | "right" }) {
  return (
    <T.Root delayDuration={500}>
      <T.Trigger asChild>{children}</T.Trigger>
      <T.Portal>
        <T.Content
          side={side}
          sideOffset={6}
          collisionPadding={8}
          className="z-50 max-w-72 rounded-sm border border-line bg-raised px-2 py-1 text-caption font-normal text-fg shadow-2 animate-pop"
        >
          {content}
        </T.Content>
      </T.Portal>
    </T.Root>
  );
}

// ------------------------------------------------------------------ Menu
export const Menu = M.Root;
export const MenuTrigger = M.Trigger;
export function MenuContent({ children, align = "end" }: { children: React.ReactNode; align?: "start" | "end" }) {
  return (
    <M.Portal>
      <M.Content
        align={align}
        sideOffset={4}
        collisionPadding={8}
        className="z-50 min-w-44 rounded-md border border-line bg-raised p-1 shadow-2 animate-pop focus:outline-none"
      >
        {children}
      </M.Content>
    </M.Portal>
  );
}
export function MenuItem({
  children,
  onSelect,
  icon,
  destructive,
  disabled,
}: {
  children: React.ReactNode;
  onSelect: () => void;
  icon?: React.ReactNode;
  destructive?: boolean;
  disabled?: boolean;
}) {
  return (
    <M.Item
      disabled={disabled}
      onSelect={onSelect}
      className={cn(
        "flex h-7 items-center gap-2 rounded-sm px-2 text-callout outline-none data-[disabled]:text-fg-disabled data-[highlighted]:bg-hover [&_svg]:size-4",
        destructive ? "text-danger-fg data-[highlighted]:bg-danger-bg" : "text-fg [&_svg]:text-fg-secondary",
      )}
    >
      {icon}
      {children}
    </M.Item>
  );
}
export function MenuSeparator() {
  return <M.Separator className="my-1 h-px bg-line-subtle" />;
}

// ------------------------------------------------------------------ Inspector
/** Right-side panel (400px, no scrim) for previews and details (DESIGN_SYSTEM §6.9). */
export function Inspector({
  title,
  onClose,
  children,
  footer,
}: {
  title: React.ReactNode;
  onClose: () => void;
  children: React.ReactNode;
  footer?: React.ReactNode;
}) {
  const ref = React.useRef<HTMLElement>(null);
  React.useEffect(() => {
    // Toasts move left of an open inspector so they never cover its actions.
    document.documentElement.style.setProperty("--inspector-w", "400px");
    return () => {
      document.documentElement.style.removeProperty("--inspector-w");
    };
  }, []);
  React.useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    ref.current?.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      prev?.focus?.();
    };
  }, [onClose]);
  return (
    <aside
      ref={ref}
      tabIndex={-1}
      aria-label={typeof title === "string" ? title : "Details"}
      className="flex h-full w-[400px] shrink-0 flex-col border-l border-line bg-surface animate-pop focus:outline-none"
    >
      <div className="flex h-12 shrink-0 items-center justify-between border-b border-line-subtle px-4">
        <h2 className="truncate text-title-3 text-fg">{title}</h2>
        <Button variant="ghost" size="icon-sm" onClick={onClose} aria-label="Close panel">
          <X />
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto p-4">{children}</div>
      {footer && <div className="flex shrink-0 justify-end gap-2 border-t border-line-subtle p-3">{footer}</div>}
    </aside>
  );
}
