import * as React from "react";
import { create } from "zustand";
import { CircleCheck, Info, OctagonAlert, X } from "lucide-react";
import { cn } from "@/lib/cn";
import { Button } from "./button";

/**
 * Toasts confirm completed background actions only — never decisions,
 * validation errors, or anything before a durable commit (DESIGN_SYSTEM §6.8).
 */
type ToastTone = "success" | "info" | "danger";
interface ToastItem {
  id: number;
  tone: ToastTone;
  message: string;
  action?: { label: string; run: () => void };
}

interface ToastStore {
  items: ToastItem[];
  push: (t: Omit<ToastItem, "id">) => void;
  dismiss: (id: number) => void;
}

let seq = 0;
export const useToasts = create<ToastStore>((set) => ({
  items: [],
  push: (t) => set((s) => ({ items: [{ ...t, id: ++seq }, ...s.items].slice(0, 3) })),
  dismiss: (id) => set((s) => ({ items: s.items.filter((i) => i.id !== id) })),
}));

export const toast = {
  success: (message: string, action?: ToastItem["action"]) => useToasts.getState().push({ tone: "success", message, action }),
  info: (message: string) => useToasts.getState().push({ tone: "info", message }),
  error: (message: string) => useToasts.getState().push({ tone: "danger", message }),
};

function ToastView({ item }: { item: ToastItem }) {
  const dismiss = useToasts((s) => s.dismiss);
  const [hover, setHover] = React.useState(false);
  React.useEffect(() => {
    if (hover) return;
    const ms = item.tone === "danger" || item.action ? 10_000 : 4_000;
    const t = window.setTimeout(() => dismiss(item.id), ms);
    return () => window.clearTimeout(t);
  }, [hover, item, dismiss]);
  const Icon = item.tone === "success" ? CircleCheck : item.tone === "danger" ? OctagonAlert : Info;
  return (
    <div
      role={item.tone === "danger" ? "alert" : "status"}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      onFocus={() => setHover(true)}
      onBlur={() => setHover(false)}
      className="flex w-[360px] items-center gap-2.5 rounded-md border border-line bg-raised py-2.5 pl-3.5 pr-2 shadow-3 animate-pop"
    >
      <Icon className={cn("size-4 shrink-0", `text-${item.tone}-fg`)} aria-hidden />
      <p className="min-w-0 flex-1 text-callout text-fg">{item.message}</p>
      {item.action && (
        <Button
          size="sm"
          variant="ghost"
          onClick={() => {
            item.action!.run();
            dismiss(item.id);
          }}
        >
          {item.action.label}
        </Button>
      )}
      <Button size="icon-sm" variant="ghost" aria-label="Dismiss" onClick={() => dismiss(item.id)}>
        <X />
      </Button>
    </div>
  );
}

export function Toaster() {
  const items = useToasts((s) => s.items);
  return (
    <div
      className="pointer-events-none fixed bottom-4 z-[60] flex flex-col gap-2 [&>*]:pointer-events-auto"
      style={{ right: "calc(var(--inspector-w, 0px) + 16px)" }}
      aria-live="polite"
    >
      {items.map((t) => (
        <ToastView key={t.id} item={t} />
      ))}
    </div>
  );
}
