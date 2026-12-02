import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { FILES_DROPPED_EVENT, filesApi, type GrantedFile } from "@/lib/ipc/files";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Archive,
  CircleCheck,
  CircleX,
  ClipboardPaste,
  Eye,
  EyeOff,
  FilePlus2,
  FileText,
  FileUp,
  FolderInput,
  Layers,
  Loader2,
  MoreHorizontal,
  Pencil,
  RotateCcw,
  TriangleAlert,
  Trash2,
  Upload,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox, Field, Input, Select, Textarea } from "@/components/ui/field";
import { Card, CardHeader, EmptyState, Segmented } from "@/components/ui/misc";
import { Dialog, DialogClose, DialogContent, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Popover, PopoverContent, PopoverTrigger, Tooltip } from "@/components/ui/overlay";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { isIpcError } from "@/lib/ipc/client";
import {
  CATEGORY_LABELS,
  documentKeys,
  documentsApi,
  formatBytes,
  type DocumentCategory,
  type DocumentSummary,
  type VersionInfo,
} from "@/lib/ipc/documents";
import type { Chapter, Course } from "@/lib/ipc/types";
import { plural } from "@/lib/format";
import { qk } from "@/lib/query";
import { kickExtraction, useExtractionProgress } from "./ExtractionWorker";
import { openSource } from "./sourceViewer";

