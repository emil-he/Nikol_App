import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Input, Select, Textarea } from "@/components/ui/field";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { isIpcError } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import { COLOR_KEYS, type ColorKey, type Course, type CourseInput, type SourcePolicy } from "@/lib/ipc/types";
import { toast } from "@/components/ui/toast";

const COLOR_NAMES: Record<ColorKey, string> = {
  ink: "Ink", sky: "Sky", lagoon: "Lagoon", pine: "Pine", moss: "Moss", ochre: "Ochre", clay: "Clay", rose: "Rose", plum: "Plum", slate: "Slate",
};

export const SOURCE_POLICY_COPY: Record<SourcePolicy, { label: string; help: string }> = {
  strict: { label: "Strict — selected sources only", help: "Every tested claim must be supported by your enabled course documents." },
  exam_only: {
    label: "Exam scope — examinable material",
    help: "Questions come only from material marked examinable; supporting documents may explain but never add scope.",
  },
  general: { label: "General — outside knowledge labeled", help: "The tutor may use general knowledge, clearly labeled, and never invents course references." },
};

export function ColorPicker({ value, onChange }: { value: ColorKey; onChange: (c: ColorKey) => void }) {
  return (
    <div role="radiogroup" aria-label="Course color" className="flex flex-wrap gap-1.5">
      {COLOR_KEYS.map((k) => (
        <button
          key={k}
          type="button"
          role="radio"
          aria-checked={value === k}
          aria-label={COLOR_NAMES[k]}
          title={COLOR_NAMES[k]}
          data-course={k}
          onClick={() => onChange(k)}
          className={cn(
            "flex size-7 items-center justify-center rounded-pill border bg-course-tint transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus",
            value === k ? "border-course" : "border-course-tint-border hover:border-course",
          )}
        >
          <span className={cn("rounded-pill bg-course", value === k ? "size-3.5" : "size-2.5")} />
        </button>
      ))}
    </div>
  );
}

