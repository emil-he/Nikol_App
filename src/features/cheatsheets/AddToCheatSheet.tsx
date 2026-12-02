import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, NotebookPen, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/overlay";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { requestId } from "@/lib/ipc/client";
import { cheatApi, cheatKeys, type CheatDraft, type CheatEntry, type DraftSource } from "@/lib/ipc/cheatsheets";
import { DuplicatePrompt, EntryForm, entryHref, errMsg } from "./parts";

/**
 * Contract with Phase 6 (practice) and the tutor. Do not change without
 * updating both callers.
 */
export type CheatSource =
  | { kind: "question"; courseId: string; questionId: string; attemptId: string | null; answerVisible: boolean; onRevealRequest?: () => Promise<void> }
  | { kind: "feedback"; courseId: string; attemptId: string }
  | { kind: "chat"; courseId: string; messageId: string; text: string };

function lookupIds(s: CheatSource) {
  switch (s.kind) {
    case "question":
      return { questionId: s.questionId, attemptId: null, messageId: null, key: `q:${s.questionId}` };
    case "feedback":
      return { questionId: null, attemptId: s.attemptId, messageId: null, key: `a:${s.attemptId}` };
    case "chat":
      return { questionId: null, attemptId: null, messageId: s.messageId, key: `m:${s.messageId}` };
  }
}

function currentSelection(): string {
  return window.getSelection()?.toString().trim() ?? "";
}

/**
 * "Add to cheat sheet" (DESIGN_SYSTEM §6.10 item 4; design review #7).
 * - Question before feedback: a small choice — question-only placeholder (default)
 *   or reveal the answer (warns that the attempt becomes assisted).
 * - Otherwise the editable preview opens directly. With `previewPlacement="inline"`
 *   (tutor) it renders under the trigger in the page; in the popover placement
 *   outside clicks and Esc can't dismiss it, so edits are never lost.
 * - Saves are idempotent; duplicates offer Merge (with preview) / Keep both / Cancel.
 * - Saved: the button reads "In cheat sheet" and opens the entry.
 */
