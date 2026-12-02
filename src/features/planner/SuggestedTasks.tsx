import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleDotDashed, Info, ListPlus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input, Textarea } from "@/components/ui/field";
import { EmptyState, Skeleton } from "@/components/ui/misc";
import { Inspector } from "@/components/ui/overlay";
import { CourseChip, ProvenanceChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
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

/**
 * Review-before-create list for suggested or AI-proposed tasks (spec §4, §10.2).
 * Proposals use the dashed "Proposed" treatment; nothing is created until "Add".
 */
export function SuggestionReview({ sets, onDone, compact }: { sets: SuggestionSet[]; onDone?: (created: number) => void; compact?: boolean }) {
  const tz = useTimezone();
  const qc = useQueryClient();
  const invalidate = useInvalidatePlanning();
  const all = React.useMemo(() => sets.flatMap((s) => s.items), [sets]);
  const [drafts, setDrafts] = React.useState<Record<string, Draft>>({});
  // A stable request id per review session makes a double click harmless (idempotent confirm).
  const [rid, setRid] = React.useState(requestId);
  React.useEffect(() => {
    setDrafts(Object.fromEntries(all.map((s) => [s.key, { checked: true, title: s.title, minutes: String(Math.round(s.estimateS / 60)) }])));
    setRid(requestId());
  }, [all]);

  const valid = (d: Draft | undefined) => !!d && d.title.trim().length > 0 && Number(d.minutes) >= 5 && Number(d.minutes) <= 1440;
  const chosen = all.filter((s) => drafts[s.key]?.checked);
  const invalid = chosen.filter((s) => !valid(drafts[s.key]));
  const totalS = chosen.reduce((n, s) => n + (Number(drafts[s.key]?.minutes) || 0) * 60, 0);

  const confirm = useMutation({
    mutationFn: () =>
      insightsApi.confirm(
        chosen.map((s) => {
          const d = drafts[s.key]!;
          // A prerequisite only applies if it is also being added.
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
      {sets.map((set) => (
        <section key={set.assessmentId ?? set.assignmentId ?? set.title} aria-label={`Suggestions for ${set.title}`}>
          <header className="mb-2 flex flex-wrap items-center gap-2">
            <CourseChip color={set.courseColor} code={set.courseCode} />
            <h3 className="text-callout font-semibold text-fg">{set.title}</h3>
            <span className="text-caption font-normal text-fg-tertiary">
              <DueText dueAt={set.dueAt} dateOnly={false} cutoffMinute={null} tz={tz} />
            </span>
            {set.items.some((i) => i.isDemo) && <ProvenanceChip kind="demo" className="ml-auto" />}
          </header>
          <ul className="flex flex-col gap-2">
            {set.items.map((s) => (
              <SuggestionRow key={s.key} s={s} d={drafts[s.key]} onChange={(d) => setDrafts((x) => ({ ...x, [s.key]: d }))} compact={compact} />
            ))}
          </ul>
          {set.notes.length > 0 && (
            <ul className="mt-2 flex flex-col gap-0.5">
              {set.notes.map((n) => (
                <li key={n} className="flex items-start gap-1.5 text-caption font-normal text-fg-tertiary">
                  <Info className="mt-0.5 size-3 shrink-0" aria-hidden />
                  {n}
                </li>
              ))}
            </ul>
          )}
        </section>
      ))}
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

function SuggestionRow({ s, d, onChange, compact }: { s: Suggestion; d: Draft | undefined; onChange: (d: Draft) => void; compact?: boolean }) {
  const id = React.useId();
  if (!d) return null;
  return (
    <li className="rounded-md border border-dashed border-accent-soft-border bg-accent-soft/40 p-2.5">
      <div className="flex items-start gap-2">
        <input
          id={id}
          type="checkbox"
          checked={d.checked}
          onChange={(e) => onChange({ ...d, checked: e.target.checked })}
          className="mt-2 size-4 shrink-0 accent-[var(--accent)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
          aria-label={`Add “${d.title}”`}
        />
        <div className="min-w-0 flex-1">
          <Textarea
            rows={2}
            value={d.title}
            onChange={(e) => onChange({ ...d, title: e.target.value.replace(/\n/g, " ") })}
            aria-label="Task title"
            disabled={!d.checked}
            className="min-h-0 resize-none px-2 py-1 text-callout leading-[1.35]"
          />
          <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-caption font-normal text-fg-tertiary">
            <span className="flex items-center gap-1 text-accent-text">
              <CircleDotDashed className="size-3" aria-hidden />
              {TYPE_LABEL[s.taskType] ?? s.taskType}
            </span>
            {s.rationale && <span>{s.rationale}</span>}
            {!compact && s.completionCriteria && <span className="min-w-0 truncate">Done when: {s.completionCriteria}</span>}
          </div>
        </div>
        <label className="flex shrink-0 items-center gap-1.5 text-caption text-fg-secondary">
          <Input
            inputSize="sm"
            inputMode="numeric"
            value={d.minutes}
            onChange={(e) => onChange({ ...d, minutes: e.target.value.replace(/[^0-9]/g, "") })}
            className="w-16 text-right tabular-nums"
            aria-label="Estimated minutes"
            disabled={!d.checked}
          />
          min
        </label>
      </div>
    </li>
  );
}

/** Planner inspector listing suggestions for every upcoming assessment. */
export function SuggestionsInspector({ onClose }: { onClose: () => void }) {
  const q = useQuery({ queryKey: insightKeys.suggestions(null), queryFn: () => insightsApi.suggestions(null) });
  return (
    <Inspector title="Suggested study tasks" onClose={onClose}>
      <p className="mb-4 text-callout text-fg-secondary">
        Based on each upcoming assessment's scope: chapters you haven't read and topics that aren't mastered yet. Edit or untick anything, then add the rest. Estimates are starting points, not
        predictions.
      </p>
      {q.isLoading ? (
        <Skeleton className="h-40" />
      ) : (q.data?.length ?? 0) === 0 ? (
        <EmptyState icon={ListPlus} title="Nothing to suggest" className="pt-6">
          Every upcoming assessment's chapters and weak topics already have tasks.
        </EmptyState>
      ) : (
        <SuggestionReview sets={q.data!} compact onDone={(n) => n > 0 && onClose()} />
      )}
    </Inspector>
  );
}