/** Create/edit course form. Rendered inside an Inspector panel or the course Settings tab. */
export function CourseForm({
  course,
  onDone,
  submitLabel,
  compact,
}: {
  course?: Course;
  onDone?: (c: Course) => void;
  submitLabel?: string;
  compact?: boolean;
}) {
  const qc = useQueryClient();
  const { data: semesters } = useQuery({ queryKey: qk.semesters, queryFn: api.semesters.list });
  const [code, setCode] = React.useState(course?.code ?? "");
  const [title, setTitle] = React.useState(course?.title ?? "");
  const [professor, setProfessor] = React.useState(course?.professor ?? "");
  const [semesterId, setSemesterId] = React.useState<string>(course?.semesterId ?? "");
  const [color, setColor] = React.useState<ColorKey | null>(course?.color ?? null);
  const [policy, setPolicy] = React.useState<SourcePolicy>(course?.sourcePolicy ?? "strict");
  const [targetGrade, setTargetGrade] = React.useState(course?.targetGrade ?? "");
  const [hours, setHours] = React.useState(course?.studyHourTargetS ? String(Math.round(course.studyHourTargetS / 3600)) : "");
  const [examFormat, setExamFormat] = React.useState(course?.examFormat ?? "");
  const [instructions, setInstructions] = React.useState(course?.instructions ?? "");
  const [newSemester, setNewSemester] = React.useState("");
  const [error, setError] = React.useState<string | null>(null);

  const createSemester = useMutation({
    mutationFn: () => api.semesters.create(newSemester, null, null),
    onSuccess: (s) => {
      qc.invalidateQueries({ queryKey: qk.semesters });
      setSemesterId(s.id);
      setNewSemester("");
    },
    onError: (e) => setError(isIpcError(e) ? e.message : String(e)),
  });

  const save = useMutation({
    mutationFn: () => {
      const hoursNum = hours.trim() ? Number(hours) : null;
      if (hoursNum !== null && (!Number.isFinite(hoursNum) || hoursNum < 0)) throw new Error("Study-hour target must be a positive number.");
      const input: CourseInput = {
        semesterId: semesterId || null,
        code,
        title,
        professor: professor || null,
        color,
        instructions,
        targetGrade: targetGrade || null,
        studyHourTargetS: hoursNum === null ? null : Math.round(hoursNum * 3600),
        examFormat: examFormat || null,
        sourcePolicy: policy,
      };
      return course ? api.courses.update(course.id, input) : api.courses.create(input);
    },
    onSuccess: (c) => {
      qc.invalidateQueries({ queryKey: qk.coursesAll });
      qc.setQueryData(qk.course(c.id), c);
      toast.success(course ? `Saved ${c.code}` : `Created ${c.code}`);
      onDone?.(c);
    },
    onError: (e) => setError(isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e)),
  });

  const codeErr = error && /code/i.test(error) ? error : null;
  const titleErr = error && /title/i.test(error) ? error : null;

  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        setError(null);
        save.mutate();
      }}
    >
      <div className={cn("grid gap-4", compact ? "grid-cols-1" : "grid-cols-[160px_1fr]")}>
        <Field label="Course code" htmlFor="course-code" error={codeErr}>
          <Input id="course-code" value={code} onChange={(e) => setCode(e.target.value)} placeholder="FIN 301" autoFocus={!course} maxLength={32} />
        </Field>
        <Field label="Title" htmlFor="course-title" error={titleErr}>
          <Input id="course-title" value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Corporate Finance and Valuation" maxLength={200} />
        </Field>
      </div>
      <Field label="Color">
        <ColorPicker value={color ?? "ink"} onChange={setColor} />
      </Field>
      <Field label="Semester" htmlFor="course-semester" optional>
        <div className="flex gap-2">
          <Select id="course-semester" value={semesterId} onChange={(e) => setSemesterId(e.target.value)} className="flex-1">
            <option value="">No semester</option>
            {(semesters ?? []).map((s) => (
              <option key={s.id} value={s.id}>
                {s.label}
              </option>
            ))}
          </Select>
        </div>
        <div className="mt-2 flex gap-2">
          <Input value={newSemester} onChange={(e) => setNewSemester(e.target.value)} placeholder="New semester, e.g. Spring 2027" aria-label="New semester name" />
          <Button size="md" variant="secondary" icon={<Plus />} disabled={!newSemester.trim()} loading={createSemester.isPending} onClick={() => createSemester.mutate()}>
            Add
          </Button>
        </div>
      </Field>
      <Field label="Professor" htmlFor="course-prof" optional>
        <Input id="course-prof" value={professor} onChange={(e) => setProfessor(e.target.value)} />
      </Field>
      <Field label="Source policy" htmlFor="course-policy" help={SOURCE_POLICY_COPY[policy].help}>
        <Select id="course-policy" value={policy} onChange={(e) => setPolicy(e.target.value as SourcePolicy)}>
          {(Object.keys(SOURCE_POLICY_COPY) as SourcePolicy[]).map((p) => (
            <option key={p} value={p}>
              {SOURCE_POLICY_COPY[p].label}
            </option>
          ))}
        </Select>
      </Field>
      <div className={cn("grid gap-4", compact ? "grid-cols-1" : "grid-cols-2")}>
        <Field label="Target grade" htmlFor="course-grade" optional>
          <Input id="course-grade" value={targetGrade} onChange={(e) => setTargetGrade(e.target.value)} placeholder="8.0" maxLength={32} />
        </Field>
        <Field label="Study-hour target" htmlFor="course-hours" optional help="Total hours you plan to invest this semester.">
          <Input id="course-hours" inputMode="decimal" value={hours} onChange={(e) => setHours(e.target.value)} placeholder="120" />
        </Field>
      </div>
      <Field label="Exam format" htmlFor="course-format" optional help="E.g. “Closed book, 3 h, 4 essay questions + 20 MCQ”. The examiner uses this.">
        <Input id="course-format" value={examFormat} onChange={(e) => setExamFormat(e.target.value)} maxLength={500} />
      </Field>
      <Field label="Instructions for the tutor" htmlFor="course-instr" optional help="Course-specific guidance: terminology, what the professor emphasizes, how answers are marked.">
        <Textarea id="course-instr" rows={4} value={instructions} onChange={(e) => setInstructions(e.target.value)} />
      </Field>
      {error && !codeErr && !titleErr && <p className="text-caption text-danger-fg">{error}</p>}
      <div className="flex justify-end">
        <Button type="submit" variant="primary" loading={save.isPending} disabled={!code.trim() || !title.trim()}>
          {submitLabel ?? (course ? "Save changes" : "Create course")}
        </Button>
      </div>
    </form>
  );
}
