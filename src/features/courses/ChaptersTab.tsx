import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, ArrowDown, ArrowUp, Check, CircleDotDashed, ListPlus, MoreHorizontal, Pencil, Plus, Trash2, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Input, Select, Textarea } from "@/components/ui/field";
import { Card, CardHeader, EmptyState, Segmented, SectionLabel } from "@/components/ui/misc";
import { Menu, MenuContent, MenuItem, MenuTrigger, Tooltip } from "@/components/ui/overlay";
import { Badge, MasteryDistribution, ProvenanceChip, StatusChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { isIpcError } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import type { Chapter, ConceptType, Course, ReadingState, Topic, TopicInput } from "@/lib/ipc/types";
import { MaterialsPanel } from "@/features/documents/MaterialsPanel";
import { InventoryProposer } from "@/features/documents/InventoryProposer";

export const CONCEPT_LABELS: Record<ConceptType, string> = {
  definition: "Definition",
  comparison: "Comparison",
  framework: "Framework",
  list: "List",
  case: "Case",
  formula: "Formula",
  graph: "Graph",
  procedure: "Procedure",
  exception: "Exception",
  application: "Application",
  other: "Other",
};

function errMsg(e: unknown) {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

export function ChaptersTab({ course }: { course: Course }) {
  const qc = useQueryClient();
  const chapters = useQuery({ queryKey: qk.chapters(course.id), queryFn: () => api.chapters.list(course.id) });
  const [selected, setSelected] = React.useState<string | null>(null);
  const [newName, setNewName] = React.useState("");
  const list = chapters.data ?? [];
  const current = list.find((c) => c.id === selected) ?? null;

  React.useEffect(() => {
    if (selected && !list.some((c) => c.id === selected)) setSelected(null);
  }, [list, selected]);

  const invalidate = () => {
    qc.invalidateQueries({ queryKey: qk.chapters(course.id) });
    qc.invalidateQueries({ queryKey: qk.coursesAll });
    qc.invalidateQueries({ queryKey: qk.topics(course.id) });
  };
  const create = useMutation({
    mutationFn: () => api.chapters.create(course.id, newName),
    onSuccess: (id) => {
      setNewName("");
      invalidate();
      setSelected(id);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const reorder = useMutation({
    mutationFn: (ids: string[]) => api.chapters.reorder(course.id, ids),
    onSuccess: invalidate,
    onError: (e) => toast.error(errMsg(e)),
  });
  const move = (idx: number, dir: -1 | 1) => {
    const ids = list.map((c) => c.id);
    const j = idx + dir;
    if (j < 0 || j >= ids.length) return;
    [ids[idx], ids[j]] = [ids[j]!, ids[idx]!];
    reorder.mutate(ids);
  };
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = document.documentElement.dataset.platform === "macos" ? e.metaKey : e.ctrlKey;
      if (!selected || !mod || !e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
      e.preventDefault();
      const idx = list.findIndex((c) => c.id === selected);
      if (idx >= 0) move(idx, e.key === "ArrowUp" ? -1 : 1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  return (
    <div className="grid grid-cols-[300px_minmax(0,1fr)] items-start gap-6">
      <Card className="overflow-hidden">
        <CardHeader title="Chapters" />
        <ol className="flex flex-col p-1.5" aria-label="Chapters">
          <li>
            <button
              type="button"
              onClick={() => setSelected(null)}
              className={cn(
                "flex h-8 w-full items-center rounded-sm px-2 text-left text-callout text-fg-secondary hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus",
                selected === null && "bg-selected font-medium text-fg",
              )}
            >
              Whole course
            </button>
          </li>
          {list.map((ch, i) => (
            <li key={ch.id} className="group flex items-center gap-1">
              <button
                type="button"
                onClick={() => setSelected(ch.id)}
                aria-current={selected === ch.id || undefined}
                className={cn(
                  "flex min-h-8 min-w-0 flex-1 items-center gap-2 rounded-sm px-2 py-1 text-left text-callout text-fg hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus",
                  selected === ch.id && "bg-selected font-medium",
                )}
              >
                <span className="w-5 shrink-0 text-caption tabular-nums text-fg-tertiary">{i + 1}</span>
                <span className="min-w-0 flex-1 truncate">{ch.name}</span>
                <MasteryDistribution counts={ch.statusCounts} />
              </button>
              <div className={cn("flex shrink-0 flex-col", selected === ch.id ? "visible" : "invisible group-focus-within:visible")}>
                <button type="button" aria-label={`Move ${ch.name} up`} disabled={i === 0} onClick={() => move(i, -1)} className="rounded-xs p-px text-fg-tertiary hover:bg-hover hover:text-fg disabled:opacity-30">
                  <ArrowUp className="size-3" />
                </button>
                <button type="button" aria-label={`Move ${ch.name} down`} disabled={i === list.length - 1} onClick={() => move(i, 1)} className="rounded-xs p-px text-fg-tertiary hover:bg-hover hover:text-fg disabled:opacity-30">
                  <ArrowDown className="size-3" />
                </button>
              </div>
            </li>
          ))}
        </ol>
        <form
          className="flex gap-1.5 border-t border-line-subtle p-2"
          onSubmit={(e) => {
            e.preventDefault();
            if (newName.trim()) create.mutate();
          }}
        >
          <Input inputSize="sm" value={newName} onChange={(e) => setNewName(e.target.value)} placeholder="Add chapter or lesson" aria-label="New chapter name" />
          <Button type="submit" size="icon-sm" variant="secondary" aria-label="Add chapter" disabled={!newName.trim()} loading={create.isPending}>
            <Plus />
          </Button>
        </form>
      </Card>

      <div className="flex min-w-0 flex-col gap-6">
        {current && <ChapterHeader chapter={current} onChanged={invalidate} />}
        <TopicInventory course={course} chapterId={current?.id ?? null} chapters={list} />
        <MaterialsPanel course={course} chapterId={current?.id ?? null} chapters={list} />
      </div>
    </div>
  );
}

function ChapterHeader({ chapter, onChanged }: { chapter: Chapter; onChanged: () => void }) {
  const [editing, setEditing] = React.useState(false);
  const [name, setName] = React.useState(chapter.name);
  React.useEffect(() => setName(chapter.name), [chapter.name]);
  const update = useMutation({
    mutationFn: (patch: { name?: string; readingState?: ReadingState }) => api.chapters.update(chapter.id, patch),
    onSuccess: () => {
      setEditing(false);
      onChanged();
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const archive = useMutation({
    mutationFn: () => api.chapters.setArchived(chapter.id, true),
    onSuccess: () => {
      onChanged();
      toast.success(`Archived ${chapter.name}`, { label: "Undo", run: () => api.chapters.setArchived(chapter.id, false).then(onChanged) });
    },
  });
  return (
    <div className="flex flex-wrap items-center gap-3">
      {editing ? (
        <form
          className="flex items-center gap-1.5"
          onSubmit={(e) => {
            e.preventDefault();
            update.mutate({ name });
          }}
        >
          <Input value={name} onChange={(e) => setName(e.target.value)} autoFocus aria-label="Chapter name" className="w-80" />
          <Button type="submit" size="icon" variant="secondary" aria-label="Save name">
            <Check />
          </Button>
          <Button size="icon" variant="ghost" aria-label="Cancel rename" onClick={() => setEditing(false)}>
            <X />
          </Button>
        </form>
      ) : (
        <div>
          <h2 className="text-title-2 text-fg">{chapter.name}</h2>
          <p className="text-caption font-normal text-fg-tertiary">Reading progress is tracked separately from mastery.</p>
        </div>
      )}
      <Segmented<ReadingState>
        label="Reading state"
        value={chapter.readingState}
        onChange={(v) => update.mutate({ readingState: v })}
        options={[
          { value: "unread", label: "Unread" },
          { value: "in_progress", label: "Reading" },
          { value: "read", label: "Read" },
        ]}
      />
      <div className="ml-auto">
        <Menu>
          <MenuTrigger asChild>
            <Button variant="ghost" size="icon-sm" aria-label="Chapter actions">
              <MoreHorizontal />
            </Button>
          </MenuTrigger>
          <MenuContent>
            <MenuItem icon={<Pencil />} onSelect={() => setEditing(true)}>
              Rename
            </MenuItem>
            <MenuItem icon={<Archive />} onSelect={() => archive.mutate()}>
              Archive chapter
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>
    </div>
  );
}

const emptyTopic = (chapterId: string | null): TopicInput => ({ chapterId, title: "", conceptType: "definition", scope: "in_scope", difficulty: null, expectedMinutes: null, notes: "" });

export function TopicInventory({ course, chapterId, chapters }: { course: Course; chapterId: string | null; chapters: Chapter[] }) {
  const qc = useQueryClient();
  const topics = useQuery({ queryKey: qk.topics(course.id), queryFn: () => api.topics.list(course.id) });
  const [adding, setAdding] = React.useState(false);
  const [draft, setDraft] = React.useState<TopicInput>(emptyTopic(chapterId));
  const [editingId, setEditingId] = React.useState<string | null>(null);
  React.useEffect(() => setDraft(emptyTopic(chapterId)), [chapterId]);

  const all = (topics.data ?? []).filter((t) => chapterId === null || t.chapterId === chapterId);
  const proposed = all.filter((t) => t.inventoryStatus === "proposed");
  const confirmed = all.filter((t) => t.inventoryStatus === "confirmed");
  const chapterName = (id: string | null) => chapters.find((c) => c.id === id)?.name ?? "No chapter";

  const invalidate = () => {
    qc.invalidateQueries({ queryKey: qk.topics(course.id) });
    qc.invalidateQueries({ queryKey: qk.chapters(course.id) });
    qc.invalidateQueries({ queryKey: qk.coursesAll });
  };
  const create = useMutation({
    mutationFn: () => api.topics.create(course.id, draft),
    onSuccess: () => {
      invalidate();
      setDraft(emptyTopic(chapterId));
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const setStatus = useMutation({
    mutationFn: ({ ids, status }: { ids: string[]; status: "confirmed" | "rejected" }) => api.topics.setStatus(course.id, ids, status),
    onSuccess: (_, v) => {
      invalidate();
      toast.success(`${v.status === "confirmed" ? "Confirmed" : "Rejected"} ${v.ids.length} topic${v.ids.length === 1 ? "" : "s"}`);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const archive = useMutation({ mutationFn: (id: string) => api.topics.archive(id), onSuccess: invalidate, onError: (e) => toast.error(errMsg(e)) });

  return (
    <Card>
      <CardHeader
        title={`Topic inventory${chapterId ? "" : " — whole course"}`}
        actions={
          <>
            <InventoryProposer course={course} chapterId={chapterId} onProposed={invalidate} />
            <Button size="sm" variant="secondary" icon={<ListPlus />} onClick={() => setAdding((a) => !a)} aria-expanded={adding}>
              Add topic
            </Button>
          </>
        }
      />
      <div className="p-5">
        <p className="mb-4 text-caption font-normal text-fg-tertiary">
          Coverage and mastery are measured against confirmed, in-scope topics. Finishing a round never marks material as covered on its own.
        </p>
        {adding && (
          <form
            className="mb-5 grid grid-cols-[1fr_160px_120px] items-end gap-3 rounded-md bg-inset p-3"
            onSubmit={(e) => {
              e.preventDefault();
              create.mutate();
            }}
          >
            <Field label="Topic" htmlFor="topic-title">
              <Input id="topic-title" value={draft.title} onChange={(e) => setDraft({ ...draft, title: e.target.value })} placeholder="e.g. WACC — definition and components" autoFocus />
            </Field>
            <Field label="Type" htmlFor="topic-type">
              <Select id="topic-type" value={draft.conceptType ?? "other"} onChange={(e) => setDraft({ ...draft, conceptType: e.target.value as ConceptType })}>
                {Object.entries(CONCEPT_LABELS).map(([k, v]) => (
                  <option key={k} value={k}>
                    {v}
                  </option>
                ))}
              </Select>
            </Field>
            <Button type="submit" variant="primary" disabled={!draft.title.trim()} loading={create.isPending}>
              Add
            </Button>
            {chapterId === null && (
              <Field label="Chapter" htmlFor="topic-chapter" className="col-span-3">
                <Select id="topic-chapter" value={draft.chapterId ?? ""} onChange={(e) => setDraft({ ...draft, chapterId: e.target.value || null })}>
                  <option value="">No chapter</option>
                  {chapters.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </Select>
              </Field>
            )}
          </form>
        )}

        {proposed.length > 0 && (
          <section className="mb-5 rounded-md border border-dashed border-accent-soft-border bg-accent-soft/40 p-3" aria-label="Proposed topics">
            <div className="mb-2 flex items-center gap-2">
              <CircleDotDashed className="size-4 text-accent-text" aria-hidden />
              <h3 className="flex items-center gap-2 text-callout font-semibold text-fg">
                {proposed.length} proposed
                {proposed.some((t) => t.origin === "demo") && <ProvenanceChip kind="demo" />}
                <span className="font-normal text-fg-secondary">— review before they count</span>
              </h3>
              <div className="ml-auto flex gap-1.5">
                <Button size="sm" variant="ghost" onClick={() => setStatus.mutate({ ids: proposed.map((t) => t.id), status: "rejected" })}>
                  Reject all
                </Button>
                <Button size="sm" variant="secondary" icon={<Check />} onClick={() => setStatus.mutate({ ids: proposed.map((t) => t.id), status: "confirmed" })}>
                  Confirm all {proposed.length}
                </Button>
              </div>
            </div>
            <ul className="divide-y divide-line-subtle">
              {proposed.map((t) => (
                <li key={t.id} className="flex items-center gap-2 py-1.5">
                  <span className="min-w-0 flex-1 truncate text-body text-fg">{t.title}</span>
                  <Badge>{CONCEPT_LABELS[t.conceptType]}</Badge>
                  {t.origin === "ai" && <ProvenanceChip kind="generated" />}
                  {t.sourceChunkIds.length > 0 && <span className="text-caption text-fg-tertiary">{t.sourceChunkIds.length === 1 ? "1 source" : `${t.sourceChunkIds.length} sources`}</span>}
                  <Tooltip content="Confirm topic">
                    <Button size="icon-sm" variant="ghost" aria-label={`Confirm ${t.title}`} onClick={() => setStatus.mutate({ ids: [t.id], status: "confirmed" })}>
                      <Check />
                    </Button>
                  </Tooltip>
                  <Tooltip content="Reject topic">
                    <Button size="icon-sm" variant="ghost" aria-label={`Reject ${t.title}`} onClick={() => setStatus.mutate({ ids: [t.id], status: "rejected" })}>
                      <X />
                    </Button>
                  </Tooltip>
                </li>
              ))}
            </ul>
          </section>
        )}

        {confirmed.length === 0 && proposed.length === 0 ? (
          <EmptyState icon={ListPlus} title="No topics yet" className="pt-6">
            Add the concepts this {chapterId ? "chapter" : "course"} covers, or generate suggestions from imported materials.
          </EmptyState>
        ) : (
          confirmed.length > 0 && (
            <>
              <SectionLabel className="mb-1">Confirmed · {confirmed.length}</SectionLabel>
              <ul className="divide-y divide-line-subtle">
                {confirmed.map((t) =>
                  editingId === t.id ? (
                    <TopicEditRow key={t.id} topic={t} chapters={chapters} onDone={() => { setEditingId(null); invalidate(); }} />
                  ) : (
                    <li key={t.id} className="flex h-10 items-center gap-2">
                      <span className="min-w-0 flex-1 truncate text-body text-fg">{t.title}</span>
                      {chapterId === null && <span className="max-w-40 truncate text-caption text-fg-tertiary">{chapterName(t.chapterId)}</span>}
                      {t.scope !== "in_scope" && <Badge>{t.scope === "out_of_scope" ? "Out of scope" : "Scope unknown"}</Badge>}
                      <Badge>{CONCEPT_LABELS[t.conceptType]}</Badge>
                      <span className="flex w-[136px] justify-end">
                        <StatusChip status={t.masteryStatus} ambiguous={t.masteryAmbiguous} />
                      </span>
                      <Menu>
                        <MenuTrigger asChild>
                          <Button size="icon-sm" variant="ghost" aria-label={`Actions for ${t.title}`}>
                            <MoreHorizontal />
                          </Button>
                        </MenuTrigger>
                        <MenuContent>
                          <MenuItem icon={<Pencil />} onSelect={() => setEditingId(t.id)}>
                            Edit
                          </MenuItem>
                          <MenuItem icon={<Trash2 />} destructive onSelect={() => archive.mutate(t.id)}>
                            Remove from inventory
                          </MenuItem>
                        </MenuContent>
                      </Menu>
                    </li>
                  ),
                )}
              </ul>
            </>
          )
        )}
      </div>
    </Card>
  );
}

function TopicEditRow({ topic, chapters, onDone }: { topic: Topic; chapters: Chapter[]; onDone: () => void }) {
  const [d, setD] = React.useState<TopicInput>({
    chapterId: topic.chapterId,
    title: topic.title,
    conceptType: topic.conceptType,
    scope: topic.scope,
    difficulty: topic.difficulty,
    expectedMinutes: topic.expectedMinutes,
    notes: topic.notes,
  });
  const save = useMutation({ mutationFn: () => api.topics.update(topic.id, d), onSuccess: onDone, onError: (e) => toast.error(errMsg(e)) });
  return (
    <li className="grid grid-cols-2 gap-3 rounded-md bg-inset p-3">
      <Field label="Topic" className="col-span-2">
        <Input value={d.title} onChange={(e) => setD({ ...d, title: e.target.value })} />
      </Field>
      <Field label="Chapter">
        <Select value={d.chapterId ?? ""} onChange={(e) => setD({ ...d, chapterId: e.target.value || null })}>
          <option value="">No chapter</option>
          {chapters.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </Select>
      </Field>
      <Field label="Type">
        <Select value={d.conceptType ?? "other"} onChange={(e) => setD({ ...d, conceptType: e.target.value as ConceptType })}>
          {Object.entries(CONCEPT_LABELS).map(([k, v]) => (
            <option key={k} value={k}>
              {v}
            </option>
          ))}
        </Select>
      </Field>
      <Field label="Scope">
        <Select value={d.scope ?? "in_scope"} onChange={(e) => setD({ ...d, scope: e.target.value as Topic["scope"] })}>
          <option value="in_scope">In scope</option>
          <option value="out_of_scope">Out of scope</option>
          <option value="unknown">Unknown</option>
        </Select>
      </Field>
      <Field label="Difficulty" optional>
        <Select value={d.difficulty ?? ""} onChange={(e) => setD({ ...d, difficulty: e.target.value ? Number(e.target.value) : null })}>
          <option value="">Not set</option>
          {[1, 2, 3, 4, 5].map((n) => (
            <option key={n} value={n}>
              {n}
            </option>
          ))}
        </Select>
      </Field>
      <Field label="Notes" optional className="col-span-2">
        <Textarea rows={2} value={d.notes ?? ""} onChange={(e) => setD({ ...d, notes: e.target.value })} />
      </Field>
      <div className="col-span-2 flex justify-end gap-2">
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button variant="primary" loading={save.isPending} onClick={() => save.mutate()}>
          Save topic
        </Button>
      </div>
    </li>
  );
}
