import * as React from "react";
import { Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip as RTooltip, XAxis, YAxis } from "recharts";
import { Table2, ChartNoAxesColumn } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/misc";
import { cn } from "@/lib/cn";
import { formatDuration } from "@/lib/format";
import type { Bucket, TimeAnalytics } from "@/lib/ipc/analytics";
import type { ColorKey } from "@/lib/ipc/types";

/**
 * Resolve design tokens to concrete colors for SVG attributes (Recharts can't
 * take `var()` in presentation attributes). Re-reads when the theme changes.
 */
export function useTokenColors<T extends string>(names: readonly T[]): Record<T, string> {
  const read = React.useCallback(() => {
    const cs = getComputedStyle(document.documentElement);
    return Object.fromEntries(names.map((n) => [n, cs.getPropertyValue(`--${n}`).trim() || "#888"])) as Record<T, string>;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [names.join("|")]);
  const [colors, setColors] = React.useState(read);
  React.useEffect(() => {
    const mo = new MutationObserver(() => setColors(read()));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    setColors(read());
    return () => mo.disconnect();
  }, [read]);
  return colors;
}

const COURSE_TOKENS = ["course-ink", "course-sky", "course-lagoon", "course-pine", "course-moss", "course-ochre", "course-clay", "course-rose", "course-plum", "course-slate"] as const;
const CHART_TOKENS = [...COURSE_TOKENS, "text-tertiary", "text-secondary", "planner-gridline", "border-default", "status-not-tested-solid", "bg-raised", "bg-surface", "text-primary", "accent", "block-busy-stripe"] as const;
const UNCAT_PATTERN = "studyspace-uncategorized-hatch";

function courseColor(colors: Record<(typeof CHART_TOKENS)[number], string>, key: ColorKey | null) {
  // Uncategorized uses the same hatch as the course share bar (never colour alone).
  return key ? colors[`course-${key}` as (typeof COURSE_TOKENS)[number]] : `url(#${UNCAT_PATTERN})`;
}

function useIsDark() {
  const [dark, setDark] = React.useState(() => document.documentElement.dataset.theme === "dark");
  React.useEffect(() => {
    const mo = new MutationObserver(() => setDark(document.documentElement.dataset.theme === "dark"));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => mo.disconnect();
  }, []);
  return dark;
}

function ChartLegend({ courses, hasPlan }: { courses: Bucket[]; hasPlan: boolean }) {
  return (
    <ul className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1.5 text-caption font-normal text-fg-secondary" aria-label="Legend">
      {courses.map((c) => (
        <li key={c.key} className="flex items-center gap-1.5">
          <span data-course={c.color ?? undefined} className={cn("size-2.5 rounded-xs", c.color ? "bg-course" : "bg-status-not-tested-solid hatch-busy")} aria-hidden />
          {c.label}
        </li>
      ))}
      {hasPlan && (
        <li className="flex items-center gap-1.5">
          <span className="size-2.5 rounded-xs border border-dashed border-fg-tertiary" aria-hidden />
          Planned (outline)
        </li>
      )}
    </ul>
  );
}

export function ViewToggle({ table, onChange, label }: { table: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <Button size="sm" variant="ghost" icon={table ? <ChartNoAxesColumn /> : <Table2 />} onClick={() => onChange(!table)} aria-pressed={table} aria-label={`${table ? "View as chart" : "View as table"}: ${label}`}>
      {table ? "View as chart" : "View as table"}
    </Button>
  );
}

function BucketTable({ rows, caption, keyLabel }: { rows: Bucket[]; caption: string; keyLabel: string }) {
  return (
    <table className="w-full text-callout">
      <caption className="sr-only">{caption}</caption>
      <thead>
        <tr className="h-8 border-b border-line-subtle text-left text-caption text-fg-tertiary">
          <th scope="col" className="font-medium">
            {keyLabel}
          </th>
          <th scope="col" className="text-right font-medium">
            Time
          </th>
          <th scope="col" className="w-16 text-right font-medium">
            Share
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.key} className="h-8 border-b border-line-subtle last:border-0">
            <th scope="row" className="truncate text-left font-normal text-fg">
              {r.label}
              {r.sublabel && <span className="ml-1.5 text-fg-tertiary">{r.sublabel}</span>}
            </th>
            <td className="text-right tabular-nums text-fg">{formatDuration(r.seconds)}</td>
            <td className="text-right tabular-nums text-fg-tertiary">{r.percent}%</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** Horizontal bar rows: label · bar · duration (accessible as plain text). */
export function BucketBars({ rows, caption, keyLabel, colorFor }: { rows: Bucket[]; caption: string; keyLabel: string; colorFor?: (b: Bucket) => ColorKey | null }) {
  const [table, setTable] = React.useState(false);
  const max = Math.max(1, ...rows.map((r) => r.seconds));
  return (
    <div>
      <div className="mb-1 flex justify-end">
        <ViewToggle table={table} onChange={setTable} label={caption} />
      </div>
      {table ? (
        <BucketTable rows={rows} caption={caption} keyLabel={keyLabel} />
      ) : (
        <ul className="flex flex-col gap-2" aria-label={caption}>
          {rows.map((r) => {
            const c = colorFor?.(r) ?? null;
            return (
              <li key={r.key} className="grid grid-cols-[minmax(0,180px)_minmax(0,1fr)_88px] items-center gap-3">
                <span className="truncate text-callout text-fg" title={r.sublabel ? `${r.label} · ${r.sublabel}` : r.label}>
                  {r.label}
                  {r.sublabel && <span className="ml-1.5 text-caption font-normal text-fg-tertiary">{r.sublabel}</span>}
                </span>
                <span className="h-2 overflow-hidden rounded-pill bg-meter-track" aria-hidden>
                  <span data-course={c ?? undefined} className={cn("block h-full rounded-pill", c ? "bg-course" : "bg-meter-reading")} style={{ width: `${(r.seconds / max) * 100}%` }} />
                </span>
                <span className="text-right text-callout tabular-nums text-fg">
                  {formatDuration(r.seconds)} <span className="text-caption font-normal text-fg-tertiary">{r.percent}%</span>
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

/** Course share as one stacked bar + legend (Timer page footer, Analytics). */
export function CourseShareBar({ data, title }: { data: TimeAnalytics; title: string }) {
  const [table, setTable] = React.useState(false);
  const rows = data.byCourse;
  return (
    <Card>
      <CardHeader title={title} actions={<ViewToggle table={table} onChange={setTable} label={title} />} />
      <div className="p-5">
        {table ? (
          <BucketTable rows={rows} caption={title} keyLabel="Course" />
        ) : (
          <>
            <div className="flex h-3 w-full gap-0.5 overflow-hidden rounded-pill" role="img" aria-label={rows.map((r) => `${r.label} ${formatDuration(r.seconds)}`).join(", ")}>
              {rows.map((r) => (
                <span
                  key={r.key}
                  data-course={r.color ?? undefined}
                  className={r.color ? "bg-course" : "bg-status-not-tested-solid hatch-busy"}
                  style={{ width: `${(r.seconds / Math.max(1, data.totalS)) * 100}%` }}
                />
              ))}
            </div>
            <ul className="mt-3 flex flex-wrap gap-x-5 gap-y-1.5">
              {rows.map((r) => (
                <li key={r.key} className="flex items-center gap-1.5 text-callout">
                  <span data-course={r.color ?? undefined} className={cn("size-2 rounded-pill", r.color ? "bg-course" : "bg-status-not-tested-solid")} aria-hidden />
                  <span className="font-medium text-fg">{r.label}</span>
                  <span className="tabular-nums text-fg-secondary">{formatDuration(r.seconds)}</span>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </Card>
  );
}

function dayLabel(date: string, many: boolean) {
  const d = new Date(date + "T12:00:00Z");
  return new Intl.DateTimeFormat(undefined, many ? { day: "numeric", timeZone: "UTC" } : { weekday: "short", day: "numeric", timeZone: "UTC" }).format(d);
}

/** Daily hours stacked by course, with planned time as an outlined bar. */
export function DailyChart({ data, title = "Study time by day", summary }: { data: TimeAnalytics; title?: string; summary?: React.ReactNode }) {
  const colors = useTokenColors(CHART_TOKENS);
  const dark = useIsDark();
  const [table, setTable] = React.useState(false);
  const many = data.daily.length > 14;
  const courses = data.byCourse;
  const rows = data.daily.map((d) => {
    const r: Record<string, number | string> = { date: d.date, label: dayLabel(d.date, many), planned: d.plannedS / 3600 };
    for (const c of courses) r[c.key] = (d.byCourse[c.key] ?? 0) / 3600;
    return r;
  });
  const hasPlan = data.plannedVsActual.hasPlan;
  return (
    <Card>
      <CardHeader title={title} actions={<ViewToggle table={table} onChange={setTable} label={title} />} />
      <div className="p-5">
        {summary}
        {table ? (
          <table className="w-full text-callout">
            <caption className="sr-only">Study time by day</caption>
            <thead>
              <tr className="h-8 border-b border-line-subtle text-left text-caption text-fg-tertiary">
                <th scope="col" className="font-medium">
                  Day
                </th>
                <th scope="col" className="text-right font-medium">
                  Logged
                </th>
                {hasPlan && (
                  <th scope="col" className="text-right font-medium">
                    Planned
                  </th>
                )}
              </tr>
            </thead>
            <tbody>
              {data.daily.map((d) => (
                <tr key={d.date} className="h-8 border-b border-line-subtle last:border-0">
                  <th scope="row" className="text-left font-normal text-fg">
                    {dayLabel(d.date, false)}
                  </th>
                  <td className="text-right tabular-nums text-fg">{formatDuration(d.totalS)}</td>
                  {hasPlan && <td className="text-right tabular-nums text-fg-secondary">{formatDuration(d.plannedS)}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        ) : (
          <div className="h-56" role="img" aria-label={`Bar chart of study hours per day. Total ${formatDuration(data.totalS)}. Use "View as table" for exact values.`}>
            <ResponsiveContainer width="100%" height="100%">
              <BarChart data={rows} margin={{ top: 4, right: 4, bottom: 0, left: -12 }} barCategoryGap={many ? "15%" : "28%"}>
                <defs>
                  <pattern id={UNCAT_PATTERN} width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
                    <rect width="6" height="6" fill={colors["status-not-tested-solid"]} />
                    <line x1="0" y1="0" x2="0" y2="6" stroke={colors["bg-surface"]} strokeWidth="1.5" strokeOpacity="0.55" />
                  </pattern>
                </defs>
                <CartesianGrid vertical={false} stroke={colors["planner-gridline"]} />
                <XAxis dataKey="label" tickLine={false} axisLine={{ stroke: colors["border-default"] }} tick={{ fill: colors["text-tertiary"], fontSize: 11 }} interval={many ? 1 : 0} />
                <YAxis tickLine={false} axisLine={false} tick={{ fill: colors["text-tertiary"], fontSize: 11 }} allowDecimals={false} unit=" h" width={44} domain={[0, (max: number) => Math.max(1, Math.ceil(max + 0.5))]} />
                <RTooltip
                  cursor={{ fill: colors["planner-gridline"] }}
                  contentStyle={{ background: colors["bg-raised"], border: `1px solid ${colors["border-default"]}`, borderRadius: 8, fontSize: 12, color: colors["text-primary"] }}
                  formatter={(v, name) => [formatDuration(Number(v) * 3600), name === "planned" ? "Planned" : (courses.find((c) => c.key === name)?.label ?? String(name))]}
                  labelFormatter={(_, p) => (p?.[0]?.payload?.date ? dayLabel(String(p[0].payload.date), false) : "")}
                />
                {hasPlan && <Bar dataKey="planned" fill="transparent" stroke={colors["text-tertiary"]} strokeDasharray="3 3" isAnimationActive={false} />}
                {courses.map((c) => (
                  <Bar key={c.key} dataKey={c.key} stackId="actual" fill={courseColor(colors, c.color)} fillOpacity={dark ? 0.85 : 1} stroke={colors["bg-surface"]} strokeWidth={1} isAnimationActive={false} />
                ))}
              </BarChart>
            </ResponsiveContainer>
          </div>
        )}
        {!table && <ChartLegend courses={courses} hasPlan={hasPlan} />}
      </div>
    </Card>
  );
}
