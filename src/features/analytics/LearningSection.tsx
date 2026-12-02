import * as React from "react";
import { Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { ChartNoAxesColumn } from "lucide-react";
import { Card, CardHeader, EmptyState, ErrorState, Skeleton } from "@/components/ui/misc";
import { MASTERY, StatusChip } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { distributePercents, formatDuration, percent, plural } from "@/lib/format";
import { insightKeys, insightsApi, type Accuracy, type LearningAnalytics } from "@/lib/ipc/insights";
import type { MasteryStatus, StatusCounts } from "@/lib/ipc/types";
import { ViewToggle } from "./charts";

const ORDER: { key: keyof StatusCounts; status: MasteryStatus; solid: string }[] = [
  { key: "relearn", status: "relearn", solid: "bg-status-relearn-solid" },
  { key: "redo", status: "redo", solid: "bg-status-redo-solid" },
  { key: "masteredRevisit", status: "mastered_revisit", solid: "bg-status-revisit-solid" },
  { key: "mastered", status: "mastered", solid: "bg-status-mastered-solid" },
  { key: "notTested", status: "not_tested", solid: "bg-status-not-tested-solid hatch-busy" },
];

export function accuracyText(a: Accuracy): string {
  return a.ratio === null ? "N/A" : `${Math.round(a.ratio * 100)}%`;
}

function points(n: number) {
  return Number.isInteger(n) ? String(n) : n.toFixed(1);
}

function Tile({ label, value, sub }: { label: string; value: string; sub: string }) {
  return (
    <div className="rounded-lg border border-line bg-surface px-4 py-3">
      <p className="text-caption text-fg-secondary">{label}</p>
      <p className={cn("mt-0.5 font-display text-stat tabular-nums", value === "N/A" ? "text-fg-tertiary" : "text-fg")}>{value}</p>
      <p className="text-caption font-normal text-fg-tertiary">{sub}</p>
    </div>
  );
}

function MasteryCard({ la }: { la: LearningAnalytics }) {
  const [table, setTable] = React.useState(false);
  const total = la.confirmedTopics;
  const counts = ORDER.map((o) => la.mastery[o.key]);
  const pcts = distributePercents(counts);
  return (
    <Card>
      <CardHeader title="Mastery of confirmed in-scope topics" actions={total > 0 ? <ViewToggle table={table} onChange={setTable} label="mastery" /> : undefined} />
      <div className="p-5">
        {total === 0 ? (
          <p className="text-callout text-fg-secondary">No confirmed in-scope topics yet, so coverage and mastery are N/A. Confirm the topic inventory in a course's Chapters &amp; Materials.</p>
        ) : table ? (
          <table className="w-full text-callout">
            <caption className="sr-only">Topics by mastery status</caption>
            <thead>
              <tr className="text-left text-caption text-fg-tertiary">
                <th className="pb-1 font-medium">Status</th>
                <th className="pb-1 text-right font-medium">Topics</th>
                <th className="pb-1 text-right font-medium">Share</th>
              </tr>
            </thead>
            <tbody>
              {ORDER.map((o, i) => (
                <tr key={o.key} className="h-8 border-t border-line-subtle">
                  <td>
                    <StatusChip status={o.status} />
                  </td>
                  <td className="text-right tabular-nums">{counts[i]}</td>
                  <td className="text-right tabular-nums text-fg-tertiary">{pcts[i]}%</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : (
          <>
            <div className="flex h-3 w-full gap-0.5 overflow-hidden rounded-pill" role="img" aria-label={ORDER.map((o, i) => `${MASTERY[o.status].label} ${counts[i]}`).join(", ")}>
              {ORDER.filter((_, i) => counts[i]! > 0).map((o) => (
                <div key={o.key} className={o.solid} style={{ width: `${(la.mastery[o.key] / total) * 100}%` }} />
              ))}
            </div>
            <ul className="mt-3 flex flex-wrap gap-x-4 gap-y-2">
              {ORDER.map((o, i) => (
                <li key={o.key} className={cn("flex items-center gap-1.5 text-caption text-fg-secondary", counts[i] === 0 && "opacity-60")}>
                  <StatusChip status={o.status} />
                  <span className="tabular-nums text-fg">{counts[i]}</span>
                </li>
              ))}
            </ul>
          </>
        )}
        {la.unearnedTopics > 0 && (
          <p className="mt-3 text-caption font-normal text-fg-tertiary">
            {plural(la.unearnedTopics, "status", "statuses")} {la.unearnedTopics === 1 ? "was" : "were"} set without graded answers (by you or from prior progress), not earned in practice.
          </p>
        )}
        {la.ambiguousTopics > 0 && (
          <p className="mt-3 text-caption font-normal text-fg-tertiary">
            {plural(la.ambiguousTopics, "topic")} marked ambiguous: a multi-topic answer couldn't be attributed to them, so their status is unchanged.
          </p>
        )}
      </div>
    </Card>
  );
}

function RevisionCard({ la, courseId }: { la: LearningAnalytics; courseId: string | null }) {
  const b = la.backlog;
  const rows: [string, number][] = [
    ["Overdue by more than a day", b.overdue],
    ["Due today", b.dueToday],
    ["Due in the next 7 days", b.next7Days],
    ["Later", b.later],
    ["No due date (flagged)", b.undated],
  ];
  return (
    <Card>
      <CardHeader title="Revision backlog" />
      <div className="p-5">
        {b.open === 0 ? (
          <p className="text-callout text-fg-secondary">Nothing waiting for revision.</p>
        ) : (
          <>
            <dl className="grid grid-cols-[1fr_auto] gap-y-1.5 text-callout">
              {rows.map(([k, v]) => (
                <React.Fragment key={k}>
                  <dt className={cn("text-fg-secondary", v === 0 && "text-fg-tertiary")}>{k}</dt>
                  <dd className={cn("text-right tabular-nums", v === 0 ? "text-fg-tertiary" : "text-fg")}>{v}</dd>
                </React.Fragment>
              ))}
              <dt className="border-t border-line-subtle pt-1.5 font-medium text-fg">Open items</dt>
              <dd className="border-t border-line-subtle pt-1.5 text-right font-medium tabular-nums text-fg">{b.open}</dd>
            </dl>
            <p className="mt-3 text-caption font-normal text-fg-tertiary">
              About {formatDuration(b.open * la.revision.minutesPerItem * 60)} of review at {la.revision.minutesPerItem} min per item — the planner schedules due items as review tasks.{" "}
              <Link to={courseId ? `/courses/${courseId}/revision` : "/revision"} className="text-accent-text hover:underline [cursor:pointer]">
                Open revision
              </Link>
            </p>
          </>
        )}
      </div>
    </Card>
  );
}

function ChapterTable({ la }: { la: LearningAnalytics }) {
  if (la.chapters.length === 0) return null;
  return (
    <Card>
      <CardHeader title="By chapter" />
      <div className="overflow-x-auto p-5">
        <table className="w-full text-callout">
          <caption className="sr-only">Coverage, mastery and accuracy by chapter</caption>
          <thead>
            <tr className="text-left text-caption text-fg-tertiary">
              <th className="pb-2 font-medium">Chapter</th>
              <th className="pb-2 text-right font-medium">Coverage</th>
              <th className="pb-2 text-right font-medium">Mastery</th>
              <th className="pb-2 text-right font-medium">First independent</th>
              <th className="pb-2 text-right font-medium">Latest independent</th>
            </tr>
          </thead>
          <tbody>
            {la.chapters.map((c) => (
              <tr key={c.chapterId} className="h-9 border-t border-line-subtle">
                <td className="max-w-64 truncate pr-3 text-fg">
                  <span className="mr-2 text-caption tabular-nums text-fg-tertiary">{c.number}</span>
                  {c.name}
                </td>
                <td className="text-right tabular-nums" title={`${c.assessedTopics} of ${c.confirmedTopics} topics assessed`}>
                  {percent(c.assessedTopics, c.confirmedTopics)}
                </td>
                <td className="text-right tabular-nums" title={`${c.masteredTopics} of ${c.confirmedTopics} topics mastered`}>
                  {percent(c.masteredTopics, c.confirmedTopics)}
                </td>
                <td className={cn("text-right tabular-nums", c.firstIndependent.ratio === null && "text-fg-tertiary")}>{accuracyText(c.firstIndependent)}</td>
                <td className={cn("text-right tabular-nums", c.latestIndependent.ratio === null && "text-fg-tertiary")}>{accuracyText(c.latestIndependent)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </Card>
  );
}

/** Learning analytics (spec §13). Every figure states its denominator; no denominator → N/A. */
export function LearningSection({ courseId }: { courseId: string | null }) {
  const q = useQuery({ queryKey: insightKeys.learning(courseId), queryFn: () => insightsApi.learning(courseId) });
  if (q.isError) return <ErrorState error={q.error} onRetry={() => q.refetch()} className="pt-6" />;
  if (!q.data) return <Skeleton className="h-48" />;
  const la = q.data;
  const nothing = la.questionCount === 0 && la.confirmedTopics === 0 && la.revision.openItems === 0;
  return (
    <section aria-labelledby={`learning-${courseId ?? "all"}`} className="flex flex-col gap-4">
      <div className="flex items-baseline justify-between gap-3">
        <h2 id={`learning-${courseId ?? "all"}`} className="text-title-2 text-fg">
          Learning <span className="text-callout font-normal text-fg-tertiary">· to date</span>
        </h2>
        {la.excludesExampleCourse && <span className="text-caption font-normal text-fg-tertiary">The example course isn't included here.</span>}
      </div>
      {nothing ? (
        <EmptyState icon={ChartNoAxesColumn} title="Not enough data yet" className="pt-4">
          Learning figures appear after you confirm topics and answer practice questions.
        </EmptyState>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <Tile
              label="Questions"
              value={String(la.questionCount)}
              sub={`${plural(la.gradedAttempts, "graded answer")} · ${la.assistedAttempts} with help`}
            />
            <Tile
              label="First independent accuracy"
              value={accuracyText(la.firstIndependent)}
              sub={la.firstIndependent.ratio === null ? "No independent answers graded yet" : `${points(la.firstIndependent.earned)} of ${points(la.firstIndependent.possible)} points`}
            />
            <Tile
              label="Latest independent accuracy"
              value={accuracyText(la.latestIndependent)}
              sub={la.latestIndependent.ratio === null ? "No independent answers graded yet" : `${points(la.latestIndependent.earned)} of ${points(la.latestIndependent.possible)} points`}
            />
            <Tile
              label="Topic coverage"
              value={percent(la.assessedTopics, la.confirmedTopics)}
              sub={`${la.assessedTopics} of ${plural(la.confirmedTopics, "confirmed topic")} assessed${la.unearnedTopics > 0 ? ` · ${la.unearnedTopics} set without graded answers` : ""}`}
            />
          </div>
          <p className="-mt-1 text-caption font-normal text-fg-tertiary">All figures cover everything to date (they don't follow the period above). {la.disclosure}</p>
          <div className="grid gap-4 lg:grid-cols-2">
            <MasteryCard la={la} />
            <RevisionCard la={la} courseId={courseId} />
          </div>
          <ChapterTable la={la} />
        </>
      )}
    </section>
  );
}
