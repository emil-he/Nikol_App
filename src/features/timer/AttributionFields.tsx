import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { Field, Input, Select, Textarea } from "@/components/ui/field";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { ACTIVITY_LABELS, type Activity, type Attribution } from "@/lib/ipc/timer";

/** Course → chapter → activity (+ optional title/goal/notes) editor shared by the timer forms. */
export function AttributionFields({
  value,
  onChange,
  show = { title: true, focusGoal: false, notes: false },
  idPrefix,
  compact,
}: {
  value: Attribution;
  onChange: (a: Attribution) => void;
  show?: { title?: boolean; focusGoal?: boolean; notes?: boolean; chapter?: boolean };
  idPrefix: string;
  compact?: boolean;
}) {
  const courses = useQuery({ queryKey: qk.courses(false), queryFn: () => api.courses.list(false) });
  const chapters = useQuery({
    queryKey: qk.chapters(value.courseId ?? "none"),
    queryFn: () => api.chapters.list(value.courseId!),
    enabled: !!value.courseId,
  });
  const set = (patch: Partial<Attribution>) => onChange({ ...value, ...patch });
  return (
    <div className={compact ? "flex flex-col gap-3" : "grid grid-cols-2 gap-4"}>
      {show.title && (
        <Field label="What are you working on?" htmlFor={`${idPrefix}-title`} optional className={compact ? "" : "col-span-2"}>
          <Input id={`${idPrefix}-title`} value={value.title ?? ""} onChange={(e) => set({ title: e.target.value })} placeholder="e.g. Ch 12 Round 3 — recall rules" maxLength={200} />
        </Field>
      )}
      <Field label="Course" htmlFor={`${idPrefix}-course`} optional>
        <Select id={`${idPrefix}-course`} value={value.courseId ?? ""} onChange={(e) => set({ courseId: e.target.value || null, chapterId: null, topicId: null, taskId: null, assignmentId: null })}>
          <option value="">Uncategorized</option>
          {(courses.data ?? []).map((c) => (
            <option key={c.id} value={c.id}>
              {c.code} — {c.title}
            </option>
          ))}
        </Select>
      </Field>
      {show.chapter !== false && (
      <Field label="Chapter" htmlFor={`${idPrefix}-chapter`} optional>
        <Select id={`${idPrefix}-chapter`} value={value.chapterId ?? ""} disabled={!value.courseId} onChange={(e) => set({ chapterId: e.target.value || null, topicId: null })}>
          <option value="">{value.courseId ? "Whole course" : "Choose a course first"}</option>
          {(chapters.data ?? []).map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </Select>
      </Field>
      )}
      <Field label="Activity" htmlFor={`${idPrefix}-activity`}>
        <Select id={`${idPrefix}-activity`} value={value.activity ?? "other"} onChange={(e) => set({ activity: e.target.value as Activity })}>
          {(Object.keys(ACTIVITY_LABELS) as Activity[]).map((a) => (
            <option key={a} value={a}>
              {ACTIVITY_LABELS[a]}
            </option>
          ))}
        </Select>
      </Field>
      {show.focusGoal && (
        <Field label="Focus goal" htmlFor={`${idPrefix}-goal`} optional>
          <Input id={`${idPrefix}-goal`} value={value.focusGoal ?? ""} onChange={(e) => set({ focusGoal: e.target.value })} placeholder="e.g. Finish 10 recall questions" maxLength={300} />
        </Field>
      )}
      {show.notes && (
        <Field label="Notes" htmlFor={`${idPrefix}-notes`} optional className={compact ? "" : "col-span-2"}>
          <Textarea id={`${idPrefix}-notes`} rows={2} value={value.notes ?? ""} onChange={(e) => set({ notes: e.target.value })} />
        </Field>
      )}
    </div>
  );
}

export function useCourseLookup() {
  const courses = useQuery({ queryKey: qk.courses(true), queryFn: () => api.courses.list(true) });
  return React.useMemo(() => new Map((courses.data ?? []).map((c) => [c.id, c])), [courses.data]);
}
