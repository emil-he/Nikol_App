import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery } from "@tanstack/react-query";
import { CalendarClock, MoreHorizontal, Pencil, Plus, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox, Field, Input, Select, Textarea } from "@/components/ui/field";
import { Card, CardHeader, Segmented } from "@/components/ui/misc";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@/components/ui/overlay";
import { Badge } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { useApp, useTimezone } from "@/app/appStore";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { minutesToHHMM, plural } from "@/lib/format";
import { plannerApi, planKeys, type Assessment, type AssessmentInput, type AssessmentKind } from "@/lib/ipc/planner";
import type { Course } from "@/lib/ipc/types";
import { DatePicker, DateTimeInput, dueLabel, errMsg, useInvalidatePlanning } from "./shared";
import { dateKey } from "./zoned";

const KIND_LABELS: Record<AssessmentKind, string> = {
  exam: "Exam",
  midterm: "Midterm",
  final: "Final exam",
  quiz: "Quiz",
  presentation: "Presentation",
  other: "Other deadline",
};

function emptyInput(): AssessmentInput {
  return { title: "", kind: "exam", dateOnly: true, dueDate: null, dueAt: null, scopeAll: true, chapterIds: [], topicIds: [], weight: null, finalReviewMinutes: 120, status: "upcoming" };
}

function toInput(a: Assessment): AssessmentInput {
  return {
    title: a.title,
    kind: a.kind,
    dateOnly: a.dateOnly,
    dueDate: a.dueDate,
    dueAt: a.dueAt,
    timezone: a.timezone,
    weight: a.weight,
    score: a.score,
    maxScore: a.maxScore,
    format: a.format,
    scopeAll: a.scopeAll,
    chapterIds: a.chapterIds,
    topicIds: a.topicIds,
    finalReviewMinutes: a.finalReviewMinutes,
    status: a.status,
    notes: a.notes,
  };
}