function errMsg(e: unknown) {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

/** Status chip for a document version: icon + label, never color alone. */
function StatusLabel({ v }: { v: VersionInfo | null }) {
  const progress = useExtractionProgress((s) => (v ? s.progress[v.id] : undefined));
  if (!v) return null;
  const base = "inline-flex h-[22px] shrink-0 items-center gap-1 whitespace-nowrap rounded-sm border px-2 text-caption [&_svg]:size-3";
  switch (v.extractionStatus) {
    case "ready":
      return (
        <span className={cn(base, "border-transparent bg-inset text-fg-secondary")}>
          <CircleCheck className="text-success-fg" aria-hidden /> Ready
        </span>
      );
    case "partial":
      return (
        <span className={cn(base, "border-warning-border bg-warning-bg text-warning-fg")}>
          <TriangleAlert aria-hidden /> {v.scanSuspected ? "Scan — needs text" : "Partly readable"}
        </span>
      );
    case "failed":
      return (
        <span className={cn(base, "border-danger-border bg-danger-bg text-danger-fg")}>
          <CircleX aria-hidden /> Failed
        </span>
      );
    case "cancelled":
      return <span className={cn(base, "border-dashed border-line bg-transparent text-fg-tertiary")}>Cancelled</span>;
    case "queued":
      return <span className={cn(base, "border-transparent bg-inset text-fg-secondary")}>Queued</span>;
    default:
      return (
        <span className={cn(base, "border-transparent bg-inset tabular-nums text-fg-secondary")} aria-live="polite">
          <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden />
          {progress ? `Reading ${progress.done}/${progress.total}` : v.extractionStatus === "indexing" ? "Indexing" : "Reading"}
        </span>
      );
  }
}

function ManualTextDialog({ doc, version, open, onOpenChange }: { doc: DocumentSummary; version: VersionInfo; open: boolean; onOpenChange: (v: boolean) => void }) {
  const qc = useQueryClient();
  const [page, setPage] = React.useState<string>("all");
  const [text, setText] = React.useState("");
  const save = useMutation({
    mutationFn: () => documentsApi.ingestManualText(version.id, page === "all" ? null : Number(page), text),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: documentKeys.all });
      onOpenChange(false);
      setText("");
      toast.success(`Text added to ${doc.displayName}`);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        size="lg"
        title="Add the text manually"
        description="Scanned pages have no text layer, so StudySpace can't read them. Paste or type the text and it will be used with a manual-entry label. Page labels are kept from the original document."
        footer={
          <>
            <DialogClose asChild>
              <Button variant="secondary">Cancel</Button>
            </DialogClose>
            <Button variant="primary" disabled={!text.trim()} loading={save.isPending} onClick={() => save.mutate()}>
              Save text
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          {version.pageCount && version.pageCount > 1 && (
            <Field label="Applies to" htmlFor="manual-page">
              <Select id="manual-page" value={page} onChange={(e) => setPage(e.target.value)}>
                <option value="all">The whole document (replaces extracted text)</option>
                {Array.from({ length: version.pageCount }, (_, i) => (
                  <option key={i} value={i}>
                    Page {i + 1}
                  </option>
                ))}
              </Select>
            </Field>
          )}
          <Field label="Text" htmlFor="manual-text">
            <Textarea id="manual-text" rows={10} value={text} onChange={(e) => setText(e.target.value)} placeholder="Paste the page text here…" />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function ChapterAssign({ doc, chapters }: { doc: DocumentSummary; chapters: Chapter[] }) {
  const qc = useQueryClient();
  const set = useMutation({
    mutationFn: (ids: string[]) => documentsApi.update(doc.id, { chapterIds: ids }),
    onSuccess: () => qc.invalidateQueries({ queryKey: documentKeys.all }),
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <div className="flex max-h-64 flex-col gap-1.5 overflow-y-auto">
      {chapters.length === 0 && <p className="text-callout text-fg-secondary">This course has no chapters yet.</p>}
      {chapters.map((c) => (
        <Checkbox
          key={c.id}
          label={c.name}
          checked={doc.chapterIds.includes(c.id)}
          onChange={(on) => set.mutate(on ? [...doc.chapterIds, c.id] : doc.chapterIds.filter((x) => x !== c.id))}
        />
      ))}
    </div>
  );
}

function DocumentRow({ doc, chapters, onNewVersion }: { doc: DocumentSummary; chapters: Chapter[]; onNewVersion: (d: DocumentSummary) => void }) {
  const qc = useQueryClient();
  const [renaming, setRenaming] = React.useState(false);
  const [name, setName] = React.useState(doc.displayName);
  const [manualOpen, setManualOpen] = React.useState(false);
  const [purgeOpen, setPurgeOpen] = React.useState(false);
  const invalidate = () => {
    qc.invalidateQueries({ queryKey: documentKeys.all });
    qc.invalidateQueries({ queryKey: qk.topics(doc.courseId) });
  };
  const update = useMutation({ mutationFn: (p: Parameters<typeof documentsApi.update>[1]) => documentsApi.update(doc.id, p), onSuccess: invalidate, onError: (e) => toast.error(errMsg(e)) });
  const retry = useMutation({
    mutationFn: (versionId: string) => documentsApi.retry(versionId),
    onSuccess: () => {
      invalidate();
      kickExtraction();
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const cancel = useMutation({ mutationFn: (versionId: string) => documentsApi.cancel(versionId), onSuccess: invalidate, onError: (e) => toast.error(errMsg(e)) });
  const remove = useMutation({
    mutationFn: () => documentsApi.setDeleted(doc.id, true),
    onSuccess: () => {
      invalidate();
      toast.success(`Removed ${doc.displayName}`, { label: "Undo", run: () => documentsApi.setDeleted(doc.id, false).then(invalidate) });
    },
  });
  const purge = useMutation({
    mutationFn: () => documentsApi.purge(doc.id),
    onSuccess: () => {
      setPurgeOpen(false);
      invalidate();
      toast.success(`Deleted ${doc.displayName} permanently`);
    },
    onError: (e) => toast.error(errMsg(e)),
  });

  // Show the newest version's state while it is processing or if it failed; otherwise the active one.
  const v = doc.latestVersion && doc.latestVersion.id !== doc.activeVersion?.id ? doc.latestVersion : doc.activeVersion;
  const isPdf = v?.mediaType === "application/pdf";
  const busy = v && ["queued", "extracting", "indexing"].includes(v.extractionStatus);
  const meta = [isPdf ? "PDF" : v?.mediaType === "text/markdown" ? "Markdown" : "Text", v?.pageCount && isPdf ? plural(v.pageCount, "page") : null, v ? formatBytes(v.sizeBytes) : null, doc.versionCount > 1 ? `v${v?.versionNo}` : null]
    .filter(Boolean)
    .join(" · ");
  const assigned = chapters.filter((c) => doc.chapterIds.includes(c.id)).map((c) => c.name);

  return (
    <li className="py-3">
      {/* Line 1: name · status · menu */}
      <div className="flex items-start gap-3">
        <FileText className="mt-0.5 size-4 shrink-0 text-fg-secondary" aria-hidden />
        <div className="min-w-0 flex-1">
          {renaming ? (
            <form
              className="flex gap-1.5"
              onSubmit={(e) => {
                e.preventDefault();
                update.mutate({ displayName: name });
                setRenaming(false);
              }}
            >
              <Input inputSize="sm" value={name} onChange={(e) => setName(e.target.value)} autoFocus aria-label="Document name" />
              <Button type="submit" size="sm" variant="secondary">
                Save
              </Button>
            </form>
          ) : (
            <button
              type="button"
              className="max-w-full truncate text-left text-body font-medium text-fg hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus disabled:no-underline"
              disabled={!doc.activeVersion || doc.activeVersion.purged}
              onClick={() => doc.activeVersion && openSource({ versionId: doc.activeVersion.id, pageIndex: 0, title: doc.displayName })}
            >
              {doc.displayName}
            </button>
          )}
          {/* Line 2: meta */}
          <p className="truncate text-caption font-normal text-fg-tertiary">
            {meta}
            {assigned.length > 0 && ` · ${assigned.join(", ")}`}
            {!doc.retrievalEnabled && " · not used for answers"}
          </p>
        </div>
        <StatusLabel v={v} />
        <Menu>
          <MenuTrigger asChild>
            <Button variant="ghost" size="icon-sm" aria-label={`Actions for ${doc.displayName}`}>
              <MoreHorizontal />
            </Button>
          </MenuTrigger>
          <MenuContent>
            <MenuItem icon={<FileText />} disabled={!doc.activeVersion || doc.activeVersion.purged} onSelect={() => doc.activeVersion && openSource({ versionId: doc.activeVersion.id, pageIndex: 0, title: doc.displayName })}>
              Open
            </MenuItem>
            <MenuItem icon={<Pencil />} onSelect={() => setRenaming(true)}>
              Rename
            </MenuItem>
            <MenuItem icon={<FilePlus2 />} onSelect={() => onNewVersion(doc)}>
              Import new version…
            </MenuItem>
            <MenuItem icon={doc.retrievalEnabled ? <EyeOff /> : <Eye />} onSelect={() => update.mutate({ retrievalEnabled: !doc.retrievalEnabled })}>
              {doc.retrievalEnabled ? "Stop using for answers" : "Use for answers"}
            </MenuItem>
            {v && v.extractionStatus === "partial" && (
              <MenuItem icon={<ClipboardPaste />} onSelect={() => setManualOpen(true)}>
                Add text manually…
              </MenuItem>
            )}
            <MenuSeparator />
            <MenuItem icon={<Archive />} onSelect={() => remove.mutate()}>
              Remove from course
            </MenuItem>
            <MenuItem icon={<Trash2 />} destructive onSelect={() => setPurgeOpen(true)}>
              Delete permanently…
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>

      {/* Line 3: controls */}
      <div className="ml-7 mt-2 flex flex-wrap items-center gap-2">
        <Select
          inputSize="sm"
          aria-label={`Category of ${doc.displayName}`}
          value={doc.category}
          onChange={(e) => update.mutate({ category: e.target.value as DocumentCategory })}
          className="w-36"
        >
          {Object.entries(CATEGORY_LABELS).map(([k, l]) => (
            <option key={k} value={k}>
              {l}
            </option>
          ))}
        </Select>
        <Tooltip content="Examinable material defines what questions can test. Supporting material may explain, but never sets exam scope.">
          <span>
            <Segmented<"examinable" | "supporting">
              label={`Role of ${doc.displayName} in exam scope`}
              value={doc.examinable ? "examinable" : "supporting"}
              onChange={(r) => update.mutate({ examinable: r === "examinable" })}
              options={[
                { value: "examinable", label: "Examinable" },
                { value: "supporting", label: "Supporting" },
              ]}
              className="h-7"
            />
          </span>
        </Tooltip>
        <Popover>
          <PopoverTrigger asChild>
            <Button size="sm" variant="ghost" icon={<FolderInput />}>
              {assigned.length ? `Chapters (${assigned.length})` : "Assign to chapters"}
            </Button>
          </PopoverTrigger>
          <PopoverContent align="start" className="w-72">
            <h3 className="mb-2 text-callout font-semibold text-fg">Chapters for {doc.displayName}</h3>
            <ChapterAssign doc={doc} chapters={chapters} />
          </PopoverContent>
        </Popover>
        {busy && (
          <Button size="sm" variant="ghost" onClick={() => cancel.mutate(v!.id)}>
            Cancel import
          </Button>
        )}
      </div>

      {v?.extractionStatus === "partial" && (
        <div className="ml-7 mt-2 flex items-start gap-2 rounded-md border border-warning-border bg-warning-bg px-3 py-2">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning-fg" aria-hidden />
          <div className="min-w-0 flex-1 text-callout text-fg">
            {v.scanSuspected ? (
              <>This looks like a scanned document: {v.lowTextPages} of {v.pageCount ?? "its"} pages have no readable text, so they aren't used for answers or questions.</>
            ) : (
              <>
                {v.lowTextPages > 0 && `${plural(v.lowTextPages, "page")} had little or no text. `}
                {v.garbledPages > 0 && `${plural(v.garbledPages, "page")} had unreadable text and ${v.garbledPages === 1 ? "is" : "are"} excluded. `}
                The rest is ready.
              </>
            )}
            <span className="text-fg"> Export a searchable PDF, or add the text manually.</span>
          </div>
          <Button size="sm" variant="secondary" icon={<ClipboardPaste />} onClick={() => setManualOpen(true)}>
            Add text
          </Button>
        </div>
      )}
      {(v?.extractionStatus === "failed" || v?.extractionStatus === "cancelled") && (
        <div className="ml-7 mt-2 flex items-start gap-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2">
          <CircleX className="mt-0.5 size-4 shrink-0 text-danger-fg" aria-hidden />
          <p className="min-w-0 flex-1 text-callout text-fg">
            {v.extractionStatus === "cancelled" ? "Import cancelled. Nothing from this version is used." : v.extractionError ?? "The text could not be extracted."}
            {doc.activeVersion && doc.activeVersion.id !== v.id && <span className="text-fg-secondary"> The previous version is still in use.</span>}
          </p>
          <Button size="sm" variant="secondary" icon={<RotateCcw />} loading={retry.isPending} onClick={() => retry.mutate(v.id)}>
            Retry
          </Button>
        </div>
      )}

      {v && <ManualTextDialog doc={doc} version={v} open={manualOpen} onOpenChange={setManualOpen} />}
      <Dialog open={purgeOpen} onOpenChange={setPurgeOpen}>
        <DialogContent
          title={`Delete “${doc.displayName}” permanently?`}
          description="The file and its extracted text are removed from this computer. Questions and topics that cite it keep their history but will show “Source unavailable”. To keep it, use “Remove from course” instead."
          onOpenAutoFocus={(e) => e.preventDefault()}
          footer={
            <>
              <DialogClose asChild>
                <Button variant="secondary" autoFocus>
                  Cancel
                </Button>
              </DialogClose>
              <Button variant="destructive" loading={purge.isPending} onClick={() => purge.mutate()}>
                Delete “{doc.displayName}” permanently
              </Button>
            </>
          }
        />
      </Dialog>
    </li>
  );
}

/** Course materials list with import (dialog + drag/drop), versions and extraction status. */
export function MaterialsPanel({ course, chapterId, chapters }: { course: Course; chapterId: string | null; chapters: Chapter[] }) {
  const qc = useQueryClient();
  const docs = useQuery({
    queryKey: documentKeys.list(course.id),
    queryFn: () => documentsApi.list(course.id),
    refetchInterval: (q) => ((q.state.data ?? []).some((d) => d.latestVersion && ["queued", "extracting", "indexing"].includes(d.latestVersion.extractionStatus)) ? 2000 : false),
  });
  const [dragging, setDragging] = React.useState(false);
  const [importing, setImporting] = React.useState(0);
  const chapterName = chapters.find((c) => c.id === chapterId)?.name;

  const importPaths = React.useCallback(
    async (files: GrantedFile[], replaces?: DocumentSummary) => {
      setImporting((n) => n + files.length);
      let imported = 0;
      for (const file of files) {
        try {
          const r = await documentsApi.importFile(course.id, file.token, {
            chapterId: replaces ? null : chapterId,
            replacesDocumentId: replaces?.id ?? null,
            category: null,
            examinable: null,
          });
          if (r.outcome === "duplicate") toast.info(`“${r.displayName}” is already in this course.`);
          else imported += 1;
        } catch (e) {
          toast.error(`${file.name}: ${errMsg(e)}`);
        } finally {
          setImporting((n) => n - 1);
        }
      }
      qc.invalidateQueries({ queryKey: documentKeys.all });
      kickExtraction();
      if (imported > 0) toast.success(replaces ? `Imported a new version of ${replaces.displayName}` : `Imported ${plural(imported, "file")}`);
    },
    [course.id, chapterId, qc],
  );

  const pick = async (replaces?: DocumentSummary) => {
    // The dialog runs in Rust; we receive single-use grants, never paths (review L3).
    const files = await filesApi.pickOpen(replaces ? "import_one" : "import", replaces ? `New version of ${replaces.displayName}` : "Import course materials");
    if (!files.length) return;
    await importPaths(files, replaces);
  };

  // Window drag & drop (paths come from the OS; validated by the backend).
  React.useEffect(() => {
    let un: (() => void) | undefined;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const p = event.payload;
        if (p.type === "enter" || p.type === "over") setDragging(true);
        else if (p.type === "leave") setDragging(false);
        // Dropped paths are captured by Rust and arrive as grants via FILES_DROPPED_EVENT.
        else if (p.type === "drop") setDragging(false);
      })
      .then((fn) => {
        if (disposed) fn();
        else un = fn;
      })
      .catch(() => {});
    const dropped = listen<GrantedFile[]>(FILES_DROPPED_EVENT, (e) => {
      if (e.payload.length) importPaths(e.payload);
    });
    return () => {
      disposed = true;
      un?.();
      dropped.then((fn) => fn()).catch(() => {});
    };
  }, [importPaths]);

  const all = docs.data ?? [];
  const noneExaminable = all.length > 0 && all.every((d) => !d.examinable);
  const visible = chapterId ? all.filter((d) => d.chapterIds.includes(chapterId)) : all;
  const elsewhere = chapterId ? all.length - visible.length : 0;

  return (
    <Card className={cn("relative transition-colors", dragging && "border-2 border-dashed border-accent bg-accent-soft")}>
      <CardHeader
        title={chapterName ? `Materials — ${chapterName}` : "Materials"}
        actions={
          all.length > 0 ? (
            <Button size="sm" variant="secondary" icon={<Upload />} loading={importing > 0} onClick={() => pick()}>
              Import files
            </Button>
          ) : undefined
        }
      />
      <div className="px-5 pb-2">
        {all.length === 0 && !docs.isLoading ? (
          <EmptyState
            icon={FileUp}
            title={chapterName ? "No materials for this chapter yet" : "No materials in this course"}
            className="pb-10 pt-8"
            action={
              <Button variant="primary" icon={<Upload />} loading={importing > 0} onClick={() => pick()}>
                Import files
              </Button>
            }
          >
            Drop PDFs, slides exported as PDF, or notes here. Files are copied into StudySpace and stay on this computer.
          </EmptyState>
        ) : (
          <>
            {noneExaminable && (
              <p className="mt-3 flex items-start gap-1.5 rounded-md bg-info-bg px-3 py-2 text-callout text-fg">
                <Layers className="mt-0.5 size-4 shrink-0 text-info-fg" aria-hidden />
                New files start as Supporting. Mark slides or past exams as Examinable to let them set exam scope.
              </p>
            )}
            {visible.length === 0 && (
              <p className="py-4 text-callout text-fg-secondary">No materials are assigned to this chapter yet. Import files here, or assign existing ones with “Assign to chapters”.</p>
            )}
            <ul className="divide-y divide-line-subtle">
              {visible.map((d) => (
                <DocumentRow key={d.id} doc={d} chapters={chapters} onNewVersion={(doc) => pick(doc)} />
              ))}
            </ul>
            {elsewhere > 0 && <p className="py-3 text-caption font-normal text-fg-tertiary">{plural(elsewhere, "more document")} in this course {elsewhere === 1 ? "isn't" : "aren't"} assigned to this chapter.</p>}
            <p className="border-t border-line-subtle py-3 text-caption font-normal text-fg-tertiary">
              PDF, plain text and Markdown. PowerPoint and Word files: export to PDF first. Scanned PDFs need a text layer or manual text.
            </p>
          </>
        )}
      </div>
      {dragging && (
        <div className="pointer-events-none absolute inset-0 z-10 flex flex-col items-center justify-center gap-2 rounded-lg bg-accent-soft/90" role="status">
          <FileUp className="size-6 text-accent-text" aria-hidden />
          <p className="text-title-3 text-fg">Drop to import into {chapterName ?? course.code}</p>
          <p className="text-callout text-fg-secondary">PDF, .txt or .md · copied into StudySpace</p>
        </div>
      )}
    </Card>
  );
}
