import * as React from "react";
import { CircleCheck, CircleMinus, CircleX, ChevronDown, Info, LifeBuoy, RotateCcw, Scale } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Input, Textarea } from "@/components/ui/field";
import { InlineNote, ProvenanceChip, StatusChip } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { ATTEMPT_LABELS, type AttemptResult, type ChoiceView, type RubricResultView, type TopicRef } from "@/lib/ipc/practice";
import { MASTERY } from "@/components/ui/status";

const DEMO_ROW_NOTE = "Demo grading: compares key words in your answer with the rubric. It is not a real assessment.";
import { SourceChip } from "@/features/documents/SourceChip";
import { MathParagraphs, MathText } from "./MathText";
import { effectiveScore, formatPoints } from "./practiceState";

const VERDICT = {
  awarded: { Icon: CircleCheck, label: "Awarded", cls: "text-success-fg" },
  partial: { Icon: CircleMinus, label: "Partial", cls: "text-warning-fg" },
  missing: { Icon: CircleX, label: "Missing", cls: "text-danger-fg" },
} as const;

function RubricRow({ r, demo }: { r: RubricResultView; demo: boolean }) {
  const v = VERDICT[r.verdict];
  const shown = r.correctedPoints ?? r.awardedPoints;
  return (
    <li className="flex gap-3 py-3 first:pt-0 last:pb-0">
      <v.Icon className={cn("mt-0.5 size-5 shrink-0", v.cls)} aria-hidden />
      <div className="min-w-0 flex-1">
        <div className="flex items-start justify-between gap-4">
          <p className="text-body font-medium text-fg">
            <MathText text={r.expected} />
          </p>
          <p className="shrink-0 text-callout tabular-nums text-fg">
            {formatPoints(shown)} / {formatPoints(r.points)} <span className="text-caption font-normal text-fg-tertiary">· {v.label}</span>
            {r.correctedPoints !== null && <span className="block text-right text-caption font-normal text-fg-tertiary">graded {formatPoints(r.awardedPoints)}</span>}
          </p>
        </div>
        {r.evidenceFromAnswer.trim() && (
          <blockquote className="mt-1.5 border-l-2 border-line-strong bg-inset px-3 py-1.5 text-body text-fg-secondary">“{r.evidenceFromAnswer}”</blockquote>
        )}
        {r.explanation.trim() && !(demo && r.explanation === DEMO_ROW_NOTE) && <p className="mt-1 text-body text-fg-secondary">{r.explanation}</p>}
      </div>
    </li>
  );
}

function DisputeForm({ result, onSubmit, onCancel, busy }: { result: AttemptResult; onSubmit: (reason: string, o: { rubricItemId: string; points: number }[]) => void; onCancel: () => void; busy: boolean }) {
  const [reason, setReason] = React.useState("");
  const [pts, setPts] = React.useState<Record<string, string>>(() =>
    Object.fromEntries(result.evaluation.rubricResults.map((r) => [r.rubricItemId, formatPoints(r.correctedPoints ?? r.awardedPoints)])),
  );
  const invalid = result.evaluation.rubricResults.some((r) => {
    const n = Number(pts[r.rubricItemId]);
    return !Number.isFinite(n) || n < 0 || n > r.points;
  });
  return (
    <form
      className="mt-4 flex flex-col gap-3 rounded-md bg-inset p-4"
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit(
          reason,
          result.evaluation.rubricResults.map((r) => ({ rubricItemId: r.rubricItemId, points: Number(pts[r.rubricItemId]) })),
        );
      }}
    >
      <p className="text-callout text-fg-secondary">Correct the points per rubric item. The original grade stays on record next to your correction.</p>
      <ul className="flex flex-col gap-2">
        {result.evaluation.rubricResults.map((r) => (
          <li key={r.rubricItemId} className="flex items-center gap-3">
            <span className="min-w-0 flex-1 truncate text-callout text-fg" title={r.expected}>
              {r.expected}
            </span>
            <Input
              inputSize="sm"
              className="w-16 text-right tabular-nums"
              aria-label={`Points for “${r.expected}”, out of ${r.points}`}
              value={pts[r.rubricItemId] ?? ""}
              onChange={(e) => setPts({ ...pts, [r.rubricItemId]: e.target.value })}
            />
            <span className="w-10 text-caption tabular-nums text-fg-tertiary">/ {formatPoints(r.points)}</span>
          </li>
        ))}
      </ul>
      <Field label="Why should the grade change?" htmlFor="dispute-reason">
        <Textarea id="dispute-reason" rows={2} value={reason} onChange={(e) => setReason(e.target.value)} placeholder="e.g. I explained the tax shield in my second sentence." />
      </Field>
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" disabled={!reason.trim() || invalid} loading={busy}>
          Save correction
        </Button>
      </div>
    </form>
  );
}