export function AddToCheatSheetButton({
  source,
  size = "sm",
  className,
  previewPlacement = "popover",
}: {
  source: CheatSource;
  size?: "sm" | "md";
  className?: string;
  previewPlacement?: "popover" | "inline";
}) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const ids = lookupIds(source);
  const existing = useQuery({ queryKey: cheatKeys.lookup(source.courseId, ids.key), queryFn: () => cheatApi.lookup(source.courseId, ids) });
  const [open, setOpen] = React.useState(false);
  const [mode, setMode] = React.useState<"placeholder" | "reveal">("placeholder");
  const [draft, setDraft] = React.useState<CheatDraft | null>(null);
  const [selectionUsed, setSelectionUsed] = React.useState(false);
  const [duplicate, setDuplicate] = React.useState<{ existing: CheatEntry; draft: CheatDraft } | null>(null);
  const sheets = useQuery({ queryKey: cheatKeys.sheets(source.courseId), queryFn: () => cheatApi.sheets(source.courseId), enabled: open || !!draft });
  const rid = React.useRef(requestId());
  const triggerRef = React.useRef<HTMLButtonElement>(null);

  const invalidate = () => qc.invalidateQueries({ queryKey: cheatKeys.all });
  const close = () => {
    setOpen(false);
    setDraft(null);
    setDuplicate(null);
    setMode("placeholder");
    rid.current = requestId();
    window.setTimeout(() => triggerRef.current?.focus(), 0);
  };
  const savedToast = (e: CheatEntry, merged: boolean) =>
    toast.success(merged ? "Merged into the existing entry" : "Added to cheat sheet", { label: "View", run: () => navigate(entryHref(e)) });

  const saveDirect = useMutation({
    mutationFn: async ({ d, keepBoth }: { d: CheatDraft; keepBoth: boolean }) => ({ d, out: await cheatApi.save(d, { keepBoth, requestId: rid.current }) }),
    onSuccess: ({ d, out }) => {
      if (out.status === "duplicate" && out.existing) {
        setOpen(true);
        setDuplicate({ existing: out.existing, draft: d });
        return;
      }
      invalidate();
      savedToast(out.entry!, false);
      close();
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const merge = useMutation({
    mutationFn: () => cheatApi.merge(duplicate!.existing.id, duplicate!.draft, rid.current),
    onSuccess: (e) => {
      invalidate();
      savedToast(e, true);
      close();
    },
    onError: (e) => toast.error(errMsg(e)),
  });

  /** Build the server-side draft; save straight away unless it needs a preview. */
  const prepare = useMutation({
    mutationFn: async () => {
      let ds: DraftSource;
      if (source.kind === "question") {
        if (!source.answerVisible && mode === "reveal") await source.onRevealRequest?.();
        const withAnswer = source.answerVisible || mode === "reveal";
        ds = { kind: "question", courseId: source.courseId, questionId: source.questionId, attemptId: source.attemptId, mode: withAnswer ? "with_answer" : "placeholder" };
      } else if (source.kind === "feedback") {
        ds = { kind: "feedback", courseId: source.courseId, attemptId: source.attemptId };
      } else {
        const sel = currentSelection();
        const part = sel && source.text.includes(sel) ? sel : "";
        setSelectionUsed(!!part);
        ds = { kind: "chat", courseId: source.courseId, messageId: source.messageId, text: part || source.text };
      }
      return cheatApi.draft(ds);
    },
    onSuccess: (d) => {
      if (d.requiresPreview) {
        setDraft(d);
        setOpen(previewPlacement === "popover");
      } else {
        setOpen(false);
        saveDirect.mutate({ d, keepBoth: false });
      }
    },
    onError: (e) => toast.error(errMsg(e)),
  });

  const saved = existing.data;
  if (saved && !draft) {
    return (
      <Button
        size={size}
        variant="secondary"
        icon={<Check />}
        className={className}
        onClick={() => navigate(entryHref(saved))}
        aria-label={`In cheat sheet: ${saved.title}. Open the entry`}
      >
        In cheat sheet
      </Button>
    );
  }

  const needsChoice = source.kind === "question" && !source.answerVisible;
  const busy = prepare.isPending || saveDirect.isPending;
  const caption =
    source.kind === "chat" ? (selectionUsed ? "Saving the text you selected." : "Saving the whole answer. Select text first to save only part of it.") : undefined;

  const preview = draft && (
    <EntryForm
      courseId={source.courseId}
      draft={draft}
      sheets={sheets.data ?? []}
      proposed
      bare={previewPlacement === "popover"}
      caption={caption}
      saveLabel="Save to cheat sheet"
      onSaved={savedToast}
      onDone={close}
      onCancel={close}
    />
  );

  if (previewPlacement === "inline" && draft) {
    return <div className={cn("w-full max-w-reading", className)}>{preview}</div>;
  }

  const trigger = (
    <Button
      ref={triggerRef}
      size={size}
      variant="secondary"
      icon={<NotebookPen />}
      className={className}
      loading={busy && !open}
      onClick={needsChoice ? undefined : () => prepare.mutate()}
    >
      Add to cheat sheet
    </Button>
  );

  // Without a choice to make and nothing to show, no popover is needed.
  if (!needsChoice && !open) return trigger;

  return (
    <Popover
      open={open}
      onOpenChange={(o) => {
        if (o) setOpen(true);
        else if (!draft) close();
      }}
    >
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent
        align="start"
        side="top"
        className={cn(draft ? "w-[560px]" : "w-80")}
        // An open editor must not be dismissed by a stray click or Esc (edits would be lost).
        onInteractOutside={(e) => draft && e.preventDefault()}
        onEscapeKeyDown={(e) => draft && e.preventDefault()}
      >
        {duplicate ? (
          <DuplicatePrompt
            existing={duplicate.existing}
            incomingHtml={duplicate.draft.bodyHtml}
            busy={merge.isPending || saveDirect.isPending}
            onMerge={() => merge.mutate()}
            onKeepBoth={() => saveDirect.mutate({ d: duplicate.draft, keepBoth: true })}
            onCancel={close}
          />
        ) : draft ? (
          <div className="max-h-[70vh] overflow-y-auto">{preview}</div>
        ) : (
          <form
            className="flex flex-col gap-3"
            onSubmit={(e) => {
              e.preventDefault();
              prepare.mutate();
            }}
          >
            <fieldset className="flex flex-col gap-2">
              <legend className="mb-1 text-callout font-semibold text-fg">Add to cheat sheet</legend>
              <label className="flex items-start gap-2 text-body text-fg">
                <input type="radio" name="cheat-mode" className="mt-1 accent-[var(--accent)]" checked={mode === "placeholder"} onChange={() => setMode("placeholder")} />
                <span>Save the question only — the answer will be added after you submit</span>
              </label>
              <label className="flex items-start gap-2 text-body text-fg">
                <input type="radio" name="cheat-mode" className="mt-1 accent-[var(--accent)]" checked={mode === "reveal"} onChange={() => setMode("reveal")} />
                <span>
                  Reveal the answer and save it now
                  {mode === "reveal" && (
                    <span className="mt-1 flex items-center gap-1.5 text-caption font-normal text-warning-fg">
                      <TriangleAlert className="size-3 shrink-0" aria-hidden />
                      This attempt will count as assisted.
                    </span>
                  )}
                </span>
              </label>
            </fieldset>
            <div className="flex justify-end">
              <Button type="submit" size="sm" variant="primary" loading={busy}>
                Save
              </Button>
            </div>
          </form>
        )}
      </PopoverContent>
    </Popover>
  );
}
