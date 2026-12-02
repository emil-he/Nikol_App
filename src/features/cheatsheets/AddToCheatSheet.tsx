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
import { DuplicatePrompt, EntryForm, errMsg } from "./parts";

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

/** Selected text inside the page, if any (used for chat sources). */
function currentSelection(): string {
  return window.getSelection()?.toString().trim() ?? "";
}

/**
 * "Add to cheat sheet" (DESIGN_SYSTEM §6.10 item 4). Before feedback the popover
 * offers a question-only placeholder (default) or revealing the answer, which
 * makes the attempt assisted. AI-generated content is previewed (editable)
 * before saving. Saves are idempotent; normalized duplicates offer
 * Merge / Keep both / Cancel. After saving the button reads "In cheat sheet".
 */
export function AddToCheatSheetButton({ source, size = "sm", className }: { source: CheatSource; size?: "sm" | "md"; className?: string }) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const ids = lookupIds(source);
  const existing = useQuery({
    queryKey: cheatKeys.lookup(source.courseId, ids.key),
    queryFn: () => cheatApi.lookup(source.courseId, ids),
  });
  const [open, setOpen] = React.useState(false);
  const sheets = useQuery({ queryKey: cheatKeys.sheets(source.courseId), queryFn: () => cheatApi.sheets(source.courseId), enabled: open });
  const [mode, setMode] = React.useState<"placeholder" | "reveal">("placeholder");
  const [draft, setDraft] = React.useState<CheatDraft | null>(null);
  const [duplicate, setDuplicate] = React.useState<{ existing: CheatEntry; draft: CheatDraft } | null>(null);
  const rid = React.useRef(requestId());
  const chatText = React.useRef("");

  const invalidate = () => qc.invalidateQueries({ queryKey: cheatKeys.all });
  const reset = () => {
    setDraft(null);
    setDuplicate(null);
    setMode("placeholder");
    rid.current = requestId();
  };

  const saveDirect = useMutation({
    mutationFn: async ({ d, keepBoth }: { d: CheatDraft; keepBoth: boolean }) => ({ d, out: await cheatApi.save(d, { keepBoth, requestId: rid.current }) }),
    onSuccess: ({ d, out }) => {
      if (out.status === "duplicate" && out.existing) {
        setDuplicate({ existing: out.existing, draft: d });
        return;
      }
      invalidate();
      setOpen(false);
      reset();
      toast.success("Added to cheat sheet", { label: "Open", run: () => navigate(`/courses/${source.courseId}/cheatsheets`) });
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const merge = useMutation({
    mutationFn: () => cheatApi.merge(duplicate!.existing.id, duplicate!.draft, rid.current),
    onSuccess: () => {
      invalidate();
      setOpen(false);
      reset();
      toast.success("Merged into the existing entry");
    },
    onError: (e) => toast.error(errMsg(e)),
  });

  /** Build the server-side draft; save straight away unless it needs a preview. */
  const prepare = useMutation({
    mutationFn: async () => {
      let ds: DraftSource;
      if (source.kind === "question") {
        if (!source.answerVisible && mode === "reveal") {
          await source.onRevealRequest?.();
        }
        const withAnswer = source.answerVisible || mode === "reveal";
        ds = { kind: "question", courseId: source.courseId, questionId: source.questionId, attemptId: source.attemptId, mode: withAnswer ? "with_answer" : "placeholder" };
      } else if (source.kind === "feedback") {
        ds = { kind: "feedback", courseId: source.courseId, attemptId: source.attemptId };
      } else {
        ds = { kind: "chat", courseId: source.courseId, messageId: source.messageId, text: chatText.current || source.text };
      }
      return cheatApi.draft(ds);
    },
    onSuccess: (d) => {
      if (d.requiresPreview) {
        setDraft(d);
      } else {
        saveDirect.mutate({ d, keepBoth: false });
      }
    },
    onError: (e) => toast.error(errMsg(e)),
  });

  const saved = existing.data;
  if (saved) {
    return (
      <Button
        size={size}
        variant="secondary"
        icon={<Check />}
        className={className}
        onClick={() => navigate(`/courses/${source.courseId}/cheatsheets`)}
        aria-label={`In cheat sheet: ${saved.title}. Open cheat sheet`}
      >
        In cheat sheet
      </Button>
    );
  }

  const needsChoice = source.kind === "question" && !source.answerVisible;
  const busy = prepare.isPending || saveDirect.isPending;

  return (
    <Popover
      open={open}
      onOpenChange={(o) => {
        if (o && source.kind === "chat") chatText.current = currentSelection();
        setOpen(o);
        if (!o) reset();
      }}
    >
      <PopoverTrigger asChild>
        <Button size={size} variant="secondary" icon={<NotebookPen />} className={className}>
          Add to cheat sheet
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" side="top" className={cn(draft ? "w-[560px]" : "w-80")}>
        {duplicate ? (
          <DuplicatePrompt
            existing={duplicate.existing}
            busy={merge.isPending || saveDirect.isPending}
            onMerge={() => merge.mutate()}
            onKeepBoth={() => saveDirect.mutate({ d: duplicate.draft, keepBoth: true })}
            onCancel={() => setDuplicate(null)}
          />
        ) : draft ? (
          <div className="max-h-[70vh] overflow-y-auto">
            <EntryForm
              courseId={source.courseId}
              draft={draft}
              sheets={sheets.data ?? []}
              proposed={draft.origin !== "correct_answer" || draft.isDemo}
              bare
              onDone={() => {
                setOpen(false);
                reset();
              }}
              onCancel={() => {
                setOpen(false);
                reset();
              }}
              saveLabel="Save to cheat sheet"
            />
          </div>
        ) : needsChoice ? (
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
        ) : (
          <div className="flex flex-col gap-3">
            <p className="text-callout text-fg-secondary">
              {source.kind === "chat"
                ? chatText.current
                  ? "Save the selected text. You can edit it before saving."
                  : "Save this answer. Tip: select part of it first to save only that."
                : "Save this question with its answer and explanation. You can edit it before saving."}
            </p>
            <div className="flex justify-end">
              <Button size="sm" variant="primary" loading={busy} onClick={() => prepare.mutate()}>
                Continue
              </Button>
            </div>
          </div>
        )}
      </PopoverContent>
    </Popover>
  );
}
