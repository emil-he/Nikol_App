import { UnsavedChangesGuard } from "@/components/UnsavedChangesGuard";
import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, ChevronDown, ChevronRight, Hourglass } from "lucide-react";
import { Button, Kbd } from "@/components/ui/button";
import { Field, Input, Select } from "@/components/ui/field";
import { Banner, Badge, ProvenanceChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { isIpcError, requestId } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import { matchesShortcut, shortcutLabel } from "@/lib/platform";
import {
  CATEGORY_LABELS,
  CHEAT_CATEGORIES,
  cheatApi,
  cheatKeys,
  type CheatCategory,
  type CheatDraft,
  type CheatEntry,
  type CheatSheet,
} from "@/lib/ipc/cheatsheets";
import { EntryEditor } from "./EntryEditor";
import { isBlankHtml, renderRichHtml } from "./richHtml";

export function errMsg(e: unknown): string {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

/** Route that opens the cheat sheet with an entry scrolled into view and focused. */
export function entryHref(e: Pick<CheatEntry, "courseId" | "id">): string {
  return `/courses/${e.courseId}/cheatsheets?entry=${encodeURIComponent(e.id)}`;
}

/** Sanitized rich text in the reading serif (KaTeX math rendered). */
export function RichText({ html, compact, className }: { html: string; compact?: boolean; className?: string }) {
  const out = React.useMemo(() => renderRichHtml(html), [html]);
  if (!out.trim()) return null;
  return (
    <div
      className={cn("prose-reading [&_.math-block]:my-2 [&_.math-block]:block", compact && "text-[15px] leading-6", className)}
      // Sanitized by DOMPurify (renderRichHtml) on top of the backend allowlist sanitizer.
      dangerouslySetInnerHTML={{ __html: out }}
    />
  );
}

/** Provenance chips (DESIGN_SYSTEM §6.6): they accumulate — Demo + Edited can both show. */
export function EntryProvenance({ entry, className }: { entry: Pick<CheatEntry, "origin" | "isDemo" | "edited" | "isPlaceholder">; className?: string }) {
  const generated = entry.origin === "ai_feedback" || entry.origin === "chat";
  return (
    <span className={cn("flex flex-wrap items-center gap-1", className)}>
      {entry.isDemo && <ProvenanceChip kind="demo" />}
      {generated && !entry.isDemo && <ProvenanceChip kind="generated" />}
      {entry.edited && <ProvenanceChip kind="edited" />}
      {entry.isPlaceholder && (
        <span className="inline-flex h-[22px] items-center gap-1 rounded-sm border border-transparent bg-inset px-2 text-caption text-fg-secondary [&_svg]:size-3">
          <Hourglass aria-hidden />
          Answer after you submit
        </span>
      )}
    </span>
  );
}

export function CategoryBadge({ category }: { category: CheatCategory }) {
  return <Badge>{CATEGORY_LABELS[category]}</Badge>;
}

/**
 * Inline duplicate decision (spec §9). Merge first shows the result — the
 * existing (possibly edited) entry plus the part that would be added — and
 * only changes it after "Confirm merge".
 */
export function DuplicatePrompt({
  existing,
  incomingHtml,
  onMerge,
  onKeepBoth,
  onCancel,
  busy,
}: {
  existing: CheatEntry;
  incomingHtml: string;
  onMerge: () => void;
  onKeepBoth: () => void;
  onCancel: () => void;
  busy?: boolean;
}) {
  const [showExisting, setShowExisting] = React.useState(false);
  const [confirming, setConfirming] = React.useState(false);
  if (confirming) {
    return (
      <div className="flex flex-col gap-3 rounded-md border border-line bg-surface p-3" role="group" aria-label="Merge preview">
        <p className="text-callout font-semibold text-fg">Merged result for “{existing.title}”</p>
        <RichText html={existing.bodyHtml} compact />
        <div className="rounded-md bg-accent-soft p-3">
          <p className="mb-1 text-caption text-accent-text">Will be added</p>
          <RichText html={incomingHtml} compact />
        </div>
        <div className="flex justify-end gap-2">
          <Button size="sm" variant="ghost" onClick={() => setConfirming(false)} disabled={busy}>
            Back
          </Button>
          <Button size="sm" variant="primary" onClick={onMerge} loading={busy}>
            Confirm merge
          </Button>
        </div>
      </div>
    );
  }
  return (
    <Banner
      tone="info"
      title="A matching entry already exists"
      actions={
        <>
          <Button size="sm" variant="ghost" onClick={onCancel} disabled={busy}>
            Cancel
          </Button>
          <Button size="sm" variant="secondary" onClick={onKeepBoth} disabled={busy}>
            Keep both
          </Button>
          <Button size="sm" variant="primary" onClick={() => setConfirming(true)} disabled={busy}>
            Merge…
          </Button>
        </>
      }
    >
      “{existing.title}” has the same content. Merge shows the combined entry before changing it; Keep both saves a second entry.
      <button
        type="button"
        onClick={() => setShowExisting((v) => !v)}
        aria-expanded={showExisting}
        className="mt-1 flex items-center gap-1 text-caption text-accent-text hover:underline [cursor:pointer]"
      >
        {showExisting ? <ChevronDown className="size-3" aria-hidden /> : <ChevronRight className="size-3" aria-hidden />}
        Show existing entry
      </button>
      {showExisting && <RichText html={existing.bodyHtml} compact className="mt-2 rounded-md bg-surface p-3" />}
    </Banner>
  );
}

/**
 * Create or edit an entry. Creating uses one request id per form instance, so a
 * double-click or retry can never create two records (T10). ⌘↵ / ⌘S save;
 * Esc with unsaved changes asks before discarding (design review #7).
 */
export function EntryForm({
  courseId,
  draft,
  entry,
  sheets,
  defaultSheetId,
  onDone,
  onCancel,
  proposed,
  saveLabel,
  bare,
  caption,
  onSaved,
}: {
  courseId: string;
  draft?: CheatDraft;
  entry?: CheatEntry;
  sheets: CheatSheet[];
  defaultSheetId?: string | null;
  onDone: (e: CheatEntry) => void;
  onCancel: () => void;
  /** AI proposal styling (dashed accent border) until saved. */
  proposed?: boolean;
  saveLabel?: string;
  /** Without own border/padding (no card-in-card). */
  bare?: boolean;
  /** Caption shown under the provenance row (e.g. how a chat answer is saved). */
  caption?: React.ReactNode;
  /** Replaces the default success toast. */
  onSaved?: (e: CheatEntry, merged: boolean) => void;
}) {
  const qc = useQueryClient();
  const topics = useQuery({ queryKey: qk.topics(courseId), queryFn: () => api.topics.list(courseId) });
  const src = entry ?? draft!;
  const [title, setTitle] = React.useState(src.title);
  const [category, setCategory] = React.useState<CheatCategory>(src.category);
  const [topicId, setTopicId] = React.useState<string | null>(src.topicId);
  const [body, setBody] = React.useState(src.bodyHtml);
  // Baseline = the editor's normalized initial HTML; only real edits differ from it.
  const [baseline, setBaseline] = React.useState<string | null>(null);
  const bodyTouched = baseline !== null && body !== baseline;
  const [sheetId, setSheetId] = React.useState<string | null>(entry?.sheetId ?? defaultSheetId ?? sheets.find((s) => s.isCourseSheet)?.id ?? null);
  const [duplicate, setDuplicate] = React.useState<CheatEntry | null>(null);
  const [confirmDiscard, setConfirmDiscard] = React.useState(false);
  const rid = React.useRef(requestId());
  const mergeRid = React.useRef(requestId());
  const titleId = React.useId();

  const dirty = title !== src.title || category !== src.category || topicId !== src.topicId || bodyTouched;
  const currentDraft = (): CheatDraft => ({ ...(draft ?? blankFrom(entry!)), title, category, topicId, bodyHtml: body });
  const invalidate = () => qc.invalidateQueries({ queryKey: cheatKeys.all });
  const finish = (e: CheatEntry, merged: boolean) => {
    invalidate();
    if (onSaved) onSaved(e, merged);
    else toast.success(merged ? "Merged into the existing entry" : entry ? "Entry saved" : "Added to cheat sheet");
    onDone(e);
  };

  const save = useMutation({
    mutationFn: async (keepBoth: boolean) => {
      if (entry) {
        return {
          status: "created" as const,
          entry: await cheatApi.update(entry.id, {
            title,
            bodyHtml: body,
            category,
            topicId,
            chapterId: entry.chapterId,
            sheetId,
            expectedVersion: entry.editVersion,
          }),
          existing: null,
        };
      }
      return cheatApi.save(currentDraft(), { sheetId, keepBoth, requestId: rid.current });
    },
    onSuccess: (out) => {
      if (out.status === "duplicate" && out.existing) {
        setDuplicate(out.existing);
        return;
      }
      finish(out.entry!, false);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const merge = useMutation({
    mutationFn: () => cheatApi.merge(duplicate!.id, currentDraft(), mergeRid.current),
    onSuccess: (e) => finish(e, true),
    onError: (e) => toast.error(errMsg(e)),
  });
  const confirmed = (topics.data ?? []).filter((t) => t.inventoryStatus === "confirmed");
  const canSave = title.trim().length > 0 && !isBlankHtml(body);
  const trySave = () => {
    if (canSave && !save.isPending && !duplicate) save.mutate(false);
  };
  const tryCancel = () => {
    if (dirty) setConfirmDiscard(true);
    else onCancel();
  };

  return (
    <form
      aria-label={entry ? `Edit ${entry.title}` : "New cheat-sheet entry"}
      className={cn(
        "flex flex-col gap-3",
        !bare && "rounded-lg border bg-surface p-4",
        !bare && (proposed ? "border-dashed border-accent-soft-border" : "border-line"),
      )}
      onSubmit={(e) => {
        e.preventDefault();
        trySave();
      }}
      onKeyDown={(e) => {
        if (matchesShortcut(e.nativeEvent, "mod+enter") || matchesShortcut(e.nativeEvent, "mod+s")) {
          e.preventDefault();
          e.stopPropagation();
          trySave();
        } else if (e.key === "Escape" && !duplicate) {
          e.preventDefault();
          e.stopPropagation();
          tryCancel();
        }
      }}
    >
      <UnsavedChangesGuard
        when={dirty && !save.isPending && !merge.isPending}
        what={title.trim() ? `“${title.trim()}”` : "This cheat-sheet entry"}
        canSave={canSave && !duplicate}
        cannotSaveReason={!title.trim() ? "it needs a title" : isBlankHtml(body) ? "it needs a body" : "resolve the duplicate first"}
        onSave={async () => {
          const out = await save.mutateAsync(false);
          if (out.status === "duplicate") throw new Error("duplicate needs a decision");
        }}
      />
      {(proposed || caption) && (
        <div className="flex flex-col gap-1">
          {proposed && draft && (
            <div className="flex items-center gap-2">
              <ProvenanceChip kind="proposed" label="Proposed — review before saving" />
              {draft.isDemo && <ProvenanceChip kind="demo" />}
              {bodyTouched && <ProvenanceChip kind="edited" />}
            </div>
          )}
          {caption && <p className="text-caption font-normal text-fg-tertiary">{caption}</p>}
        </div>
      )}
      <div className="grid grid-cols-[1fr_160px] gap-3">
        <Field label="Title" htmlFor={titleId}>
          <Input id={titleId} value={title} onChange={(e) => setTitle(e.target.value)} maxLength={300} autoFocus={!entry && !draft?.title} />
        </Field>
        <Field label="Category">
          <Select value={category} onChange={(e) => setCategory(e.target.value as CheatCategory)}>
            {CHEAT_CATEGORIES.map((c) => (
              <option key={c} value={c}>
                {CATEGORY_LABELS[c]}
              </option>
            ))}
          </Select>
        </Field>
      </div>
      <EntryEditor
        value={src.bodyHtml}
        onChange={setBody}
        onReady={setBaseline}
        ariaLabel="Entry text"
        autoFocus={!!entry || !!draft?.title}
      />
      <div className="grid grid-cols-2 gap-3">
        <Field label="Topic" optional>
          <Select value={topicId ?? ""} onChange={(e) => setTopicId(e.target.value || null)}>
            <option value="">No topic</option>
            {confirmed.map((t) => (
              <option key={t.id} value={t.id}>
                {t.title}
              </option>
            ))}
          </Select>
        </Field>
        <Field label="Sheet">
          <Select value={sheetId ?? ""} onChange={(e) => setSheetId(e.target.value || null)}>
            {sheets.map((s) => (
              <option key={s.id} value={s.id}>
                {s.isCourseSheet ? `${s.title} (whole course)` : s.title}
              </option>
            ))}
          </Select>
        </Field>
      </div>
      {duplicate ? (
        <DuplicatePrompt
          existing={duplicate}
          incomingHtml={body}
          busy={merge.isPending || save.isPending}
          onMerge={() => merge.mutate()}
          onKeepBoth={() => save.mutate(true)}
          onCancel={() => setDuplicate(null)}
        />
      ) : confirmDiscard ? (
        <div role="alert" className="flex items-center justify-end gap-2 rounded-md bg-inset px-3 py-2">
          <span className="mr-auto text-callout text-fg">Discard your changes?</span>
          <Button size="sm" variant="ghost" onClick={() => setConfirmDiscard(false)} autoFocus>
            Keep editing
          </Button>
          <Button size="sm" variant="destructive-ghost" onClick={onCancel}>
            Discard
          </Button>
        </div>
      ) : (
        <div className="flex items-center justify-end gap-2">
          <span className="mr-auto hidden text-caption font-normal text-fg-tertiary sm:inline">
            <Kbd>{shortcutLabel("mod+enter")}</Kbd> to save
          </span>
          <Button variant="ghost" onClick={tryCancel}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" icon={<Check />} loading={save.isPending} disabled={!canSave}>
            {saveLabel ?? (entry ? "Save" : "Save entry")}
          </Button>
        </div>
      )}
    </form>
  );
}

function blankFrom(e: CheatEntry): CheatDraft {
  return {
    courseId: e.courseId,
    chapterId: e.chapterId,
    topicId: e.topicId,
    category: e.category,
    title: e.title,
    bodyHtml: e.bodyHtml,
    sources: e.sources.map((s) => ({ documentVersionId: s.documentVersionId, chunkId: s.chunkId, pageIndex: s.pageIndex })),
    origin: e.origin,
    originQuestionId: e.originQuestionId,
    originAttemptId: e.originAttemptId,
    originMessageId: e.originMessageId,
    isDemo: e.isDemo,
    requiresPreview: false,
    provider: null,
  };
}