/** Course › Settings › Assessments (spec §4). */
export function AssessmentsSection({ course }: { course: Course }) {
  const tz = useTimezone();
  const list = useQuery({ queryKey: planKeys.assessments(course.id), queryFn: () => plannerApi.assessments.list(course.id) });
  const chapters = useQuery({ queryKey: qk.chapters(course.id), queryFn: () => api.chapters.list(course.id) });
  const [editing, setEditing] = React.useState<{ id: string | null; input: AssessmentInput } | null>(null);
  const invalidate = useInvalidatePlanning();
  const remove = useMutation({
    mutationFn: (id: string) => plannerApi.assessments.archive(id),
    onSuccess: () => {
      invalidate();
      toast.success("Assessment removed");
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const chapterCount = chapters.data?.length ?? 0;

  return (
    <Card>
      <CardHeader
        title="Assessments"
        actions={
          !editing && (
            <Button size="sm" variant="secondary" icon={<Plus />} onClick={() => setEditing({ id: null, input: emptyInput() })}>
              Add assessment
            </Button>
          )
        }
      />
      <div className="p-5">
        {editing && (
          <AssessmentForm
            course={course}
            initial={editing.input}
            id={editing.id}
            chapters={chapters.data ?? []}
            onDone={() => setEditing(null)}
          />
        )}
        {(list.data ?? []).length === 0 && !editing ? (
          <p className="text-callout text-fg-secondary">
            No exams or deadlines yet. Add one so the planner can schedule study and a final review before it.
          </p>
        ) : (
          <ul className="divide-y divide-line-subtle">
            {(list.data ?? []).map((a) =>
              editing?.id === a.id ? null : (
                <li key={a.id} className="flex items-center gap-3 py-2.5">
                  <CalendarClock className="size-4 shrink-0 text-fg-tertiary" aria-hidden />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-body font-medium text-fg">
                      {a.title}
                      {a.title.trim().toLowerCase() !== KIND_LABELS[a.kind].toLowerCase() && <span className="font-normal text-fg-tertiary"> · {KIND_LABELS[a.kind]}</span>}
                    </p>
                    <p className="text-caption font-normal text-fg-secondary">
                      {dueLabel(a.dueAt, a.dateOnly, a.cutoffMinute, tz, a.timezone)}
                      {" · "}
                      {a.scopeAll ? "All chapters" : `${a.chapterIds.length} of ${plural(chapterCount, "chapter")}${a.topicIds.length ? ` + ${plural(a.topicIds.length, "topic")}` : ""}`}
                      {a.finalReviewMinutes > 0 && ` · final review ${Math.floor(a.finalReviewMinutes / 60)} h ${String(a.finalReviewMinutes % 60).padStart(2, "0")} min`}
                    </p>
                  </div>
                  {a.weight !== null && <Badge>Weight {a.weight}%</Badge>}
                  {a.status !== "upcoming" && <Badge>{a.status === "done" ? (a.score !== null ? `Done · ${a.score}${a.maxScore ? ` / ${a.maxScore}` : ""}` : "Done") : "Cancelled"}</Badge>}
                  <Menu>
                    <MenuTrigger asChild>
                      <Button size="icon-sm" variant="ghost" aria-label={`Actions for ${a.title}`}>
                        <MoreHorizontal />
                      </Button>
                    </MenuTrigger>
                    <MenuContent>
                      <MenuItem icon={<Pencil />} onSelect={() => setEditing({ id: a.id, input: toInput(a) })}>
                        Edit
                      </MenuItem>
                      <MenuItem icon={<Trash2 />} destructive onSelect={() => remove.mutate(a.id)}>
                        Remove
                      </MenuItem>
                    </MenuContent>
                  </Menu>
                </li>
              ),
            )}
          </ul>
        )}
      </div>
    </Card>
  );
}

function AssessmentForm({
  course,
  initial,
  id,
  chapters,
  onDone,
}: {
  course: Course;
  initial: AssessmentInput;
  id: string | null;
  chapters: { id: string; name: string }[];
  onDone: () => void;
}) {
  const tz = useTimezone();
  const navigate = useNavigate();
  const cutoff = useApp((s) => s.settings?.preferences.schedule.dateOnlyCutoffMinute ?? 1439);
  const invalidate = useInvalidatePlanning();
  const [f, setF] = React.useState<AssessmentInput>(initial);
  const [error, setError] = React.useState<string | null>(null);
  const save = useMutation({
    mutationFn: () => plannerApi.assessments.save(id, course.id, f),
    onSuccess: (a) => {
      invalidate();
      onDone();
      toast.success(`Saved ${a.title}`, { label: "Review plan", run: () => navigate("/planner?preview=1") });
    },
    onError: (e) => setError(errMsg(e)),
  });
  const set = (patch: Partial<AssessmentInput>) => setF((x) => ({ ...x, ...patch }));
  const num = (v: string) => (v.trim() === "" ? null : Number(v));

  return (
    <form
      className="mb-5 flex flex-col gap-4 rounded-md bg-inset p-4"
      onSubmit={(e) => {
        e.preventDefault();
        setError(null);
        save.mutate();
      }}
    >
      <div className="grid grid-cols-[1fr_180px] gap-3">
        <Field label="Title" htmlFor="as-title">
          <Input id="as-title" value={f.title} onChange={(e) => set({ title: e.target.value })} placeholder="Midterm" autoFocus />
        </Field>
        <Field label="Type" htmlFor="as-kind">
          <Select id="as-kind" value={f.kind} onChange={(e) => set({ kind: e.target.value as AssessmentKind })}>
            {Object.entries(KIND_LABELS).map(([k, v]) => (
              <option key={k} value={k}>
                {v}
              </option>
            ))}
          </Select>
        </Field>
      </div>
      <Field
        label="Due"
        help={
          f.dateOnly
            ? `Date-only deadlines are due at end of day (${minutesToHHMM(cutoff)}, ${tz}). Change the cutoff in Settings › Planning.`
            : `Time zone: ${f.timezone ?? tz}`
        }
      >
        <div className="flex flex-wrap items-center gap-2">
          <Segmented
            label="Due precision"
            value={f.dateOnly ? "date" : "datetime"}
            onChange={(v) =>
              set(
                v === "date"
                  ? { dateOnly: true, dueDate: f.dueDate ?? (f.dueAt ? dateKey(f.dueAt, tz) : null) }
                  : { dateOnly: false, dueAt: f.dueAt ?? null },
              )
            }
            options={[
              { value: "date", label: "Date only" },
              { value: "datetime", label: "Date and time" },
            ]}
          />
          {f.dateOnly ? (
            <DatePicker label="Due date" value={f.dueDate ?? null} onChange={(k) => set({ dueDate: k })} className="w-48" />
          ) : (
            <DateTimeInput value={f.dueAt ?? null} onChange={(ms) => set({ dueAt: ms })} tz={f.timezone ?? tz} className="w-72" />
          )}
        </div>
      </Field>
      <div className="grid grid-cols-3 gap-3">
        <Field label="Weight" htmlFor="as-weight" optional>
          <div className="flex items-center gap-1.5">
            <Input id="as-weight" inputMode="decimal" className="w-20 tabular-nums" value={f.weight ?? ""} onChange={(e) => set({ weight: num(e.target.value) })} />
            <span className="text-callout text-fg-secondary">%</span>
          </div>
        </Field>
        <Field label="Final review" htmlFor="as-review" help="Reserved before the deadline.">
          <div className="flex items-center gap-1.5">
            <Input
              id="as-review"
              inputMode="numeric"
              className="w-20 tabular-nums"
              value={f.finalReviewMinutes ?? 0}
              onChange={(e) => set({ finalReviewMinutes: Number(e.target.value.replace(/\D/g, "")) || 0 })}
            />
            <span className="text-callout text-fg-secondary">min</span>
          </div>
        </Field>
        <Field label="Status" htmlFor="as-status">
          <Select id="as-status" value={f.status} onChange={(e) => set({ status: e.target.value as AssessmentInput["status"] })}>
            <option value="upcoming">Upcoming</option>
            <option value="done">Done</option>
            <option value="cancelled">Cancelled</option>
          </Select>
        </Field>
      </div>
      {f.status === "done" && (
        <div className="grid grid-cols-3 gap-3">
          <Field label="Score" htmlFor="as-score" optional>
            <Input id="as-score" inputMode="decimal" className="tabular-nums" value={f.score ?? ""} onChange={(e) => set({ score: num(e.target.value) })} />
          </Field>
          <Field label="Out of" htmlFor="as-max" optional>
            <Input id="as-max" inputMode="decimal" className="tabular-nums" value={f.maxScore ?? ""} onChange={(e) => set({ maxScore: num(e.target.value) })} />
          </Field>
        </div>
      )}
      <Field label="Scope">
        <Segmented
          className="self-start"
          label="Scope"
          value={f.scopeAll ? "all" : "some"}
          onChange={(v) => set({ scopeAll: v === "all" })}
          options={[
            { value: "all", label: "Whole course" },
            { value: "some", label: "Selected chapters" },
          ]}
        />
        {!f.scopeAll && (
          <div className="mt-2 grid max-h-56 grid-cols-2 gap-x-4 gap-y-1.5 overflow-y-auto rounded-md border border-line bg-surface p-3">
            {chapters.length === 0 && <p className="col-span-2 text-callout text-fg-secondary">This course has no chapters yet.</p>}
            {chapters.map((c) => (
              <Checkbox
                key={c.id}
                label={c.name}
                checked={f.chapterIds.includes(c.id)}
                onChange={(on) => set({ chapterIds: on ? [...f.chapterIds, c.id] : f.chapterIds.filter((x) => x !== c.id) })}
              />
            ))}
          </div>
        )}
      </Field>
      <Field label="Format" htmlFor="as-format" optional>
        <Input id="as-format" value={f.format ?? ""} onChange={(e) => set({ format: e.target.value || null })} placeholder="Closed book, 2 h, essay questions" />
      </Field>
      <Field label="Notes" htmlFor="as-notes" optional>
        <Textarea id="as-notes" rows={2} value={f.notes ?? ""} onChange={(e) => set({ notes: e.target.value })} />
      </Field>
      {error && <p className="text-caption text-danger-fg">{error}</p>}
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" loading={save.isPending} disabled={!f.title.trim() || (f.dateOnly ? !f.dueDate : !f.dueAt)}>
          {id ? "Save assessment" : "Add assessment"}
        </Button>
      </div>
    </form>
  );
}
