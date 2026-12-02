import * as React from "react";
import { Link, useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, Circle, CircleCheck, Hourglass, ListPlus, MessageCircleQuestion, MessageSquarePlus, MoreHorizontal, Pause, Pencil, Play, Plus, RotateCw, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox, Field, Input, Select, Textarea } from "@/components/ui/field";
import { Card, CardHeader, EmptyState, Skeleton } from "@/components/ui/misc";
import { Inspector, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from "@/components/ui/overlay";
import { Badge, Banner, ProvenanceChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { api } from "@/lib/ipc/api";
import { aiApi, aiKeys } from "@/lib/ipc/ai";
import { isIpcError, requestId } from "@/lib/ipc/client";
import {
  practiceApi,
  practiceKeys,
  QUESTION_TYPE_LABELS,
  ROUND_LABELS,
  type ManualQuestionInput,
  type QuestionType,
  type RoundConfig,
  type RoundStatus,
  type RoundSummary,
} from "@/lib/ipc/practice";
import { qk } from "@/lib/query";
import type { Chapter, Course, Topic } from "@/lib/ipc/types";
import { ContextDisclosure } from "@/features/documents/ContextDisclosure";
import { cn } from "@/lib/cn";

function errMsg(e: unknown) {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

const STATUS: Record<RoundStatus, { label: string; Icon: React.ComponentType<{ className?: string }> }> = {
  not_started: { label: "Not started", Icon: Circle },
  in_progress: { label: "In progress", Icon: Hourglass },
  paused: { label: "Paused", Icon: Pause },
  complete: { label: "Complete", Icon: CircleCheck },
};

function RoundStatusChip({ status }: { status: RoundStatus }) {
  const s = STATUS[status];
  return (
    <span
      className={cn(
        "inline-flex h-[22px] items-center gap-1 rounded-sm border px-2 text-caption [&_svg]:size-3",
        status === "not_started" ? "border-line text-fg-secondary" : status === "complete" ? "border-success-border bg-success-bg text-success-fg" : "border-line bg-inset text-fg-secondary",
      )}
    >
      <s.Icon aria-hidden />
      {s.label}
    </span>
  );
}

type Panel = { kind: "edit"; round: RoundSummary } | { kind: "manual"; round: RoundSummary } | { kind: "new"; chapterId: string | null } | null;

export function PracticeTab({ course }: { course: Course }) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const [panel, setPanel] = React.useState<Panel>(null);
  const rounds = useQuery({ queryKey: practiceKeys.rounds(course.id), queryFn: () => practiceApi.rounds(course.id) });
  const chapters = useQuery({ queryKey: qk.chapters(course.id), queryFn: () => api.chapters.list(course.id) });
  const topics = useQuery({ queryKey: qk.topics(course.id), queryFn: () => api.topics.list(course.id) });
  const status = useQuery({ queryKey: aiKeys.status, queryFn: aiApi.status });
  const invalidate = () => qc.invalidateQueries({ queryKey: practiceKeys.rounds(course.id) });

  const plan = useMutation({
    mutationFn: (chapterId: string) => practiceApi.createDefaultPlan(course.id, chapterId),
    onSuccess: (ids) => {
      invalidate();
      toast.success(ids.length ? `Created ${ids.length} rounds` : "All six rounds already exist");
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const mixed = useMutation({ mutationFn: () => practiceApi.createMixedWeak(course.id), onSuccess: (id) => { invalidate(); navigate(`/practice/${id}`); }, onError: (e) => toast.error(errMsg(e)) });

  const confirmed = (topics.data ?? []).filter((t) => t.inventoryStatus === "confirmed" && t.scope === "in_scope");
  const weak = confirmed.filter((t) => t.masteryStatus === "relearn" || t.masteryStatus === "redo").length;
  const byChapter = new Map<string | null, RoundSummary[]>();
  for (const r of rounds.data ?? []) {
    const k = r.roundType === "mock" || r.roundType === "review" || r.roundType === "mixed_weak" ? null : r.chapterId;
    byChapter.set(k, [...(byChapter.get(k) ?? []), r]);
  }

  if (rounds.isLoading || topics.isLoading) return <Skeleton className="h-64" />;
  if (confirmed.length === 0)
    return (
      <EmptyState
        icon={MessageCircleQuestion}
        title="No rounds yet"
        action={
          <Button variant="primary" onClick={() => navigate(`/courses/${course.id}/materials`)}>
            Review topics
          </Button>
        }
      >
        Practice needs a confirmed topic list. Review the suggested topics first.
      </EmptyState>
    );

  const aside = panel ? (
    <Inspector
      title={panel.kind === "edit" ? `Round settings` : panel.kind === "manual" ? "Write a question" : "New round"}
      onClose={() => setPanel(null)}
    >
      {panel.kind === "edit" && <RoundEditor round={panel.round} topics={confirmed} onDone={() => { setPanel(null); invalidate(); }} />}
      {panel.kind === "new" && <NewRound course={course} chapterId={panel.chapterId} chapters={chapters.data ?? []} onDone={(id) => { setPanel(null); invalidate(); toast.success("Round created"); void id; }} />}
      {panel.kind === "manual" && <ManualQuestion round={panel.round} topics={confirmed} onDone={() => { setPanel(null); invalidate(); toast.success("Question added"); }} />}
    </Inspector>
  ) : null;

  return (
    <div className="flex gap-6">
      <div className="flex min-w-0 flex-1 flex-col gap-6">
        {status.data?.isDemo && (
          <Banner tone="info" title="Demo questions and grading" actions={<Button size="sm" variant="secondary" onClick={() => navigate("/settings")}>Connect ChatGPT</Button>}>
            Without ChatGPT, questions are built from sentences in your materials and graded by keyword overlap. Everything is labelled Demo and stays on this computer.
          </Banner>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <p className="text-callout text-fg-secondary">
            {confirmed.length} confirmed topics · rounds are optional and editable — use the ones that fit your exam.
          </p>
          <ContextDisclosure courseId={course.id} purpose="questions" label="What gets sent when generating" />
          <div className="ml-auto flex gap-2">
            <Button variant="secondary" icon={<RotateCw />} onClick={() => mixed.mutate()} loading={mixed.isPending} disabled={weak === 0} title={weak === 0 ? "No topics at Relearn or Redo" : undefined}>
              Practice weak topics{weak ? ` (${weak})` : ""}
            </Button>
            <Button variant="secondary" icon={<Plus />} onClick={() => setPanel({ kind: "new", chapterId: null })}>
              New round
            </Button>
          </div>
        </div>

        {(chapters.data ?? []).map((ch) => (
          <ChapterRounds
            key={ch.id}
            course={course}
            chapter={ch}
            rounds={byChapter.get(ch.id) ?? []}
            chapterRoundCount={(rounds.data ?? []).filter((r) => r.chapterId === ch.id).length}
            hasTopics={confirmed.some((t) => t.chapterId === ch.id)}
            onPlan={() => plan.mutate(ch.id)}
            planBusy={plan.isPending && plan.variables === ch.id}
            onEdit={(r) => setPanel({ kind: "edit", round: r })}
            onManual={(r) => setPanel({ kind: "manual", round: r })}
            onChanged={invalidate}
          />
        ))}
        {(byChapter.get(null) ?? []).length > 0 && (
          <ChapterRounds
            course={course}
            chapter={null}
            rounds={byChapter.get(null) ?? []}
            chapterRoundCount={0}
            hasTopics
            onPlan={() => {}}
            planBusy={false}
            onEdit={(r) => setPanel({ kind: "edit", round: r })}
            onManual={(r) => setPanel({ kind: "manual", round: r })}
            onChanged={invalidate}
          />
        )}
      </div>
      {aside}
    </div>
  );
}

function ChapterRounds({
  course,
  chapter,
  rounds,
  chapterRoundCount,
  hasTopics,
  onPlan,
  planBusy,
  onEdit,
  onManual,
  onChanged,
}: {
  course: Course;
  chapter: Chapter | null;
  rounds: RoundSummary[];
  chapterRoundCount: number;
  hasTopics: boolean;
  onPlan: () => void;
  planBusy: boolean;
  onEdit: (r: RoundSummary) => void;
  onManual: (r: RoundSummary) => void;
  onChanged: () => void;
}) {
  return (
    <Card>
      <CardHeader
        title={chapter ? chapter.name : "Course-wide rounds"}
        actions={
          chapter && hasTopics && chapterRoundCount < 6 ? (
            <Button size="sm" variant="secondary" icon={<ListPlus />} onClick={onPlan} loading={planBusy}>
              {rounds.length === 0 ? "Create the six-round plan" : "Add missing rounds"}
            </Button>
          ) : undefined
        }
      />
      {!hasTopics ? (
        <p className="px-5 py-4 text-callout text-fg-secondary">
          No confirmed topics in this chapter yet.{" "}
          <Link to={`/courses/${course.id}/materials`} className="text-accent-text hover:underline [cursor:pointer]">
            Review topics
          </Link>
        </p>
      ) : rounds.length === 0 ? (
        <p className="px-5 py-4 text-callout text-fg-secondary">No rounds yet. The default plan moves from definitions to a cumulative mock; you can edit or skip any round.</p>
      ) : (
        <ul className="divide-y divide-line-subtle">
          {rounds.map((r) => (
            <RoundRow key={r.id} course={course} round={r} onEdit={() => onEdit(r)} onManual={() => onManual(r)} onChanged={onChanged} />
          ))}
        </ul>
      )}
    </Card>
  );
}

function RoundRow({ round: r, onEdit, onManual, onChanged }: { course: Course; round: RoundSummary; onEdit: () => void; onManual: () => void; onChanged: () => void }) {
  const navigate = useNavigate();
  const rid = React.useRef<string | null>(null);
  const generate = useMutation({
    mutationFn: () => {
      rid.current ??= requestId();
      return practiceApi.generate(r.id, rid.current);
    },
    onSuccess: (out) => {
      rid.current = null;
      onChanged();
      const extra = [out.rejected ? `${out.rejected} rejected by validation` : null, out.nearDuplicates ? `${out.nearDuplicates} similar to existing ones` : null].filter(Boolean).join(", ");
      if (out.created === 0) toast.info(`No new questions${extra ? ` (${extra})` : ""} — they matched existing ones.`);
      else toast.success(`Added ${out.created} question${out.created === 1 ? "" : "s"}${out.isDemo ? " (Demo)" : ""}${extra ? ` · ${extra}` : ""}`);
    },
    onError: (e) => {
      rid.current = null;
      toast.error(errMsg(e));
    },
  });
  const archive = useMutation({ mutationFn: () => practiceApi.archiveRound(r.id), onSuccess: onChanged, onError: (e) => toast.error(errMsg(e)) });
  const pct = r.total > 0 ? `${r.attempted}/${r.total} attempted · ${r.independent} independent` : "No questions yet";
  return (
    <li className="flex flex-wrap items-center gap-3 px-5 py-3">
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className="truncate text-body font-medium text-fg">{r.title}</span>
          <RoundStatusChip status={r.status} />
          {r.roundType !== "custom" && r.title !== ROUND_LABELS[r.roundType] && <Badge>{ROUND_LABELS[r.roundType]}</Badge>}
        </div>
        <p className="mt-0.5 text-caption font-normal tabular-nums text-fg-tertiary">
          {pct}
          {r.config.questionTypes.length > 0 && ` · ${r.config.questionTypes.map((t) => QUESTION_TYPE_LABELS[t]).join(", ")}`}
        </p>
      </div>
      {r.total === 0 ? (
        <Button size="sm" variant="secondary" icon={<MessageSquarePlus />} onClick={() => generate.mutate()} loading={generate.isPending}>
          Generate questions
        </Button>
      ) : (
        <Button size="sm" variant="secondary" icon={<Play />} onClick={() => navigate(`/practice/${r.id}`)}>
          {r.status === "in_progress" || r.status === "paused" ? "Resume" : r.status === "complete" ? "Review" : "Start"}
        </Button>
      )}
      <Menu>
        <MenuTrigger asChild>
          <Button size="icon-sm" variant="ghost" aria-label={`Actions for ${r.title}`}>
            <MoreHorizontal />
          </Button>
        </MenuTrigger>
        <MenuContent>
          <MenuItem icon={<Pencil />} onSelect={onEdit}>
            Round settings
          </MenuItem>
          {r.total > 0 && (
            <MenuItem icon={<MessageSquarePlus />} onSelect={() => generate.mutate()}>
              Generate more questions
            </MenuItem>
          )}
          <MenuItem icon={<Plus />} onSelect={onManual}>
            Write a question
          </MenuItem>
          <MenuSeparator />
          <MenuItem icon={<Archive />} destructive onSelect={() => archive.mutate()}>
            Archive round
          </MenuItem>
        </MenuContent>
      </Menu>
    </li>
  );
}

function ConfigFields({ cfg, setCfg, topics }: { cfg: RoundConfig; setCfg: (c: RoundConfig) => void; topics: Topic[] }) {
  const types: QuestionType[] = ["written", "mcq", "case", "calculation"];
  return (
    <>
      <div className="grid grid-cols-2 gap-4">
        <Field label="Questions per batch" htmlFor="cfg-count">
          <Input id="cfg-count" inputMode="numeric" value={String(cfg.questionCount)} onChange={(e) => setCfg({ ...cfg, questionCount: Number(e.target.value) || 0 })} />
        </Field>
        <Field label="Points per question" htmlFor="cfg-points">
          <Input id="cfg-points" inputMode="decimal" value={String(cfg.maxPoints)} onChange={(e) => setCfg({ ...cfg, maxPoints: Number(e.target.value) || 0 })} />
        </Field>
      </div>
      <Field label="Question types">
        <div className="flex flex-wrap gap-x-4 gap-y-2">
          {types.map((t) => (
            <Checkbox
              key={t}
              label={QUESTION_TYPE_LABELS[t]}
              checked={cfg.questionTypes.includes(t)}
              onChange={(v) => setCfg({ ...cfg, questionTypes: v ? [...cfg.questionTypes, t] : cfg.questionTypes.filter((x) => x !== t) })}
            />
          ))}
        </div>
      </Field>
      <Field label="Difficulty" htmlFor="cfg-diff" optional>
        <Select id="cfg-diff" value={cfg.difficulty ?? ""} onChange={(e) => setCfg({ ...cfg, difficulty: e.target.value ? Number(e.target.value) : null })}>
          <option value="">Mixed</option>
          {[1, 2, 3, 4, 5].map((n) => (
            <option key={n} value={n}>
              {n}
            </option>
          ))}
        </Select>
      </Field>
      <Field label="Sources for this round" htmlFor="cfg-policy" help="Overrides the course setting for this round only.">
        <Select id="cfg-policy" value={cfg.sourcePolicy ?? ""} onChange={(e) => setCfg({ ...cfg, sourcePolicy: (e.target.value || null) as RoundConfig["sourcePolicy"] })}>
          <option value="">Use the course setting</option>
          <option value="strict">Strict — selected sources only</option>
          <option value="exam_only">Exam scope — examinable material</option>
          <option value="general">General — outside knowledge labeled</option>
        </Select>
      </Field>
      <Field label="Topics" help={cfg.topicIds.length ? `${cfg.topicIds.length} selected` : "None selected: all confirmed topics in scope are used."}>
        <div className="max-h-56 overflow-y-auto rounded-md border border-line p-2">
          {topics.map((t) => (
            <Checkbox
              key={t.id}
              label={t.title}
              checked={cfg.topicIds.includes(t.id)}
              onChange={(v) => setCfg({ ...cfg, topicIds: v ? [...cfg.topicIds, t.id] : cfg.topicIds.filter((x) => x !== t.id) })}
            />
          ))}
        </div>
      </Field>
    </>
  );
}

function RoundEditor({ round, topics, onDone }: { round: RoundSummary; topics: Topic[]; onDone: () => void }) {
  const [title, setTitle] = React.useState(round.title);
  const [cfg, setCfg] = React.useState<RoundConfig>(round.config);
  const save = useMutation({ mutationFn: () => practiceApi.updateRound(round.id, { title, config: cfg }), onSuccess: onDone, onError: (e) => toast.error(errMsg(e)) });
  return (
    <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
      <Field label="Title" htmlFor="round-title">
        <Input id="round-title" value={title} onChange={(e) => setTitle(e.target.value)} />
      </Field>
      <ConfigFields cfg={cfg} setCfg={setCfg} topics={topics.filter((t) => !round.chapterId || round.roundType === "mock" || t.chapterId === round.chapterId || cfg.topicIds.includes(t.id))} />
      <div className="flex justify-end">
        <Button type="submit" variant="primary" loading={save.isPending}>
          Save round
        </Button>
      </div>
    </form>
  );
}

function NewRound({ course, chapterId, chapters, onDone }: { course: Course; chapterId: string | null; chapters: Chapter[]; onDone: (id: string) => void }) {
  const [ch, setCh] = React.useState<string>(chapterId ?? "");
  const [type, setType] = React.useState<RoundSummary["roundType"]>("custom");
  const [title, setTitle] = React.useState("");
  const create = useMutation({
    mutationFn: () => practiceApi.createRound(course.id, { chapterId: ch || null, roundType: type, title: title || null }),
    onSuccess: onDone,
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); create.mutate(); }}>
      <Field label="Chapter" htmlFor="new-ch">
        <Select id="new-ch" value={ch} onChange={(e) => setCh(e.target.value)}>
          <option value="">Whole course</option>
          {chapters.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </Select>
      </Field>
      <Field label="Round type" htmlFor="new-type">
        <Select id="new-type" value={type} onChange={(e) => setType(e.target.value as RoundSummary["roundType"])}>
          {(["definitions", "comparisons", "lists", "cases", "application", "mock", "custom"] as const).map((t) => (
            <option key={t} value={t}>
              {ROUND_LABELS[t]}
            </option>
          ))}
        </Select>
      </Field>
      <Field label="Title" htmlFor="new-title" optional>
        <Input id="new-title" value={title} onChange={(e) => setTitle(e.target.value)} placeholder={ROUND_LABELS[type]} />
      </Field>
      <div className="flex justify-end">
        <Button type="submit" variant="primary" loading={create.isPending}>
          Create round
        </Button>
      </div>
    </form>
  );
}

function ManualQuestion({ round, topics, onDone }: { round: RoundSummary; topics: Topic[]; onDone: () => void }) {
  const [q, setQ] = React.useState<ManualQuestionInput>({ text: "", qtype: "written", rubric: [{ expected: "", points: 2, topicId: null }], choices: ["", ""], correctChoices: [0], topicIds: [], rationale: "" });
  const create = useMutation({ mutationFn: () => practiceApi.createManual(round.id, q), onSuccess: onDone, onError: (e) => toast.error(errMsg(e)) });
  const total = q.rubric.reduce((n, r) => n + (Number(r.points) || 0), 0);
  return (
    <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); create.mutate(); }}>
      <Field label="Question" htmlFor="mq-text">
        <Textarea id="mq-text" rows={3} className="font-serif" value={q.text} onChange={(e) => setQ({ ...q, text: e.target.value })} />
      </Field>
      <Field label="Type" htmlFor="mq-type">
        <Select id="mq-type" value={q.qtype} onChange={(e) => setQ({ ...q, qtype: e.target.value as QuestionType })}>
          {(Object.keys(QUESTION_TYPE_LABELS) as QuestionType[]).map((t) => (
            <option key={t} value={t}>
              {QUESTION_TYPE_LABELS[t]}
            </option>
          ))}
        </Select>
      </Field>
      {q.qtype === "mcq" && (
        <Field label="Options" help="Select the correct option.">
          <div className="flex flex-col gap-2">
            {q.choices.map((c, i) => (
              <div key={i} className="flex items-center gap-2">
                <input type="radio" name="mq-correct" aria-label={`Option ${i + 1} is correct`} checked={q.correctChoices.includes(i)} onChange={() => setQ({ ...q, correctChoices: [i] })} />
                <Input inputSize="sm" value={c} onChange={(e) => setQ({ ...q, choices: q.choices.map((x, j) => (j === i ? e.target.value : x)) })} aria-label={`Option ${i + 1}`} />
                {q.choices.length > 2 && (
                  <Button size="icon-sm" variant="ghost" aria-label={`Remove option ${i + 1}`} onClick={() => setQ({ ...q, choices: q.choices.filter((_, j) => j !== i), correctChoices: [0] })}>
                    <Trash2 />
                  </Button>
                )}
              </div>
            ))}
            {q.choices.length < 6 && (
              <Button size="sm" variant="ghost" icon={<Plus />} onClick={() => setQ({ ...q, choices: [...q.choices, ""] })}>
                Add option
              </Button>
            )}
          </div>
        </Field>
      )}
      <Field label={`Marking rubric · ${total} pts`} help="Each point the grader should look for. Points add up to the question's total.">
        <div className="flex flex-col gap-2">
          {q.rubric.map((r, i) => (
            <div key={i} className="flex flex-col gap-1.5 rounded-md bg-inset p-2">
              <div className="flex gap-2">
                <Input inputSize="sm" value={r.expected} placeholder="Expected element" aria-label={`Rubric item ${i + 1}`} onChange={(e) => setQ({ ...q, rubric: q.rubric.map((x, j) => (j === i ? { ...x, expected: e.target.value } : x)) })} />
                <Input inputSize="sm" className="w-16 text-right tabular-nums" value={String(r.points)} aria-label={`Points for rubric item ${i + 1}`} onChange={(e) => setQ({ ...q, rubric: q.rubric.map((x, j) => (j === i ? { ...x, points: Number(e.target.value) || 0 } : x)) })} />
                {q.rubric.length > 1 && (
                  <Button size="icon-sm" variant="ghost" aria-label={`Remove rubric item ${i + 1}`} onClick={() => setQ({ ...q, rubric: q.rubric.filter((_, j) => j !== i) })}>
                    <Trash2 />
                  </Button>
                )}
              </div>
              <Select inputSize="sm" aria-label={`Topic for rubric item ${i + 1}`} value={r.topicId ?? ""} onChange={(e) => setQ({ ...q, rubric: q.rubric.map((x, j) => (j === i ? { ...x, topicId: e.target.value || null } : x)) })}>
                <option value="">No specific topic</option>
                {topics.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.title}
                  </option>
                ))}
              </Select>
            </div>
          ))}
          <Button size="sm" variant="ghost" icon={<Plus />} onClick={() => setQ({ ...q, rubric: [...q.rubric, { expected: "", points: 1, topicId: null }] })}>
            Add rubric item
          </Button>
        </div>
      </Field>
      <Field label="Topics" help="Mastery for these topics is updated from the answers.">
        <div className="max-h-40 overflow-y-auto rounded-md border border-line p-2">
          {topics.map((t) => (
            <Checkbox key={t.id} label={t.title} checked={q.topicIds.includes(t.id)} onChange={(v) => setQ({ ...q, topicIds: v ? [...q.topicIds, t.id] : q.topicIds.filter((x) => x !== t.id) })} />
          ))}
        </div>
      </Field>
      <Field label="Explanation" htmlFor="mq-rat" optional>
        <Textarea id="mq-rat" rows={2} value={q.rationale} onChange={(e) => setQ({ ...q, rationale: e.target.value })} />
      </Field>
      <p className="flex items-center gap-1.5 text-caption font-normal text-fg-tertiary">
        <ProvenanceChip kind="edited" label="Written by you" /> Shown as yours; not checked against sources.
      </p>
      <div className="flex justify-end">
        <Button type="submit" variant="primary" loading={create.isPending} disabled={!q.text.trim() || total <= 0}>
          Add question
        </Button>
      </div>
    </form>
  );
}
