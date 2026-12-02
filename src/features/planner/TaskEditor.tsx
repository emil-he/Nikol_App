import * as React from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Archive, CircleCheck, Link2, MoreHorizontal, Pencil, Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox, Field, Input, Select, Textarea } from "@/components/ui/field";
import { Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from "@/components/ui/overlay";
import { CourseChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { useTimezone } from "@/app/appStore";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { formatDuration } from "@/lib/format";
import { plannerApi, planKeys, type Task, type TaskInput, type TaskType, type WorkStatus } from "@/lib/ipc/planner";
import { DateTimeInput, DurationInput, WorkStatusChip, dueLabel, errMsg, useInvalidatePlanning, WORK_STATUS } from "./shared";

export const TASK_TYPE_LABELS: Record<TaskType, string> = {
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

export interface TaskDefaults {
  assignmentId?: string | null;
  assessmentId?: string | null;
  chapterId?: string | null;
  deadlineAt?: number | null;
}

function toInput(t: Task): TaskInput {
  return {
    chapterId: t.chapterId,
    topicId: t.topicId,
    assignmentId: t.assignmentId,
    assessmentId: t.assessmentId,
    title: t.title,
    completionCriteria: t.completionCriteria,
    taskType: t.taskType,
    estimateS: t.estimateS,
    remainingS: t.remainingS,
    earliestStartAt: t.earliestStartAt,
    deadlineAt: t.deadlineAt,
    importance: t.importance,
    splittable: t.splittable,
    minBlockS: t.minBlockS,
    status: t.status,
    prerequisiteIds: t.prerequisiteIds,
  };
}

/** Create/edit a study task. Specific titles ("Ch 12 Round 3 — recall rules") are encouraged. */
export function TaskEditor({ courseId, task, defaults, onDone }: { courseId: string; task?: Task; defaults?: TaskDefaults; onDone: (t?: Task) => void }) {
  const tz = useTimezone();
  const invalidate = useInvalidatePlanning();
  const chapters = useQuery({ queryKey: qk.chapters(courseId), queryFn: () => api.chapters.list(courseId) });
  const siblings = useQuery({ queryKey: planKeys.tasks({ courseId }), queryFn: () => plannerApi.tasks.list({ courseId }) });
  const [f, setF] = React.useState<TaskInput>(
    task
      ? toInput(task)
      : {
          title: "",
          taskType: "active_recall",
          estimateS: 3600,
          remainingS: null,
          prerequisiteIds: [],
          splittable: true,
          chapterId: defaults?.chapterId ?? null,
          assignmentId: defaults?.assignmentId ?? null,
          assessmentId: defaults?.assessmentId ?? null,
          deadlineAt: defaults?.deadlineAt ?? null,
        },
  );
  const [error, setError] = React.useState<string | null>(null);
  const set = (p: Partial<TaskInput>) => setF((x) => ({ ...x, ...p }));
  const save = useMutation({
    mutationFn: () => plannerApi.tasks.save(task?.id ?? null, courseId, { ...f, remainingS: f.remainingS ?? f.estimateS }),
    onSuccess: (t) => {
      invalidate();
      toast.success(task ? "Task saved" : `Added “${t.title}”`);
      onDone(t);
    },
    onError: (e) => setError(errMsg(e)),
  });
  const candidates = (siblings.data ?? []).filter((t) => t.id !== task?.id);
  const remaining = f.remainingS ?? f.estimateS;

  return (
    <form
      className="flex flex-col gap-4 rounded-md bg-inset p-4"
      onSubmit={(e) => {
        e.preventDefault();
        setError(null);
        save.mutate();
      }}
    >
      <Field label="Task" htmlFor="tk-title" help="Be specific, e.g. “Ch 12 Round 3 — recall rules” rather than “Study law”.">
        <Input id="tk-title" value={f.title} onChange={(e) => set({ title: e.target.value })} autoFocus maxLength={200} />
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Type" htmlFor="tk-type">
          <Select id="tk-type" value={f.taskType} onChange={(e) => set({ taskType: e.target.value as TaskType })}>
            {Object.entries(TASK_TYPE_LABELS)
              .filter(([k]) => k !== "final_review" || f.taskType === "final_review")
              .map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
          </Select>
        </Field>
        <Field label="Chapter" htmlFor="tk-chapter" optional>
          <Select id="tk-chapter" value={f.chapterId ?? ""} onChange={(e) => set({ chapterId: e.target.value || null })}>
            <option value="">None</option>
            {(chapters.data ?? []).map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </Select>
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Estimate" help="Your best guess — estimates are uncertain.">
          <DurationInput label="Estimate" valueS={f.estimateS} onChange={(s) => set({ estimateS: s, remainingS: f.remainingS === null || f.remainingS === undefined ? null : Math.min(f.remainingS, s) })} />
        </Field>
        <Field label="Remaining" help="Logged time never changes this automatically.">
          <DurationInput label="Remaining" valueS={remaining} onChange={(s) => set({ remainingS: Math.min(s, f.estimateS) })} />
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Deadline" htmlFor="tk-deadline" optional help="Linked assessment or assignment deadlines also apply.">
          <DateTimeInput id="tk-deadline" value={f.deadlineAt ?? null} onChange={(ms) => set({ deadlineAt: ms })} tz={tz} />
        </Field>
        <Field label="Not before" htmlFor="tk-start" optional>
          <DateTimeInput id="tk-start" value={f.earliestStartAt ?? null} onChange={(ms) => set({ earliestStartAt: ms })} tz={tz} />
        </Field>
      </div>
      <div className="grid grid-cols-2 items-start gap-3">
        <div className="flex flex-col gap-2 pt-1">
          <Checkbox label="Can be split across sessions" checked={f.splittable ?? true} onChange={(v) => set({ splittable: v })} />
          <Field label="Shortest session" htmlFor="tk-minblock" optional>
            <div className="flex items-center gap-1.5">
              <Input
                id="tk-minblock"
                inputMode="numeric"
                className="w-20 tabular-nums"
                value={f.minBlockS ? Math.round(f.minBlockS / 60) : ""}
                placeholder="Default"
                onChange={(e) => {
                  const m = Number(e.target.value.replace(/\D/g, ""));
                  set({ minBlockS: m ? m * 60 : null });
                }}
              />
              <span className="text-callout text-fg-secondary">min</span>
            </div>
          </Field>
        </div>
        <Field label="Importance" htmlFor="tk-imp" help="Soft ordering only; never overrides deadlines or protected time.">
          <Select id="tk-imp" value={f.importance === null || f.importance === undefined ? "" : String(f.importance)} onChange={(e) => set({ importance: e.target.value ? Number(e.target.value) : null })}>
            <option value="">Normal</option>
            <option value="0.25">Lower</option>
            <option value="0.75">Higher</option>
            <option value="1">Urgent</option>
          </Select>
        </Field>
      </div>
      <Field label="Done when" htmlFor="tk-criteria" optional help="Completion is your call — time logged doesn't complete a task.">
        <Textarea id="tk-criteria" rows={2} value={f.completionCriteria ?? ""} onChange={(e) => set({ completionCriteria: e.target.value })} placeholder="All 12 rule cards recalled without hints" />
      </Field>
      {candidates.length > 0 && (
        <Field label="Do after" optional help="Prerequisites in this course. Circular chains are rejected.">
          <div className="grid max-h-40 grid-cols-1 gap-1.5 overflow-y-auto rounded-md border border-line bg-surface p-3">
            {candidates.map((t) => (
              <Checkbox
                key={t.id}
                label={t.title}
                checked={f.prerequisiteIds.includes(t.id)}
                onChange={(on) => set({ prerequisiteIds: on ? [...f.prerequisiteIds, t.id] : f.prerequisiteIds.filter((x) => x !== t.id) })}
              />
            ))}
          </div>
        </Field>
      )}
      {task && (
        <Field label="Status" htmlFor="tk-status">
          <Select id="tk-status" value={f.status} onChange={(e) => set({ status: e.target.value as WorkStatus })}>
            {Object.entries(WORK_STATUS).map(([k, v]) => (
              <option key={k} value={k}>
                {v.label}
              </option>
            ))}
          </Select>
        </Field>
      )}
      {error && <p className="text-caption text-danger-fg">{error}</p>}
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={() => onDone()}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" loading={save.isPending} disabled={!f.title.trim()}>
          {task ? "Save task" : "Add task"}
        </Button>
      </div>
    </form>
  );
}

/** Compact task rows with status, estimate/remaining and planned time. */
export function TaskList({
  courseId,
  tasks,
  defaults,
  showCourse,
  emptyText,
  addLabel = "Add task",
}: {
  courseId: string;
  tasks: Task[];
  defaults?: TaskDefaults;
  showCourse?: boolean;
  emptyText: string;
  addLabel?: string;
}) {
  const tz = useTimezone();
  const invalidate = useInvalidatePlanning();
  const [editing, setEditing] = React.useState<string | "new" | null>(null);
  const courseTasks = useQuery({ queryKey: planKeys.tasks({ courseId, includeDone: true }), queryFn: () => plannerApi.tasks.list({ courseId, includeDone: true }) });
  const titleOf = (id: string) => courseTasks.data?.find((t) => t.id === id)?.title ?? tasks.find((t) => t.id === id)?.title ?? "another task";
  const setStatus = useMutation({
    mutationFn: ({ id, status }: { id: string; status: WorkStatus }) => plannerApi.tasks.setStatus(id, status),
    onSuccess: (t) => {
      invalidate();
      toast.success(t.status === "completed" ? `Completed “${t.title}”` : "Task updated");
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const archive = useMutation({
    mutationFn: (id: string) => plannerApi.tasks.archive(id),
    onSuccess: () => {
      invalidate();
      toast.success("Task removed");
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <div>
      {tasks.length === 0 && editing !== "new" && <p className="py-1 text-callout text-fg-secondary">{emptyText}</p>}
      <ul className="divide-y divide-line-subtle">
        {tasks.map((t) =>
          editing === t.id ? (
            <li key={t.id} className="py-2">
              <TaskEditor courseId={t.courseId} task={t} onDone={() => setEditing(null)} />
            </li>
          ) : (
            <li key={t.id} className="flex min-h-10 items-center gap-2 py-1.5">
              <div className="min-w-0 flex-1">
                <p className="truncate text-body text-fg">{t.title}</p>
                <p className="text-caption font-normal tabular-nums text-fg-tertiary">
                  {TASK_TYPE_LABELS[t.taskType]} · {formatDuration(t.remainingS)} left of {formatDuration(t.estimateS)}
                  {t.plannedS > 0 && ` · ${formatDuration(t.plannedS)} planned`}
                  {t.deadlineAt && ` · due ${dueLabel(t.deadlineAt, false, null, tz)}`}
                </p>
                {t.prerequisiteIds.length > 0 && (
                  <p className="flex items-center gap-1 truncate text-caption font-normal text-fg-tertiary">
                    <Link2 className="size-3 shrink-0" aria-hidden />
                    After: {titleOf(t.prerequisiteIds[0]!)}
                    {t.prerequisiteIds.length > 1 && ` +${t.prerequisiteIds.length - 1}`}
                  </p>
                )}
              </div>
              {showCourse && <CourseChip color={t.courseColor} code={t.courseCode} />}
              <WorkStatusChip status={t.status} />
              <Menu>
                <MenuTrigger asChild>
                  <Button size="icon-sm" variant="ghost" aria-label={`Actions for ${t.title}`}>
                    <MoreHorizontal />
                  </Button>
                </MenuTrigger>
                <MenuContent>
                  <MenuItem icon={<Pencil />} onSelect={() => setEditing(t.id)}>
                    Edit
                  </MenuItem>
                  {t.status !== "completed" && (
                    <MenuItem icon={<CircleCheck />} onSelect={() => setStatus.mutate({ id: t.id, status: "completed" })}>
                      Mark complete
                    </MenuItem>
                  )}
                  <MenuSeparator />
                  <MenuItem icon={<Archive />} destructive onSelect={() => archive.mutate(t.id)}>
                    Remove task
                  </MenuItem>
                </MenuContent>
              </Menu>
            </li>
          ),
        )}
      </ul>
      {editing === "new" ? (
        <div className="pt-2">
          <TaskEditor courseId={courseId} defaults={defaults} onDone={() => setEditing(null)} />
        </div>
      ) : (
        <Button size="sm" variant="ghost" icon={<Plus />} className="mt-1" onClick={() => setEditing("new")}>
          {addLabel}
        </Button>
      )}
    </div>
  );
}