export function FeedbackPanel({
  result,
  maxPoints,
  choices,
  onFollowUp,
  onTryAgain,
  onDispute,
  disputeBusy,
  followUpBusy,
  isFollowUp,
  topics,
}: {
  topics: TopicRef[];
  result: AttemptResult;
  maxPoints: number;
  choices: ChoiceView[];
  onFollowUp: () => void;
  onTryAgain: () => void;
  onDispute: (reason: string, overrides: { rubricItemId: string; points: number }[]) => void;
  disputeBusy: boolean;
  followUpBusy: boolean;
  isFollowUp: boolean;
}) {
  const headingRef = React.useRef<HTMLHeadingElement>(null);
  const [disputing, setDisputing] = React.useState(false);
  const [showOriginal, setShowOriginal] = React.useState(false);
  const a = result.attempt;
  const ev = result.evaluation;
  const score = effectiveScore(a) ?? 0;
  const corrected = a.correctedScore !== null;
  const anyMissing = ev.rubricResults.some((r) => r.verdict !== "awarded");

  React.useEffect(() => {
    const h = headingRef.current;
    if (!h) return;
    h.focus({ preventScroll: true });
    // Scroll only the practice column (scrollIntoView would also scroll the window chrome).
    const scroller = h.closest<HTMLElement>("[data-practice-scroll]");
    if (scroller) {
      const anchor = h.closest("section") ?? h;
      const top = anchor.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop - 12;
      scroller.scrollTo({ top, behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
    }
  }, [a.id]);

  const correctChoices = choices.filter((c) => ev.correctChoiceIds.includes(c.id));

  return (
    <section aria-label="Feedback" className="rounded-lg border border-line bg-surface px-7 py-6">
      <div className="flex flex-wrap items-baseline gap-3">
        <h2 ref={headingRef} tabIndex={-1} className="font-display text-stat tabular-nums text-fg focus:outline-none focus-visible:outline-none">
          {formatPoints(score)} <span className="text-title-3 font-semibold text-fg-secondary">/ {formatPoints(maxPoints)} pts</span>
        </h2>
        {a.independent && <StatusChip status={result.questionStatus} className="self-center" />}
        <ProvenanceChip kind={a.independent ? "independent" : "assisted"} label={ATTEMPT_LABELS[a.attemptType]} className="self-center" />
        {ev.isDemo && <ProvenanceChip kind="demo" label="Demo grading" className="self-center" />}
        {!ev.isDemo && ev.provider === "chatgpt_plan" && <ProvenanceChip kind="generated" label={ev.model ?? "Graded by ChatGPT"} className="self-center" />}
      </div>
      {corrected && (
        <div className="mt-2">
          <button type="button" onClick={() => setShowOriginal((s) => !s)} className="flex items-center gap-1 text-caption text-fg-secondary hover:text-fg [cursor:pointer]" aria-expanded={showOriginal}>
            <Scale className="size-3" aria-hidden /> Grade corrected by you · {formatPoints(score)} / {formatPoints(maxPoints)}
            <ChevronDown className={cn("size-3 transition-transform", showOriginal && "rotate-180")} aria-hidden />
          </button>
          {showOriginal && (
            <p className="mt-1 text-caption font-normal text-fg-tertiary">
              Original grade {formatPoints(a.score ?? 0)} / {formatPoints(maxPoints)}. Your reason: “{a.correctionReason}”
            </p>
          )}
        </div>
      )}
      {a.independent ? (
        topics.length > 0 && (
          <p className="mt-2 text-caption font-normal text-fg-tertiary">
            This question: {MASTERY[result.questionStatus].label}
            {topics.map((t) => ` · Topic “${t.title}”: ${t.ambiguous && t.status === "not_tested" ? "Ambiguous" : MASTERY[t.status].label}`).join("")}
          </p>
        )
      ) : (
        <InlineNote tone="warning" className="mt-2">
          Assisted attempts don't change mastery.
          {topics.length > 0 && ` ${topics.map((t) => `“${t.title}” stays ${MASTERY[t.status].label}`).join("; ")}.`}
        </InlineNote>
      )}
      {ev.isDemo && <p className="mt-2 text-caption font-normal text-fg-tertiary">{DEMO_ROW_NOTE}</p>}
      {ev.confidence === "low" && !ev.isDemo && (
        <p className="mt-2 flex items-center gap-1.5 text-caption font-normal text-info-fg">
          <Info className="size-3" aria-hidden /> Grader confidence: low — check the rubric and correct the grade if needed.
        </p>
      )}
      {ev.feedback && <p className="mt-3 text-body text-fg-secondary">{ev.feedback}</p>}

      <div className="mt-5 border-t border-line-subtle pt-5">
        <h3 className="text-title-3 text-fg">Rubric</h3>
        <ul className="mt-3 divide-y divide-line-subtle">
          {ev.rubricResults.map((r) => (
            <RubricRow key={r.rubricItemId} r={r} demo={ev.isDemo} />
          ))}
        </ul>
        {ev.missingElements.length > 0 && (
          <>
            <h4 className="mt-4 text-callout font-semibold text-fg">Also missing</h4>
            <ul className="mt-1 list-disc pl-5 text-body text-fg-secondary">
              {ev.missingElements.map((m, i) => (
                <li key={i}>{m}</li>
              ))}
            </ul>
          </>
        )}
      </div>

      <div className="mt-5 flex flex-col gap-4 border-t border-line-subtle pt-5">
        <div>
          <h3 className="text-title-3 text-fg">Correct answer</h3>
          {correctChoices.length > 0 ? (
            <ul className="mt-2 flex flex-col gap-1 font-serif text-reading text-fg">
              {correctChoices.map((c) => (
                <li key={c.id}>
                  <span className="mr-2 font-mono text-caption text-fg-tertiary">{c.key}</span>
                  <MathText text={c.text} />
                </li>
              ))}
            </ul>
          ) : (
            <MathParagraphs text={ev.correctAnswer || "—"} className="mt-2 font-serif text-reading text-fg" />
          )}
        </div>
        {ev.simpleExplanation.trim() && (
          <div>
            <h3 className="text-callout font-semibold text-fg">In simple terms</h3>
            <MathParagraphs text={ev.simpleExplanation} className="mt-1 text-body-lg text-fg-secondary" />
          </div>
        )}
        {ev.example && (
          <div>
            <h3 className="text-callout font-semibold text-fg">Example</h3>
            <MathParagraphs text={ev.example} className="mt-1 rounded-md bg-inset px-4 py-3 text-body-lg text-fg-secondary" />
          </div>
        )}
        {ev.sources.length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-caption text-fg-tertiary">Sources</span>
            {ev.sources.map((s, i) => (
              <SourceChip key={`${s.chunkId}-${i}`} documentName={s.documentName} pageLabel={s.pageLabel} versionId={s.documentVersionId} pageIndex={s.pageIndex} chunkId={s.chunkId} available={s.available} />
            ))}
          </div>
        )}
      </div>

      <div className="mt-5 border-t border-line-subtle pt-5">
        {anyMissing && ev.suggestedFollowUp && !isFollowUp && (
          <p className="mb-3 text-body text-fg-secondary">
            <span className="font-medium text-fg">Suggested next:</span> {ev.suggestedFollowUp}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          {anyMissing && !isFollowUp && (
            <Button variant="secondary" icon={<LifeBuoy />} onClick={onFollowUp} loading={followUpBusy}>
              Answer follow-up
            </Button>
          )}
          <Button variant="ghost" icon={<RotateCcw />} onClick={onTryAgain}>
            Try again
          </Button>
          <span className="sr-only">Trying again right after feedback counts as an immediate correction, not an independent answer.</span>
          {!disputing && (
            <Button variant="ghost" icon={<Scale />} className="ml-auto" onClick={() => setDisputing(true)}>
              Dispute grade
            </Button>
          )}
        </div>
        {disputing && (
          <DisputeForm
            result={result}
            busy={disputeBusy}
            onCancel={() => setDisputing(false)}
            onSubmit={(reason, o) => {
              onDispute(reason, o);
              setDisputing(false);
            }}
          />
        )}
      </div>
    </section>
  );
}
