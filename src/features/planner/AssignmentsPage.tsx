import * as React from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { ChevronDown, ChevronRight, ListTodo, MoreHorizontal, Pencil, Plus, Trash2, X } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { useTimezone } from "@/app/appStore";
import { Button } from "@/components/ui/button";
import { Checkbox, Field, Input, Select, Textarea } from "@/components/ui/field";
import { Card, EmptyState, ErrorState, SectionLabel, Skeleton } from "@/components/ui/misc";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@/components/ui/overlay";
import { Badge, CourseChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { formatDuration, relativeDays } from "@/lib/format";
import { useNow } from "@/lib/useNow";
import { plannerApi, planKeys, type Assignment, type AssignmentInput, type WorkStatus } from "@/lib/ipc/planner";
import { DatePicker, DateTimeInput, DueText, DurationInput, WorkStatusChip, WORK_STATUS, errMsg, useInvalidatePlanning } from "./shared";
import { TaskList } from "./TaskEditor";
import { ProposeTasksSlot } from "./ProposeTasksSlot";
import { addDays, dateKey, dayStart, weekStartKey } from "./zoned";
import { useApp } from "@/app/appStore";

type Group = { key: string; label: string; items: Assignment[] };

function groupByDue(list: Assignment[], now: number, tz: string, weekStart: number): Group[] {
  const today = dateKey(now, tz);
  const thisWeek = weekStartKey(today, weekStart);
  const nextWeek = addDays(thisWeek, 7);
  const afterNext = addDays(thisWeek, 14);
  const groups: Group[] = [
    { key: "overdue", label: "Overdue", items: [] },
    { key: "week", label: "This week", items: [] },
    { key: "next", label: "Next week", items: [] },
    { key: "later", label: "Later", items: [] },
    { key: "done", label: "Done", items: [] },
  ];
  for (const a of list) {
    if (["completed", "skipped", "cancelled"].includes(a.status)) groups[4]!.items.push(a);
    else if (a.dueAt < now) groups[0]!.items.push(a);
    else if (a.dueAt < dayStart(nextWeek, tz)) groups[1]!.items.push(a);
    else if (a.dueAt < dayStart(afterNext, tz)) groups[2]!.items.push(a);
    else groups[3]!.items.push(a);
  }
  return groups.filter((g) => g.items.length > 0);
}

export function AssignmentsPage() {
  const tz = useTimezone();
  const now = useNow(60_000);
  const weekStart = useApp((s) => s.settings?.weekStart ?? 1);
  const [courseFilter, setCourseFilter] = React.useState<string>("");
  const [showDone, setShowDone] = React.useState(false);
  const [creating, setCreating] = React.useState(false);
  const courses = useQuery({ queryKey: qk.courses(false), queryFn: () => api.courses.list(false) });
  const list = useQuery({
    queryKey: [...planKeys.assignments(courseFilter || null), showDone],
    queryFn: () => plannerApi.assignments.list(courseFilter || null, showDone),
  });
  const groups = groupByDue(list.data ?? [], now, tz, weekStart);
  const hasCourses = (courses.data ?? []).length > 0;

  return (
    <Page>
      <ToolbarSlot title="Assignments" />
      <div className="mb-6 flex flex-wrap items-center gap-3 pt-2">
        <label className="flex items-center gap-2 text-callout text-fg-secondary">
          Course
          <Select inputSize="sm" value={courseFilter} onChange={(e) => setCourseFilter(e.target.value)} className="w-48">
            <option value="">All courses</option>
            {(courses.data ?? []).map((c) => (
              <option key={c.id} value={c.id}>
                {c.code} {c.title}
              </option>
            ))}
          </Select>
        </label>
        <Checkbox checked={showDone} onChange={setShowDone} label="Show finished" />
        {hasCourses && !creating && (
          <Button variant="primary" icon={<Plus />} className="ml-auto" onClick={() => setCreating(true)}>
            New assignment
          </Button>
        )}
      </div>
      {creating && (
        <Card className="mb-6 p-5">
          <AssignmentForm courses={(courses.data ?? []).map((c) => ({ id: c.id, label: `${c.code} ${c.title}` }))} defaultCourse={courseFilter || courses.data?.[0]?.id || ""} onDone={() => setCreating(false)} />
        </Card>
      )}
      {list.isError ? (
        <ErrorState error={list.error} onRetry={() => list.refetch()} />
      ) : list.isLoading ? (
        <Skeleton className="h-40" />
      ) : groups.length === 0 && !creating ? (
        <EmptyState
          icon={ListTodo}
          title={hasCourses ? "No assignments" : "Add a course first"}
          action={
            hasCourses ? (
              <Button variant="primary" icon={<Plus />} onClick={() => setCreating(true)}>
                New assignment
              </Button>
            ) : undefined
          }
        >
          {hasCourses ? "Track essays, problem sets and projects with milestones and a task breakdown the planner can schedule." : "Assignments belong to a course."}
        </EmptyState>
      ) : (
        <div className="flex flex-col gap-8">
          {groups.map((g) => (
            <section key={g.key} aria-label={g.label}>
              <SectionLabel className="mb-2">
                {g.label} · {g.items.length}
              </SectionLabel>
              <div className="flex flex-col gap-3">
                {g.items.map((a, i) => (
                  <AssignmentCard key={a.id} a={a} now={now} defaultOpen={g.key !== "done" && i === 0 && groups[0] === g} />
                ))}
              </div>
            </section>
          ))}
        </div>
      )}
    </Page>
  );
}

function AssignmentCard({ a, now, defaultOpen }: { a: Assignment; now: number; defaultOpen: boolean }) {
  const tz = useTimezone();
  const [open, setOpen] = React.useState(defaultOpen);
  const [editing, setEditing] = React.useState(false);
  const [milestone, setMilestone] = React.useState("");
  const invalidate = useInvalidatePlanning();
  const tasks = useQuery({ queryKey: planKeys.tasks({ assignmentId: a.id }), queryFn: () => plannerApi.tasks.list({ assignmentId: a.id, includeDone: true }), enabled: open });
  const onErr = (e: unknown) => toast.error(errMsg(e));
  const setStatus = useMutation({
    mutationFn: (status: WorkStatus) => plannerApi.assignments.save(a.id, a.courseId, { ...toInput(a), status }),
    onSuccess: invalidate,
    onError: onErr,
  });
  const addMs = useMutation({
    mutationFn: () => plannerApi.assignments.addMilestone(a.id, milestone, null),
    onSuccess: () => {
      setMilestone("");
      invalidate();
    },
    onError: onErr,
  });
  const toggleMs = useMutation({ mutationFn: ({ id, done }: { id: string; done: boolean }) => plannerApi.assignments.setMilestoneDone(id, done), onSuccess: invalidate, onError: onErr });
  const delMs = useMutation({ mutationFn: (id: string) => plannerApi.assignments.deleteMilestone(id), onSuccess: invalidate, onError: onErr });
  const remove = useMutation({
    mutationFn: () => plannerApi.assignments.archive(a.id),
    onSuccess: () => {
      invalidate();
      toast.success(`Removed “${a.title}”`);
    },
    onError: onErr,
  });
  const msDone = a.milestones.filter((m) => m.done).length;
  const overdue = a.dueAt < now && !["completed", "skipped", "cancelled"].includes(a.status);

  return (
    <Card data-course={a.courseColor}>
      <div className="flex items-center gap-3 px-4 py-3">
        <button
          type="button"
          onClick={() => setOpen((o) => !o)}
          aria-expanded={open}
          aria-label={open ? `Collapse ${a.title}` : `Expand ${a.title}`}
          className="flex size-6 shrink-0 items-center justify-center rounded-sm text-fg-tertiary hover:bg-hover hover:text-fg"
        >
          {open ? <ChevronDown className="size-4" /> : <ChevronRight className="size-4" />}
        </button>
        <CourseChip color={a.courseColor} code={a.courseCode} />
        <div className="min-w-0 flex-1">
          <p className="truncate text-body font-medium text-fg">{a.title}</p>
          <p className={overdue ? "text-caption text-danger-fg" : "text-caption font-normal text-fg-secondary"}>
            Due <DueText dueAt={a.dueAt} dateOnly={a.dateOnly} cutoffMinute={a.cutoffMinute} tz={tz} itemTz={a.timezone} />
            <span className="text-fg-tertiary"> · {relativeDays(a.dueAt, now, tz)}</span>
          </p>
        </div>
        <span className="hidden text-caption font-normal tabular-nums text-fg-tertiary md:inline">
          {a.taskCount > 0 ? `${formatDuration(a.taskRemainingS)} left · ${a.taskCount} tasks` : a.estimateS ? `${formatDuration(a.estimateS)} estimated` : "No tasks yet"}
          {a.milestones.length > 0 && ` · ${msDone}/${a.milestones.length} milestones`}
        </span>
        {a.weight !== null && <Badge>Weight {a.weight}%</Badge>}
        <WorkStatusChip status={a.status} />
        <Menu>
          <MenuTrigger asChild>
            <Button size="icon-sm" variant="ghost" aria-label={`Actions for ${a.title}`}>
              <MoreHorizontal />
            </Button>
          </MenuTrigger>
          <MenuContent>
            <MenuItem
              icon={<Pencil />}
              onSelect={() => {
                setOpen(true);
                setEditing(true);
              }}
            >
              Edit details
            </MenuItem>
            <MenuItem icon={<Trash2 />} destructive onSelect={() => remove.mutate()}>
              Remove
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>
      {open && (
        <div className="border-t border-line-subtle px-5 py-4">
          {editing ? (
            <AssignmentForm assignment={a} courses={[{ id: a.courseId, label: a.courseCode }]} defaultCourse={a.courseId} onDone={() => setEditing(false)} />
          ) : (
            <div className="grid grid-cols-[minmax(0,1fr)_260px] gap-6">
              <div className="min-w-0">
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="text-callout font-semibold text-fg">Tasks</h3>
                  <ProposeTasksSlot assignment={a} />
                </div>
                <TaskList
                  courseId={a.courseId}
                  tasks={tasks.data ?? []}
                  defaults={{ assignmentId: a.id }}
                  emptyText="Break this assignment into specific tasks so the planner can schedule them."
                />
                {(a.instructions || a.rubric) && (
                  <details className="mt-4">
                    <summary className="cursor-default text-callout font-medium text-fg-secondary">Instructions and rubric</summary>
                    {a.instructions && <p className="prose-reading mt-2 whitespace-pre-wrap text-body">{a.instructions}</p>}
                    {a.rubric && <p className="prose-reading mt-2 whitespace-pre-wrap text-body">{a.rubric}</p>}
                  </details>
                )}
              </div>
              <div className="flex flex-col gap-4">
                <Field label="Status">
                  <Select inputSize="sm" value={a.status} onChange={(e) => setStatus.mutate(e.target.value as WorkStatus)}>
                    {Object.entries(WORK_STATUS).map(([k, v]) => (
                      <option key={k} value={k}>
                        {v.label}
                      </option>
                    ))}
                  </Select>
                </Field>
                <div>
                  <h3 className="mb-1 text-callout font-semibold text-fg">Milestones</h3>
                  <ul className="flex flex-col gap-1">
                    {a.milestones.map((m) => (
                      <li key={m.id} className="group flex items-center gap-1">
                        <Checkbox label={m.title} checked={m.done} onChange={(done) => toggleMs.mutate({ id: m.id, done })} />
                        <Button size="icon-sm" variant="ghost" className="ml-auto opacity-60 group-focus-within:opacity-100" aria-label={`Remove milestone ${m.title}`} onClick={() => delMs.mutate(m.id)}>
                          <X />
                        </Button>
                      </li>
                    ))}
                  </ul>
                  <form
                    className="mt-1.5 flex gap-1.5"
                    onSubmit={(e) => {
                      e.preventDefault();
                      if (milestone.trim()) addMs.mutate();
                    }}
                  >
                    <Input inputSize="sm" value={milestone} onChange={(e) => setMilestone(e.target.value)} placeholder="Add milestone" aria-label="New milestone" />
                    <Button type="submit" size="icon-sm" variant="secondary" aria-label="Add milestone" disabled={!milestone.trim()}>
                      <Plus />
                    </Button>
                  </form>
                </div>
              </div>
            </div>
          )}
        </div>
      )}
    </Card>
  );
}

function toInput(a: Assignment): AssignmentInput {
  return {
    title: a.title,
    instructions: a.instructions,
    rubric: a.rubric,
    dueAt: a.dueAt,
    dateOnly: a.dateOnly,
    dueDate: a.dueDate,
    timezone: a.timezone,
    weight: a.weight,
    score: a.score,
    maxScore: a.maxScore,
    estimateS: a.estimateS,
    status: a.status,
  };
}

function AssignmentForm({ assignment, courses, defaultCourse, onDone }: { assignment?: Assignment; courses: { id: string; label: string }[]; defaultCourse: string; onDone: () => void }) {
  const tz = useTimezone();
  const invalidate = useInvalidatePlanning();
  const [courseId, setCourseId] = React.useState(defaultCourse);
  const [f, setF] = React.useState<AssignmentInput>(assignment ? toInput(assignment) : { title: "", dateOnly: true, dueDate: null, dueAt: null, status: "backlog", estimateS: null });
  const [error, setError] = React.useState<string | null>(null);
  const set = (p: Partial<AssignmentInput>) => setF((x) => ({ ...x, ...p }));
  const save = useMutation({
    mutationFn: () => plannerApi.assignments.save(assignment?.id ?? null, courseId, f),
    onSuccess: (a) => {
      invalidate();
      toast.success(assignment ? "Assignment saved" : `Added “${a.title}”`);
      onDone();
    },
    onError: (e) => setError(errMsg(e)),
  });
  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        setError(null);
        save.mutate();
      }}
    >
      <div className="grid grid-cols-[1fr_220px] gap-3">
        <Field label="Title" htmlFor="ag-title">
          <Input id="ag-title" value={f.title} onChange={(e) => set({ title: e.target.value })} autoFocus placeholder="Essay: duty of care" />
        </Field>
        <Field label="Course" htmlFor="ag-course">
          <Select id="ag-course" value={courseId} onChange={(e) => setCourseId(e.target.value)} disabled={!!assignment}>
            {courses.map((c) => (
              <option key={c.id} value={c.id}>
                {c.label}
              </option>
            ))}
          </Select>
        </Field>
      </div>
      <div className="flex flex-wrap items-end gap-3">
        <Field label="Due" help={f.dateOnly ? "Date-only: due at your end-of-day cutoff (Settings › Planning)." : `Time zone: ${f.timezone ?? tz}`}>
          <div className="flex items-center gap-2">
            <Select inputSize="md" value={f.dateOnly ? "date" : "datetime"} onChange={(e) => set({ dateOnly: e.target.value === "date" })} className="w-36" aria-label="Due precision">
              <option value="date">Date only</option>
              <option value="datetime">Date and time</option>
            </Select>
            {f.dateOnly ? (
              <DatePicker label="Due date" value={f.dueDate ?? (f.dueAt ? dateKey(f.dueAt, tz) : null)} onChange={(k) => set({ dueDate: k })} className="w-48" />
            ) : (
              <DateTimeInput value={f.dueAt ?? null} onChange={(ms) => set({ dueAt: ms })} tz={f.timezone ?? tz} className="w-72" />
            )}
          </div>
        </Field>
        <Field label="Weight" htmlFor="ag-weight" optional>
          <div className="flex items-center gap-1.5">
            <Input id="ag-weight" inputMode="decimal" className="w-20 tabular-nums" value={f.weight ?? ""} onChange={(e) => set({ weight: e.target.value.trim() ? Number(e.target.value) : null })} />
            <span className="text-callout text-fg-secondary">%</span>
          </div>
        </Field>
        <Field label="Overall estimate" optional>
          <DurationInput label="Overall estimate" valueS={f.estimateS ?? 0} onChange={(s) => set({ estimateS: s || null })} />
        </Field>
      </div>
      <Field label="Instructions" htmlFor="ag-instr" optional>
        <Textarea id="ag-instr" rows={3} value={f.instructions ?? ""} onChange={(e) => set({ instructions: e.target.value })} />
      </Field>
      <Field label="Rubric" htmlFor="ag-rubric" optional>
        <Textarea id="ag-rubric" rows={3} value={f.rubric ?? ""} onChange={(e) => set({ rubric: e.target.value })} />
      </Field>
      {error && <p className="text-caption text-danger-fg">{error}</p>}
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" loading={save.isPending} disabled={!f.title.trim() || !courseId || (f.dateOnly ? !(f.dueDate ?? f.dueAt) : !f.dueAt)}>
          {assignment ? "Save assignment" : "Add assignment"}
        </Button>
      </div>
    </form>
  );
}
