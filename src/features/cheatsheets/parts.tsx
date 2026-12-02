import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Hourglass } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Input, Select } from "@/components/ui/field";
import { Banner, Badge, ProvenanceChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { isIpcError, requestId } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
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

/** Sanitized rich text in the reading serif (KaTeX math rendered). */
export function RichText({ html, compact, className }: { html: string; compact?: boolean; className?: string }) {
  const out = React.useMemo(() => renderRichHtml(html), [html]);
  return (
    <div
      className={cn("prose-reading [&_.math-block]:my-2 [&_.math-block]:block", compact && "text-body-lg leading-6", className)}
      // Sanitized by DOMPurify (renderRichHtml) on top of the backend allowlist sanitizer.
      dangerouslySetInnerHTML={{ __html: out }}
    />
  );
}

/** Provenance chips (DESIGN_SYSTEM §6.6): Generated / Edited / Demo / answer pending. */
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

/** Inline duplicate decision: Merge / Keep both / Cancel (spec §9). */
export function DuplicatePrompt({
  existing,
  onMerge,
  onKeepBoth,
  onCancel,
  busy,
}: {
  existing: CheatEntry;
  onMerge: () => void;
  onKeepBoth: () => void;
  onCancel: () => void;
  busy?: boolean;
}) {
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
          <Button size="sm" variant="primary" onClick={onMerge} loading={busy}>
            Merge
          </Button>
        </>
      }
    >
      “{existing.title}” has the same content. Merge adds anything new to it; Keep both saves a second entry.
    </Banner>
  );
}

/**
 * Create or edit an entry. Creating uses one request id per form instance, so a
 * double-click or retry can never create two records (T10).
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
  /** Inside a popover: no own border/padding (no card-in-card). */
  bare?: boolean;
  saveLabel?: string;
}) {
  const qc = useQueryClient();
  const topics = useQuery({ queryKey: qk.topics(courseId), queryFn: () => api.topics.list(courseId) });
  const src = entry ?? draft!;
  const [title, setTitle] = React.useState(src.title);
  const [category, setCategory] = React.useState<CheatCategory>(src.category);
  const [topicId, setTopicId] = React.useState<string | null>(src.topicId);
  const [body, setBody] = React.useState(src.bodyHtml);
  const [sheetId, setSheetId] = React.useState<string | null>(entry?.sheetId ?? defaultSheetId ?? sheets.find((s) => s.isCourseSheet)?.id ?? null);
  const [duplicate, setDuplicate] = React.useState<CheatEntry | null>(null);
  const rid = React.useRef(requestId());
  const mergeRid = React.useRef(requestId());
  const titleId = React.useId();

  const currentDraft = (): CheatDraft => ({ ...(draft ?? blankFrom(entry!)), title, category, topicId, bodyHtml: body });
  const invalidate = () => qc.invalidateQueries({ queryKey: cheatKeys.all });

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
      invalidate();
      toast.success(entry ? "Entry saved" : "Added to cheat sheet");
      onDone(out.entry!);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const merge = useMutation({
    mutationFn: () => cheatApi.merge(duplicate!.id, currentDraft(), mergeRid.current),
    onSuccess: (e) => {
      invalidate();
      toast.success("Merged into the existing entry");
      onDone(e);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const confirmed = (topics.data ?? []).filter((t) => t.inventoryStatus === "confirmed");
  const canSave = title.trim().length > 0 && !isBlankHtml(body);

  return (
    <form
      className={cn(
        "flex flex-col gap-3",
        !bare && "rounded-lg border bg-surface p-4",
        !bare && (proposed ? "border-dashed border-accent-soft-border" : "border-line"),
      )}
      onSubmit={(e) => {
        e.preventDefault();
        if (canSave) save.mutate(false);
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape" && !duplicate) {
          e.stopPropagation();
          onCancel();
        }
      }}
    >
      {proposed && draft && (
        <div className="flex items-center gap-2">
          <ProvenanceChip kind="proposed" label="Proposed — review before saving" />
          {draft.isDemo && <ProvenanceChip kind="demo" />}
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
      <EntryEditor value={src.bodyHtml} onChange={setBody} ariaLabel="Entry text" autoFocus={!!entry || !!draft?.title} />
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
          busy={merge.isPending || save.isPending}
          onMerge={() => merge.mutate()}
          onKeepBoth={() => save.mutate(true)}
          onCancel={() => setDuplicate(null)}
        />
      ) : (
        <div className="flex items-center justify-end gap-2">
          <Button variant="ghost" onClick={onCancel}>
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
