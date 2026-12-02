import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleDotDashed, Info, ListPlus, Pencil, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input, Textarea } from "@/components/ui/field";
import { EmptyState, Skeleton } from "@/components/ui/misc";
import { Inspector } from "@/components/ui/overlay";
import { CourseChip, ProvenanceChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { insightKeys, insightsApi, toConfirmItem, type Suggestion, type SuggestionSet } from "@/lib/ipc/insights";
import { requestId } from "@/lib/ipc/client";
import { formatDuration, plural } from "@/lib/format";
import { useTimezone } from "@/app/appStore";
import { DueText, errMsg, useInvalidatePlanning } from "./shared";

const TYPE_LABEL: Record<string, string> = {
  reading: "Reading",
  active_recall: "Active recall",
  review: "Review",
  practice: "Practice",
  writing: "Writing",
  research: "Research",
  mock: "Mock exam",
  final_review: "Final review",
  other: "Other",
};

interface Draft {
  checked: boolean;
  title: string;
  minutes: string;
}

const validDraft = (d: Draft | undefined) => !!d && d.title.trim().length > 0 && Number(d.minutes) >= 5 && Number(d.minutes) <= 1440;

/** Group a set's suggestions by chapter (title prefix "Ch N Name"), keeping their order. */
export function groupByChapter(items: Suggestion[]): { key: string; label: string; items: Suggestion[] }[] {
  const groups: { key: string; label: string; items: Suggestion[] }[] = [];
  for (const s of items) {
    const key = s.chapterId ?? "none";
    let g = groups.find((x) => x.key === key);
    if (!g) {
      const m = /^(Ch \d+ .+?) — /.exec(s.title);
      g = { key, label: m?.[1] ?? (s.chapterId ? "Chapter" : "Other tasks"), items: [] };
      groups.push(g);
    }
    g.items.push(s);
  }
  return groups;
}

/** Feasibility line for one assessment: chosen work vs free study time before its deadline. */
export function feasibility(chosenS: number, availableS: number): { tone: "ok" | "short"; text: string } {
  if (chosenS <= availableS) return { tone: "ok", text: `${formatDuration(chosenS)} of about ${formatDuration(availableS)} free before the deadline` };
  return { tone: "short", text: `${formatDuration(chosenS)} — about ${formatDuration(chosenS - availableS)} more than the free time before the deadline` };
}

/**
 * Review-before-create list for suggested or AI-proposed tasks (spec §4, §10.2).
 * One dashed container per assessment (proposal cue), chapter groups with a
 * tri-state checkbox, read-only rows that become editable on demand.
 */
export function SuggestionReview({ sets, onDone }: { sets: SuggestionSet[]; onDone?: (created: number) => void; compact?: boolean }) {
  const tz = useTimezone();
  const qc = useQueryClient();
  const invalidate = useInvalidatePlanning();
  const all = React.useMemo(() => sets.flatMap((s) => s.items), [sets]);
  const [drafts, setDrafts] = React.useState<Record<string, Draft>>({});
  const [editing, setEditing] = React.useState<string | null>(null);
  // A stable request id per review session makes a double click harmless (idempotent confirm).
  const [rid, setRid] = React.useState(requestId);
  React.useEffect(() => {
    setDrafts(Object.fromEntries(all.map((s) => [s.key, { checked: true, title: s.title, minutes: String(Math.round(s.estimateS / 60)) }])));
    setRid(requestId());
  }, [all]);
  const setMany = (keys: string[], checked: boolean) => setDrafts((x) => ({ ...x, ...Object.fromEntries(keys.map((k) => [k, { ...x[k]!, checked }])) }));

  const chosen = all.filter((s) => drafts[s.key]?.checked);
  const invalid = chosen.filter((s) => !validDraft(drafts[s.key]));
  const secondsOf = (s: Suggestion) => (Number(drafts[s.key]?.minutes) || 0) * 60;
  const totalS = chosen.reduce((n, s) => n + secondsOf(s), 0);

  const confirm = useMutation({
    mutationFn: () =>
      insightsApi.confirm(
        chosen.map((s) => {
          const d = drafts[s.key]!;
          const keepPrereq = s.prerequisiteKey && drafts[s.prerequisiteKey]?.checked ? s.prerequisiteKey : null;
          return { ...toConfirmItem(s, { title: d.title.trim(), estimateS: Number(d.minutes) * 60 }), prerequisiteKey: keepPrereq };
        }),
        rid,
      ),
    onSuccess: (r) => {
      invalidate();
      qc.invalidateQueries({ queryKey: ["insights"] });
      const n = r.createdTaskIds.length;
      toast.success(n > 0 ? `Added ${plural(n, "task")} — generate a plan to schedule them` : "Those tasks already exist");
      onDone?.(n);
    },
    onError: (e) => toast.error(errMsg(e)),
  });

  if (all.length === 0) return null;
  return (
    <div className="flex flex-col gap-5">
      {sets.map((set) => {
        const setChosenS = set.items.filter((s) => drafts[s.key]?.checked).reduce((n, s) => n + secondsOf(s), 0);
        const f = feasibility(setChosenS, set.availableBeforeS);
        return (
          <section
            key={set.assessmentId ?? set.assignmentId ?? set.title}
            aria-label={`Suggestions for ${set.title}`}
            className="rounded-lg border border-dashed border-accent-soft-border"
          >
            <header className="flex flex-wrap items-center gap-2 px-3 pt-3">
              <CourseChip color={set.courseColor} code={set.courseCode} />
              <h3 className="text-callout font-semibold text-fg">{set.title}</h3>
              <span className="text-caption font-normal text-fg-tertiary">
                <DueText dueAt={set.dueAt} dateOnly={false} cutoffMinute={null} tz={tz} />
              </span>
              {set.items.some((i) => i.isDemo) && <ProvenanceChip kind="demo" className="ml-auto" />}
            </header>
            <p className={cn("flex items-center gap-1.5 px-3 pt-1 text-caption font-normal", f.tone === "short" ? "text-warning-fg" : "text-fg-tertiary")}>
              {f.tone === "short" && <TriangleAlert className="size-3 shrink-0" aria-hidden />}
              {f.text}. Other open work also uses this time.
            </p>
            {groupByChapter(set.items).map((g) => {
              const keys = g.items.map((s) => s.key);
              const n = keys.filter((k) => drafts[k]?.checked).length;
              const groupS = g.items.filter((s) => drafts[s.key]?.checked).reduce((x, s) => x + secondsOf(s), 0);
              return (
                <div key={g.key} className="mt-2">
                  <label className="flex items-center gap-2 bg-inset/60 px-3 py-1.5 text-caption text-fg-secondary">
                    <input
                      type="checkbox"
                      checked={n === keys.length}
                      ref={(el) => {
                        if (el) el.indeterminate = n > 0 && n < keys.length;
                      }}
                      onChange={(e) => setMany(keys, e.target.checked)}
                      className="size-4 accent-[var(--accent)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
                      aria-label={`Select all in ${g.label}`}
                    />
                    <span className="font-medium text-fg">{g.label}</span>
                    <span className="tabular-nums">
                      · {plural(n, "task")} · {formatDuration(groupS)}
                    </span>
                  </label>
                  <ul>
                    {g.items.map((s, i) => (
                      <SuggestionRow
                        key={s.key}
                        s={s}
                        d={drafts[s.key]}
                        first={i === 0}
                        editing={editing === s.key}
                        onEdit={(v) => setEditing(v ? s.key : null)}
                        onChange={(d) => setDrafts((x) => ({ ...x, [s.key]: d }))}
                      />
                    ))}
                  </ul>
                </div>
              );
            })}
            {set.notes.length > 0 && (
              <ul className="flex flex-col gap-0.5 border-t border-line-subtle px-3 py-2">
                {set.notes.map((n) => (
                  <li key={n} className="flex items-start gap-1.5 text-caption font-normal text-fg-tertiary">
                    <Info className="mt-0.5 size-3 shrink-0" aria-hidden />
                    {n}
                  </li>
                ))}
              </ul>
            )}
          </section>
        );
      })}
      <div className="sticky -bottom-4 -mx-4 -mb-4 flex items-center justify-between gap-3 border-t border-line-subtle bg-surface px-4 py-3">
        <p className="text-caption font-normal text-fg-secondary">
          {chosen.length > 0 ? `${plural(chosen.length, "task")} · ${formatDuration(totalS)} estimated` : "Nothing selected"}
          {invalid.length > 0 && <span className="text-danger-fg"> · fix {plural(invalid.length, "estimate")} (5 min – 24 h)</span>}
        </p>
        <Button variant="primary" icon={<ListPlus />} disabled={chosen.length === 0 || invalid.length > 0} loading={confirm.isPending} onClick={() => confirm.mutate()}>
          Add {chosen.length > 0 ? plural(chosen.length, "task") : "tasks"}
        </Button>
      </div>
    </div>
  );
}

function SuggestionRow({
  s,
  d,
  first,
  editing,
  onEdit,
  onChange,
}: {
  s: Suggestion;
  d: Draft | undefined;
  first: boolean;
  editing: boolean;
  onEdit: (v: boolean) => void;
  onChange: (d: Draft) => void;
}) {
  const id = React.useId();
  const [snapshot, setSnapshot] = React.useState<Draft | null>(null);
  if (!d) return null;
  const startEdit = () => {
    setSnapshot(d);
    onEdit(true);
  };
  const finish = (keep: boolean) => {
    if (!keep && snapshot) onChange(snapshot);
    onEdit(false);
  };
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Enter") {
      e.preventDefault();
      finish(true);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      finish(false);
    }
  };
  const meta = [TYPE_LABEL[s.taskType] ?? s.taskType, s.rationale].filter(Boolean).join(" · ");
  const rest = d.title.replace(/^Ch \d+ .+? — /, "");
  const shortTitle = rest.charAt(0).toUpperCase() + rest.slice(1);
  return (
    <li className={cn("flex items-start gap-2 px-3 py-2", !first && "border-t border-line-subtle", !d.checked && "opacity-60")}>
      <input
        id={id}
        type="checkbox"
        checked={d.checked}
        onChange={(e) => onChange({ ...d, checked: e.target.checked })}
        className="mt-0.5 size-4 shrink-0 accent-[var(--accent)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
        aria-label={`Add “${d.title}”`}
      />
      <div className="min-w-0 flex-1">
        {editing ? (
          <Textarea
            rows={2}
            autoFocus
            value={d.title}
            onChange={(e) => onChange({ ...d, title: e.target.value.replace(/\n/g, " ") })}
            onKeyDown={onKey}
            aria-label="Task title"
            className="min-h-0 resize-none px-2 py-1 text-callout leading-[1.35]"
          />
        ) : (
          <button type="button" onClick={startEdit} className="text-left text-body text-fg hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus" title="Edit title">
            {shortTitle}
          </button>
        )}
        <p className="mt-0.5 flex items-center gap-1 text-caption font-normal text-fg-tertiary">
          <CircleDotDashed className="size-3 shrink-0" aria-hidden />
          {meta}
        </p>
      </div>
      {editing ? (
        <label className="flex shrink-0 items-center gap-1.5 text-caption text-fg-secondary">
          <Input
            inputSize="sm"
            inputMode="numeric"
            value={d.minutes}
            onChange={(e) => onChange({ ...d, minutes: e.target.value.replace(/[^0-9]/g, "") })}
            onKeyDown={onKey}
            className="w-16 text-right tabular-nums"
            aria-label="Estimated minutes"
          />
          min
        </label>
      ) : (
        <span className={cn("shrink-0 pt-0.5 text-callout tabular-nums", validDraft(d) ? "text-fg-secondary" : "text-danger-fg")}>{formatDuration(Number(d.minutes) * 60)}</span>
      )}
      {!editing && (
        <Button size="icon-sm" variant="ghost" aria-label={`Edit “${d.title}”`} onClick={startEdit}>
          <Pencil />
        </Button>
      )}
    </li>
  );
}

/** Planner inspector listing suggestions for every upcoming assessment. */
export function SuggestionsInspector({ onClose }: { onClose: () => void }) {
  const q = useQuery({ queryKey: insightKeys.suggestions(null), queryFn: () => insightsApi.suggestions(null) });
  return (
    <Inspector title="Suggested study tasks" onClose={onClose}>
      <p className="mb-4 text-callout text-fg-secondary">
        Based on each upcoming assessment's scope: chapters you haven't read and topics that aren't mastered yet. Untick or edit anything, then add the rest. Estimates are starting points, not
        predictions.
      </p>
      {q.isLoading ? (
        <Skeleton className="h-40" />
      ) : (q.data?.length ?? 0) === 0 ? (
        <EmptyState icon={ListPlus} title="Nothing to suggest" className="pt-6">
          Every upcoming assessment's chapters and weak topics already have tasks.
        </EmptyState>
      ) : (
        <SuggestionReview sets={q.data!} onDone={(n) => n > 0 && onClose()} />
      )}
    </Inspector>
  );
}
