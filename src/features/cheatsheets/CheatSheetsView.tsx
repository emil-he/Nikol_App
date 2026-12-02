import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  ArrowDown,
  ArrowUp,
  Bot,
  Download,
  FilePlus2,
  MoreHorizontal,
  NotebookPen,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Trash2,
  Wand,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, SearchInput, Select, Textarea, Input } from "@/components/ui/field";
import { Card, EmptyState, ErrorState, Segmented, Skeleton } from "@/components/ui/misc";
import { Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Popover, PopoverContent, PopoverTrigger, Tooltip } from "@/components/ui/overlay";
import { useLocation, useNavigate } from "react-router-dom";
import { StatusChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { requestId } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import { matchesShortcut } from "@/lib/platform";
import { blankDraft, cheatApi, cheatKeys, type CheatDraft, type CheatEntry, type CheatSheet, type CheatView, type EntryQuery } from "@/lib/ipc/cheatsheets";
import type { MasteryStatus } from "@/lib/ipc/types";
import { SourceChip } from "@/features/documents/SourceChip";
import { ContextDisclosure } from "@/features/documents/ContextDisclosure";
import { CategoryBadge, EntryForm, EntryProvenance, RichText, errMsg } from "./parts";

const VIEWS: { value: CheatView; label: string }[] = [
  { value: "all", label: "All" },
  { value: "chapters", label: "Chapters" },
  { value: "weak", label: "Weak topics" },
  { value: "formulas", label: "Formulas" },
  { value: "definitions", label: "Definitions" },
  { value: "condensed", label: "Exam review" },
];

const VIEW_HELP: Record<CheatView, string> = {
  all: "",
  chapters: "Entries linked to the chapters you pick.",
  weak: "Entries for topics currently marked Relearn or Redo.",
  formulas: "Formula entries and anything containing math.",
  definitions: "Definition entries only.",
  condensed: "Pinned entries plus definitions and formulas, in a compact layout for last-minute review.",
};

function EntryCard({
  entry,
  compact,
  sheets,
  canReorder,
  onMove,
}: {
  entry: CheatEntry;
  compact: boolean;
  sheets: CheatSheet[];
  canReorder: boolean;
  onMove: (dir: -1 | 1) => void;
}) {
  const qc = useQueryClient();
  const [mode, setMode] = React.useState<"view" | "edit">("view");
  const [proposal, setProposal] = React.useState<CheatDraft | null>(null);
  const invalidate = () => qc.invalidateQueries({ queryKey: cheatKeys.all });
  const pin = useMutation({ mutationFn: () => cheatApi.setPinned(entry.id, !entry.pinned), onSuccess: invalidate, onError: (e) => toast.error(errMsg(e)) });
  const archive = useMutation({
    mutationFn: () => cheatApi.archive(entry.id, true),
    onSuccess: () => {
      invalidate();
      toast.success("Entry removed", { label: "Undo", run: () => cheatApi.archive(entry.id, false).then(invalidate) });
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const addAnswer = useMutation({
    mutationFn: () => cheatApi.addAnswer(entry.id),
    onSuccess: () => {
      invalidate();
      toast.success("Answer added");
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const regenerate = useMutation({
    mutationFn: () => cheatApi.suggest({ courseId: entry.courseId, topicId: entry.topicId, chapterId: entry.chapterId, entryId: entry.id }),
    onSuccess: setProposal,
    onError: (e) => toast.error(errMsg(e)),
  });
  const applyProposal = useMutation({
    mutationFn: (how: "replace" | "append") =>
      cheatApi.update(entry.id, {
        title: entry.title,
        bodyHtml: how === "replace" ? proposal!.bodyHtml : `${entry.bodyHtml}<hr>${proposal!.bodyHtml}`,
        category: entry.category,
        topicId: entry.topicId,
        chapterId: entry.chapterId,
        sheetId: entry.sheetId,
        expectedVersion: entry.editVersion,
      }),
    onSuccess: () => {
      setProposal(null);
      invalidate();
      toast.success("Entry updated");
    },
    onError: (e) => toast.error(errMsg(e)),
  });

  if (mode === "edit") {
    return <EntryForm courseId={entry.courseId} entry={entry} sheets={sheets} onDone={() => setMode("view")} onCancel={() => setMode("view")} />;
  }

  return (
    <article
      id={`entry-${entry.id}`}
      tabIndex={0}
      aria-label={`${entry.title}${entry.pinned ? ", pinned" : ""}`}
      onKeyDown={(e) => {
        if (!canReorder || e.target !== e.currentTarget) return;
        if (matchesShortcut(e.nativeEvent, "mod+alt+ArrowUp")) {
          e.preventDefault();
          onMove(-1);
        } else if (matchesShortcut(e.nativeEvent, "mod+alt+ArrowDown")) {
          e.preventDefault();
          onMove(1);
        }
      }}
      className={cn(
        "rounded-lg border border-line bg-surface focus:outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus",
        compact ? "mb-3 break-inside-avoid px-4 py-3" : "px-5 py-4",
      )}
    >
      <header className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <h3 className={cn("text-fg", compact ? "text-body font-semibold" : "text-title-3")}>{entry.title}</h3>
          {!compact && (
            <div className="mt-1 flex flex-wrap items-center gap-1.5">
              <CategoryBadge category={entry.category} />
              <EntryProvenance entry={entry} />
            </div>
          )}
        </div>
        <Tooltip content={entry.pinned ? "Unpin" : "Pin to the top and to exam review"}>
          <Button
            size="icon-sm"
            variant="ghost"
            aria-pressed={entry.pinned}
            aria-label={entry.pinned ? "Unpin entry" : "Pin entry"}
            onClick={() => pin.mutate()}
            className={entry.pinned ? "text-accent-text" : undefined}
          >
            {entry.pinned ? <Pin className="fill-current" /> : <Pin />}
          </Button>
        </Tooltip>
        <Menu>
          <MenuTrigger asChild>
            <Button size="icon-sm" variant="ghost" aria-label={`Actions for ${entry.title}`}>
              <MoreHorizontal />
            </Button>
          </MenuTrigger>
          <MenuContent>
            <MenuItem icon={<Pencil />} onSelect={() => setMode("edit")}>
              Edit
            </MenuItem>
            {entry.isPlaceholder && (
              <MenuItem icon={<FilePlus2 />} onSelect={() => addAnswer.mutate()}>
                Add the answer
              </MenuItem>
            )}
            <MenuItem icon={<Wand />} onSelect={() => regenerate.mutate()}>
              Suggest a rewrite
            </MenuItem>
            {entry.pinned && (
              <MenuItem icon={<PinOff />} onSelect={() => pin.mutate()}>
                Unpin
              </MenuItem>
            )}
            <MenuSeparator />
            <MenuItem icon={<ArrowUp />} disabled={!canReorder} onSelect={() => onMove(-1)}>
              Move up
            </MenuItem>
            <MenuItem icon={<ArrowDown />} disabled={!canReorder} onSelect={() => onMove(1)}>
              Move down
            </MenuItem>
            {!canReorder && <p className="px-2 pb-1 text-caption font-normal text-fg-tertiary">Choose a single sheet and clear search to reorder.</p>}
            <MenuSeparator />
            <MenuItem icon={<Trash2 />} destructive onSelect={() => archive.mutate()}>
              Remove
            </MenuItem>
          </MenuContent>
        </Menu>
      </header>
      <RichText html={entry.bodyHtml} compact={compact} className={compact ? "mt-1" : "mt-3"} />
      {regenerate.isPending && <p className="mt-3 text-caption text-fg-tertiary">Preparing a suggestion…</p>}
      {proposal && (
        <div className="mt-3 rounded-md border border-dashed border-accent-soft-border p-3">
          <div className="mb-2 flex items-center gap-2 text-caption text-fg-secondary">
            Suggested rewrite — your text stays until you choose
            {proposal.isDemo && <EntryProvenance entry={{ origin: "ai_feedback", isDemo: true, edited: false, isPlaceholder: false }} />}
          </div>
          <RichText html={proposal.bodyHtml} />
          <div className="mt-3 flex justify-end gap-2">
            <Button size="sm" variant="ghost" onClick={() => setProposal(null)}>
              Discard
            </Button>
            <Button size="sm" variant="secondary" loading={applyProposal.isPending} onClick={() => applyProposal.mutate("append")}>
              Add below
            </Button>
            <Button size="sm" variant="secondary" loading={applyProposal.isPending} onClick={() => applyProposal.mutate("replace")}>
              Replace my text
            </Button>
          </div>
        </div>
      )}
      {!compact && (entry.sources.length > 0 || entry.topicTitle) && (
        <footer className="mt-3 flex flex-wrap items-center gap-1.5 border-t border-line-subtle pt-3">
          {entry.topicTitle && (
            <span className="mr-1 flex items-center gap-1.5 text-caption text-fg-secondary">
              {entry.topicTitle}
              {entry.topicMastery && <StatusChip status={entry.topicMastery as MasteryStatus} />}
            </span>
          )}
          {entry.sources.map((s) => (
            <SourceChip
              key={s.chunkId}
              documentName={s.documentName ?? ""}
              pageLabel={s.pageLabel ?? ""}
              versionId={s.documentVersionId}
              pageIndex={s.pageIndex}
              chunkId={s.chunkId}
              available={s.available}
            />
          ))}
        </footer>
      )}
    </article>
  );
}

function SuggestPanel({ courseId, sheets, defaultSheetId, onClose }: { courseId: string; sheets: CheatSheet[]; defaultSheetId: string | null; onClose: () => void }) {
  const topics = useQuery({ queryKey: qk.topics(courseId), queryFn: () => api.topics.list(courseId) });
  const [topicId, setTopicId] = React.useState<string>("");
  const [material, setMaterial] = React.useState("");
  const [draft, setDraft] = React.useState<CheatDraft | null>(null);
  const rid = React.useRef(requestId());
  const suggest = useMutation({
    mutationFn: () => cheatApi.suggest({ courseId, topicId: topicId || null, material: material.trim() || null }, rid.current),
    onSuccess: (d) => {
      setDraft(d);
      rid.current = requestId();
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const topicTitle = topics.data?.find((t) => t.id === topicId)?.title ?? null;
  if (draft) {
    return <EntryForm courseId={courseId} draft={draft} sheets={sheets} defaultSheetId={defaultSheetId} proposed onDone={onClose} onCancel={onClose} saveLabel="Save to cheat sheet" />;
  }
  return (
    <Card className="flex flex-col gap-3 p-4">
      <h3 className="flex items-center gap-2 text-title-3 text-fg">
        <Bot className="size-4 text-fg-secondary" aria-hidden />
        Suggest an entry
      </h3>
      <p className="text-callout text-fg-secondary">The suggestion is built from this course's materials. You review and edit it before anything is saved.</p>
      <p className="text-caption font-normal text-fg-tertiary">Choose a topic or describe what to cover (or both).</p>
      <Field label="Topic">
        <Select value={topicId} onChange={(e) => setTopicId(e.target.value)}>
          <option value="">No topic — use the text below</option>
          {(topics.data ?? [])
            .filter((t) => t.inventoryStatus === "confirmed")
            .map((t) => (
              <option key={t.id} value={t.id}>
                {t.title}
              </option>
            ))}
        </Select>
      </Field>
      <Field label="What should it cover?" help="Paste a passage or describe the point to condense.">
        <Textarea rows={3} value={material} onChange={(e) => setMaterial(e.target.value)} />
      </Field>
      <ContextDisclosure courseId={courseId} purpose="cheatsheet" query={topicTitle ?? (material.slice(0, 200) || null)} />
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={onClose}>
          Cancel
        </Button>
        <Button variant="primary" loading={suggest.isPending} disabled={!topicId && !material.trim()} onClick={() => suggest.mutate()}>
          Suggest
        </Button>
      </div>
    </Card>
  );
}

function NewSheetPopover({ courseId, onCreated }: { courseId: string; onCreated: (id: string) => void }) {
  const qc = useQueryClient();
  const chapters = useQuery({ queryKey: qk.chapters(courseId), queryFn: () => api.chapters.list(courseId) });
  const [open, setOpen] = React.useState(false);
  const [chapterId, setChapterId] = React.useState("");
  const [title, setTitle] = React.useState("");
  const create = useMutation({
    mutationFn: () => cheatApi.createSheet(courseId, chapterId || null, title),
    onSuccess: (id) => {
      qc.invalidateQueries({ queryKey: cheatKeys.all });
      setOpen(false);
      setTitle("");
      setChapterId("");
      onCreated(id);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost" icon={<Plus />}>
          New sheet
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start">
        <form
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            if (title.trim()) create.mutate();
          }}
        >
          <Field label="Chapter" optional>
            <Select
              value={chapterId}
              onChange={(e) => {
                setChapterId(e.target.value);
                const ch = chapters.data?.find((c) => c.id === e.target.value);
                if (ch && !title.trim()) setTitle(ch.name);
              }}
            >
              <option value="">Not tied to a chapter</option>
              {(chapters.data ?? []).map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Sheet name">
            <Input value={title} onChange={(e) => setTitle(e.target.value)} autoFocus />
          </Field>
          <Button type="submit" variant="primary" size="sm" disabled={!title.trim()} loading={create.isPending}>
            Create sheet
          </Button>
        </form>
      </PopoverContent>
    </Popover>
  );
}

/** Cheat sheets for one course: sheets, derived views, search, entries (spec §9). */
export function CheatSheetsView({ courseId }: { courseId?: string }) {
  if (!courseId) return null;
  return <CourseCheatSheets courseId={courseId} />;
}

function CourseCheatSheets({ courseId }: { courseId: string }) {
  const qc = useQueryClient();
  const course = useQuery({ queryKey: qk.course(courseId), queryFn: () => api.courses.get(courseId) });
  const sheets = useQuery({ queryKey: cheatKeys.sheets(courseId), queryFn: () => cheatApi.sheets(courseId) });
  const chapters = useQuery({ queryKey: qk.chapters(courseId), queryFn: () => api.chapters.list(courseId) });
  const [sheetId, setSheetId] = React.useState<string | null>(null);
  const [view, setView] = React.useState<CheatView>("all");
  const [chapterIds, setChapterIds] = React.useState<string[]>([]);
  const [search, setSearch] = React.useState("");
  const [creating, setCreating] = React.useState<"none" | "new" | "suggest">("none");
  const searchRef = React.useRef<HTMLInputElement>(null);
  const location = useLocation();
  const navigate = useNavigate();
  const focusEntry = new URLSearchParams(location.search).get("entry");

  const query: EntryQuery = { courseId, sheetId, view, chapterIds, search: search.trim() || null };
  const entries = useQuery({ queryKey: cheatKeys.entries(query), queryFn: () => cheatApi.entries(query) });
  const list = entries.data ?? [];
  const sheetList = sheets.data ?? [];
  const selectedSheet = sheetList.find((s) => s.id === sheetId) ?? null;
  const canReorder = !!sheetId && view === "all" && !search.trim();

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (matchesShortcut(e, "mod+f")) {
        e.preventDefault();
        searchRef.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Deep link (?entry=…) from "View" toasts and "In cheat sheet" buttons: show it, focus it.
  React.useEffect(() => {
    if (!focusEntry || entries.isLoading) return;
    if (!list.some((e) => e.id === focusEntry)) {
      if (sheetId || view !== "all" || search) {
        setSheetId(null);
        setView("all");
        setSearch("");
      }
      return;
    }
    const el = document.getElementById(`entry-${focusEntry}`);
    if (el) {
      el.scrollIntoView({ block: "center" });
      el.focus({ preventScroll: true });
      navigate({ search: "" }, { replace: true });
    }
  }, [focusEntry, entries.isLoading, list, sheetId, view, search, navigate]);

  const reorder = useMutation({
    mutationFn: (ids: string[]) => cheatApi.reorder(sheetId!, ids),
    onSuccess: () => qc.invalidateQueries({ queryKey: cheatKeys.all }),
    onError: (e) => toast.error(errMsg(e)),
  });
  // Pinned entries stay on top; reordering happens within the pinned / unpinned groups.
  const move = (idx: number, dir: -1 | 1) => {
    const j = idx + dir;
    if (j < 0 || j >= list.length || list[j]!.pinned !== list[idx]!.pinned) return;
    const ids = list.map((e) => e.id);
    [ids[idx], ids[j]] = [ids[j]!, ids[idx]!];
    reorder.mutate(ids);
  };

  const exportMd = async () => {
    try {
      const code = course.data?.code ?? "course";
      const name = selectedSheet ? selectedSheet.title : view === "all" ? "Cheat sheet" : VIEWS.find((v) => v.value === view)!.label;
      const path = await saveDialog({ defaultPath: `${code} ${name}.md`.replace(/[\\/:*?"<>|]/g, "-"), filters: [{ name: "Markdown", extensions: ["md"] }] });
      if (!path) return;
      const n = await cheatApi.exportMarkdown(query, `${code} — ${name}`, path);
      toast.success(`Exported ${n} entr${n === 1 ? "y" : "ies"}`);
    } catch (e) {
      toast.error(errMsg(e));
    }
  };

  if (sheets.isError) return <ErrorState error={sheets.error} onRetry={() => sheets.refetch()} />;

  const compact = view === "condensed";
  const emptyAll = !entries.isLoading && list.length === 0 && view === "all" && !search.trim() && !sheetId;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <label className="sr-only" htmlFor="cheat-sheet-select">
          Sheet
        </label>
        <Select id="cheat-sheet-select" inputSize="sm" value={sheetId ?? ""} onChange={(e) => setSheetId(e.target.value || null)} className="w-56">
          <option value="">All sheets in this course</option>
          {sheetList.map((s) => (
            <option key={s.id} value={s.id}>
              {s.title} · {s.entryCount}
            </option>
          ))}
        </Select>
        <NewSheetPopover courseId={courseId} onCreated={setSheetId} />
        <SearchInput value={search} onChange={setSearch} placeholder="Search entries" className="w-56" inputRef={searchRef} />
        <div className="ml-auto flex items-center gap-2">
          <Tooltip content="Export as Markdown">
            <Button size="icon" variant="ghost" aria-label="Export as Markdown" onClick={exportMd} disabled={list.length === 0}>
              <Download />
            </Button>
          </Tooltip>
          <Button variant="secondary" icon={<Bot />} onClick={() => setCreating("suggest")}>
            Suggest entry
          </Button>
          <Button variant="primary" icon={<Plus />} onClick={() => setCreating("new")}>
            New entry
          </Button>
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <Segmented<CheatView> label="View" value={view} onChange={setView} options={VIEWS} />
        {VIEW_HELP[view] && <span className="text-caption font-normal text-fg-tertiary">{VIEW_HELP[view]}</span>}
      </div>
      {view === "chapters" && (
        <div className="flex flex-wrap gap-1.5" role="group" aria-label="Chapters to include">
          {(chapters.data ?? []).map((c) => {
            const on = chapterIds.includes(c.id);
            return (
              <button
                key={c.id}
                type="button"
                aria-pressed={on}
                onClick={() => setChapterIds(on ? chapterIds.filter((x) => x !== c.id) : [...chapterIds, c.id])}
                className={cn(
                  "h-7 rounded-pill border px-3 text-callout focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus",
                  on ? "border-accent-soft-border bg-accent-soft text-accent-text" : "border-line text-fg-secondary hover:border-line-strong hover:text-fg",
                )}
              >
                {c.name}
              </button>
            );
          })}
          {(chapters.data ?? []).length === 0 && <span className="text-callout text-fg-secondary">This course has no chapters yet.</span>}
        </div>
      )}

      <div className={cn("flex w-full flex-col gap-4", compact ? "max-w-wide" : "mx-auto max-w-[760px]")}>
      {creating === "new" && (
        <EntryForm
          courseId={courseId}
          draft={blankDraft(courseId, selectedSheet?.chapterId ?? null)}
          sheets={sheetList}
          defaultSheetId={sheetId}
          onDone={() => setCreating("none")}
          onCancel={() => setCreating("none")}
        />
      )}
      {creating === "suggest" && <SuggestPanel courseId={courseId} sheets={sheetList} defaultSheetId={sheetId} onClose={() => setCreating("none")} />}

      {entries.isError ? (
        <ErrorState error={entries.error} onRetry={() => entries.refetch()} className="pt-8" />
      ) : entries.isLoading ? (
        <div className="flex flex-col gap-3">
          <Skeleton className="h-28" />
          <Skeleton className="h-28" />
        </div>
      ) : emptyAll && creating === "none" ? (
        <EmptyState
          icon={NotebookPen}
          title="No entries yet"
          className="pt-12"
          action={
            <Button variant="primary" icon={<Plus />} onClick={() => setCreating("new")}>
              New entry
            </Button>
          }
        >
          Use “Add to cheat sheet” on any question or tutor answer, or write an entry yourself.
        </EmptyState>
      ) : list.length === 0 ? (
        <p className="py-10 text-center text-body text-fg-secondary">
          {search.trim() ? `No entries match “${search.trim()}”.` : view === "chapters" && chapterIds.length === 0 ? "Pick one or more chapters." : "No entries in this view."}
        </p>
      ) : (
        <div className={cn(compact ? "gap-4 lg:columns-2" : "flex flex-col gap-3")} aria-live="polite">
          <p className="sr-only">{list.length} entries</p>
          {list.map((e, i) => (
            <EntryCard key={e.id} entry={e} compact={compact} sheets={sheetList} canReorder={canReorder} onMove={(d) => move(i, d)} />
          ))}
        </div>
      )}
      </div>
    </div>
  );
}
