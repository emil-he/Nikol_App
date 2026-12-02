import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Bot, ExternalLink, Globe, Layers, MessageSquarePlus, MoreHorizontal, Pencil, Send, ShieldCheck, Square, Trash2, User } from "lucide-react";
import { Button, Kbd } from "@/components/ui/button";
import { Select, Textarea } from "@/components/ui/field";
import { Banner, CourseChip, InlineNote, ProvenanceChip } from "@/components/ui/status";
import { EmptyState } from "@/components/ui/misc";
import { Menu, MenuContent, MenuItem, MenuTrigger, Tooltip } from "@/components/ui/overlay";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { aiApi, aiKeys, MANAGE_USAGE_URL, tutorApi, type Message } from "@/lib/ipc/ai";
import { isIpcError, requestId as newRequestId, type IpcError } from "@/lib/ipc/client";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { matchesShortcut, shortcutLabel } from "@/lib/platform";
import { relativeTime } from "@/lib/format";
import type { Course } from "@/lib/ipc/types";
import { useNavigate } from "react-router-dom";
import { renderMarkdown } from "./markdown";
import { SourceChip } from "@/features/documents/SourceChip";
import { openSource } from "@/features/documents/sourceViewer";
import { ContextDisclosure } from "@/features/documents/ContextDisclosure";
import { PlanWelcome } from "@/features/connections/ChatGptCard";
import { useAiStatus } from "@/features/connections/useAiStatus";

const POLICY_CHIP = {
  strict: { Icon: ShieldCheck, label: "Strict sources", help: "Answers use only this course's enabled materials; anything they don't cover is declined. Change it in course Settings." },
  exam_only: { Icon: Layers, label: "Exam scope", help: "Examinable materials define scope; supporting materials may only clarify. Change it in course Settings." },
  general: { Icon: Globe, label: "General — outside knowledge labeled", help: "General knowledge may be added, always labeled as not from your materials. Change it in course Settings." },
} as const;

export interface TutorTabProps {
  course: Course;
  /**
   * Phase 7 hook: when provided, assistant messages offer "Add to cheat sheet"
   * for the selected text (or the whole answer). Not rendered until wired.
   */
  onAddToCheatSheet?: (text: string, message: Message) => void;
}

function timeLabel(ms: number) {
  return new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" }).format(new Date(ms));
}

function AssistantBody({ m, onAddToCheatSheet }: { m: Message; onAddToCheatSheet?: TutorTabProps["onAddToCheatSheet"] }) {
  const system = m.provider === "system";
  const [active, setActive] = React.useState<string | null>(null);
  const bodyRef = React.useRef<HTMLDivElement>(null);
  const byLabel = React.useMemo(() => new Map(m.sources.map((s) => [s.label, s])), [m.sources]);
  const html = React.useMemo(
    () =>
      renderMarkdown(m.content, (label) => {
        const s = byLabel.get(label);
        if (!s) return null;
        return `Source ${label.slice(1)}: ${s.documentName}${s.pageLabel ? `, page ${s.pageLabel}` : ""}. Opens the source.`;
      }),
    [m.content, byLabel],
  );
  // Inline [S#] ↔ source chip highlighting (design review #2, P1-2).
  React.useEffect(() => {
    bodyRef.current?.querySelectorAll<HTMLElement>("[data-cite]").forEach((el) => {
      if (el.dataset.cite === active) el.setAttribute("data-active", "true");
      else el.removeAttribute("data-active");
    });
  }, [active, html]);
  const openCite = (label: string) => {
    const s = byLabel.get(label);
    if (s) openSource({ versionId: s.documentVersionId, pageIndex: s.pageIndex, chunkId: s.chunkId, label: s.label, title: s.documentName });
  };
  const citeOf = (t: EventTarget | null) => (t instanceof HTMLElement ? t.closest<HTMLElement>("[data-cite][role=button]")?.dataset.cite ?? null : null);
  return (
    <div className="min-w-0 flex-1">
      <div className="mb-1 flex flex-wrap items-center gap-2">
        <span className="text-caption text-fg-secondary">
          Tutor <span className="font-normal text-fg-tertiary">· {timeLabel(m.createdAt)}</span>
        </span>
        {m.isDemo && <ProvenanceChip kind="demo" />}
        {!m.isDemo && !system && m.state === "complete" && <ProvenanceChip kind="generated" label={m.model ?? "Generated"} />}
      </div>
      {m.content && (
        <div
          ref={bodyRef}
          className={cn(
            "prose-reading [&_.cite]:rounded-xs [&_.cite]:bg-inset [&_.cite]:px-1 [&_.cite]:font-sans [&_.cite]:text-caption [&_.cite]:text-fg-secondary [&_.cite[role=button]]:[cursor:pointer] [&_.cite[role=button]:hover]:text-fg [&_.cite[role=button]:focus-visible]:outline-2 [&_.cite[role=button]:focus-visible]:outline-offset-1 [&_.cite[role=button]:focus-visible]:outline-focus [&_.cite[data-active]]:ring-1 [&_.cite[data-active]]:ring-accent",
            system && "text-fg-secondary",
          )}
          onClick={(e) => {
            const c = citeOf(e.target);
            if (c) openCite(c);
          }}
          onKeyDown={(e) => {
            const c = citeOf(e.target);
            if (c && (e.key === "Enter" || e.key === " ")) {
              e.preventDefault();
              openCite(c);
            }
          }}
          onMouseOver={(e) => setActive(citeOf(e.target))}
          onMouseLeave={() => setActive(null)}
          onFocus={(e) => setActive(citeOf(e.target))}
          onBlur={() => setActive(null)}
          dangerouslySetInnerHTML={{ __html: html }}
        />
      )}
      {m.state === "interrupted" && <InlineNote tone="warning" className="mt-2">Stopped before finishing — this answer is incomplete.</InlineNote>}
      {m.state === "failed" && <InlineNote tone="danger" className="mt-2">No answer{m.errorCode ? ` (${m.errorCode.replace(/_/g, " ")})` : ""}. Nothing was saved as a reply.</InlineNote>}
      {m.sources.length > 0 && (
        <div className="mt-3 flex flex-wrap gap-1.5" aria-label="Sources">
          {m.sources.map((s) => (
            <SourceChip
              key={s.chunkId}
              label={s.label}
              documentName={s.documentName}
              pageLabel={s.pageLabel}
              versionId={s.documentVersionId}
              pageIndex={s.pageIndex}
              chunkId={s.chunkId}
              active={active === s.label}
              onHoverChange={(on) => setActive(on ? s.label : null)}
            />
          ))}
        </div>
      )}
      {m.state === "complete" && !system && m.content && m.sources.length === 0 && !m.isDemo && (
        <InlineNote tone="info" className="mt-2">No course sources were cited in this answer.</InlineNote>
      )}
      {onAddToCheatSheet && m.state === "complete" && !system && (
        <Button
          size="sm"
          variant="ghost"
          className="mt-2"
          onClick={() => {
            const sel = window.getSelection()?.toString().trim();
            onAddToCheatSheet(sel || m.content, m);
          }}
        >
          Add to cheat sheet
        </Button>
      )}
    </div>
  );
}

/**
 * Study-log layout (design review #2): no bubbles, everything left-aligned.
 * Questions are quiet inset blocks; answers are borderless serif. Each
 * question starts a new unit (larger gap before it).
 */
function MessageRow({ m, onAddToCheatSheet }: { m: Message; onAddToCheatSheet?: TutorTabProps["onAddToCheatSheet"] }) {
  if (m.role === "user") {
    return (
      <li className="mt-8 flex gap-3 first:mt-0">
        <div className="mt-2.5 flex size-6 shrink-0 items-center justify-center rounded-pill bg-inset">
          <User className="size-3.5 text-fg-secondary" aria-hidden />
        </div>
        <div className="min-w-0 flex-1 rounded-lg bg-inset px-4 py-3">
          <p className="mb-1 text-caption text-fg-secondary">
            You <span className="font-normal text-fg-tertiary">· {timeLabel(m.createdAt)}</span>
          </p>
          <p className="whitespace-pre-wrap text-body-lg font-medium text-fg">{m.content}</p>
        </div>
      </li>
    );
  }
  return (
    <li className="mt-4 flex gap-3">
      <div className="mt-0.5 flex size-6 shrink-0 items-center justify-center rounded-pill border border-line bg-surface">
        <Bot className="size-3.5 text-fg-secondary" aria-hidden />
      </div>
      <AssistantBody m={m} onAddToCheatSheet={onAddToCheatSheet} />
    </li>
  );
}

function errorBanner(e: IpcError, retry: () => void, reconnect: () => void) {
  switch (e.code) {
    case "quota_exhausted":
      return (
        <Banner tone="warning" title="ChatGPT usage limit reached" actions={<Button size="sm" variant="secondary" icon={<ExternalLink />} onClick={() => openUrl(MANAGE_USAGE_URL).catch(() => {})}>Manage usage</Button>}>
          StudySpace won't switch to paid usage. Your materials, practice history and planner keep working.
        </Banner>
      );
    case "auth_required":
    case "permission_denied":
      return (
        <Banner tone="warning" title="Reconnect ChatGPT" actions={<Button size="sm" variant="secondary" onClick={reconnect}>Open Connections</Button>}>
          {e.message}
        </Banner>
      );
    case "not_eligible":
      return <Banner tone="warning" title="Not available for this account">{e.message}</Banner>;
    case "offline":
      return (
        <Banner tone="warning" title="You're offline" actions={<Button size="sm" variant="secondary" onClick={retry}>Retry</Button>}>
          The tutor needs an internet connection. Everything else in StudySpace works offline.
        </Banner>
      );
    case "cancelled":
      return null;
    default:
      return (
        <Banner tone="danger" title="The tutor couldn't answer" actions={e.retryable ? <Button size="sm" variant="secondary" onClick={retry}>Retry</Button> : undefined}>
          {e.message}
        </Banner>
      );
  }
}

export function TutorTab({ course, onAddToCheatSheet }: TutorTabProps) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const ai = useAiStatus();
  const chapters = useQuery({ queryKey: qk.chapters(course.id), queryFn: () => api.chapters.list(course.id) });
  const conversations = useQuery({ queryKey: aiKeys.conversations(course.id), queryFn: () => tutorApi.conversations(course.id) });
  const [activeId, setActiveId] = React.useState<string | null>(null);
  const [scopeChapter, setScopeChapter] = React.useState<string>("");
  const [draft, setDraft] = React.useState("");
  const [pending, setPending] = React.useState<{ requestId: string; text: string; streamed: string } | null>(null);
  const [error, setError] = React.useState<{ e: IpcError; requestId: string; text: string } | null>(null);
  const [renaming, setRenaming] = React.useState<string | null>(null);
  const listRef = React.useRef<HTMLDivElement>(null);
  const inputRef = React.useRef<HTMLTextAreaElement>(null);

  const list = conversations.data ?? [];
  const active = list.find((c) => c.id === activeId) ?? null;
  React.useEffect(() => {
    if (!activeId && list[0]) setActiveId(list[0].id);
  }, [list, activeId]);

  const messages = useQuery({ queryKey: aiKeys.messages(activeId ?? ""), queryFn: () => tutorApi.messages(activeId!), enabled: !!activeId });

  React.useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight });
  }, [messages.data, pending?.streamed]);

  const createConv = useMutation({
    mutationFn: () => tutorApi.create(course.id, scopeChapter || null),
    onSuccess: (c) => {
      qc.invalidateQueries({ queryKey: aiKeys.conversations(course.id) });
      setActiveId(c.id);
      inputRef.current?.focus();
    },
    onError: (e) => toast.error(isIpcError(e) ? e.message : "Could not start a conversation."),
  });
  const archive = useMutation({
    mutationFn: (id: string) => tutorApi.archive(id),
    onSuccess: () => {
      setActiveId(null);
      qc.invalidateQueries({ queryKey: aiKeys.conversations(course.id) });
    },
  });
  const rename = useMutation({
    mutationFn: ({ id, title }: { id: string; title: string }) => tutorApi.rename(id, title),
    onSuccess: () => qc.invalidateQueries({ queryKey: aiKeys.conversations(course.id) }),
    onError: (e) => toast.error(isIpcError(e) ? e.message : "Rename failed."),
  });

  const send = async (text: string, reqId?: string) => {
    let convId = activeId;
    if (!convId) {
      const c = await tutorApi.create(course.id, scopeChapter || null);
      convId = c.id;
      setActiveId(c.id);
    }
    const id = reqId ?? newRequestId();
    setError(null);
    setPending({ requestId: id, text, streamed: "" });
    setDraft("");
    try {
      await tutorApi.send(convId, text, id, (d) => setPending((p) => (p && p.requestId === id ? { ...p, streamed: p.streamed + d } : p)));
    } catch (e) {
      if (isIpcError(e)) setError({ e, requestId: id, text });
      else setError({ e: { code: "internal", message: String(e), retryable: false, correlationId: "", name: "IpcError" } as IpcError, requestId: id, text });
    } finally {
      setPending(null);
      qc.invalidateQueries({ queryKey: aiKeys.messages(convId) });
      qc.invalidateQueries({ queryKey: aiKeys.conversations(course.id) });
      qc.invalidateQueries({ queryKey: aiKeys.status });
    }
  };

  const stop = () => {
    if (pending) aiApi.cancel(pending.requestId).catch(() => {});
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (matchesShortcut(e.nativeEvent, "mod+enter") && draft.trim() && !pending) {
      e.preventDefault();
      send(draft.trim());
    }
  };

  const policy = POLICY_CHIP[course.sourcePolicy] ?? POLICY_CHIP.strict;
  const s = ai.data;
  const shown = messages.data ?? [];

  return (
    // Container-responsive: next to the source viewer the conversation list folds into a picker.
    <div className="@container">
    <div className="grid h-[calc(100vh-260px)] min-h-[460px] grid-cols-1 gap-6 @3xl:grid-cols-[240px_minmax(0,1fr)]">
      <PlanWelcome />
      <aside className="hidden min-h-0 flex-col overflow-hidden rounded-lg border border-line bg-surface @3xl:flex" aria-label="Conversations">
        <div className="flex items-center justify-between border-b border-line-subtle px-3 py-2">
          <h2 className="text-callout font-semibold text-fg">Conversations</h2>
          <Button size="icon-sm" variant="ghost" aria-label="New conversation" loading={createConv.isPending} onClick={() => createConv.mutate()}>
            <MessageSquarePlus />
          </Button>
        </div>
        <ul className="min-h-0 flex-1 overflow-y-auto p-1.5">
          {list.length === 0 && <li className="px-2 py-3 text-callout text-fg-tertiary">No conversations yet.</li>}
          {list.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                onClick={() => setActiveId(c.id)}
                aria-current={c.id === activeId || undefined}
                className={cn(
                  "flex w-full flex-col rounded-sm px-2 py-1.5 text-left hover:bg-hover focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus",
                  c.id === activeId && "bg-selected",
                )}
              >
                <span className={cn("truncate text-callout text-fg", c.id === activeId && "font-medium")}>{c.title}</span>
                <span className="text-caption font-normal text-fg-tertiary">
                  {chapters.data?.find((ch) => ch.id === c.chapterId)?.name ?? "Whole course"} · {relativeTime(c.updatedAt, Date.now())}
                </span>
              </button>
            </li>
          ))}
        </ul>
      </aside>

      <section className="flex min-h-0 flex-col overflow-hidden rounded-lg border border-line bg-surface" aria-label="Tutor chat">
        <div className="flex flex-wrap items-center gap-2 border-b border-line-subtle px-4 py-2">
          <CourseChip color={course.color} code={course.code} />
          {list.length > 0 && (
            <Select inputSize="sm" aria-label="Conversation" value={activeId ?? ""} onChange={(e) => setActiveId(e.target.value || null)} className="w-44 @3xl:hidden">
              {list.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.title}
                </option>
              ))}
            </Select>
          )}
          <Tooltip content={policy.help}>
            <button
              type="button"
              onClick={() => navigate(`/courses/${course.id}/settings`)}
              className="inline-flex h-[22px] items-center gap-1 rounded-sm bg-inset px-2 text-caption text-fg-secondary hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus [&_svg]:size-3"
            >
              <policy.Icon aria-hidden />
              {policy.label}
            </button>
          </Tooltip>
          {active && renaming !== null ? (
            <form
              className="flex items-center gap-1.5"
              onSubmit={(e) => {
                e.preventDefault();
                if (renaming.trim()) rename.mutate({ id: active.id, title: renaming });
                setRenaming(null);
              }}
            >
              <input
                autoFocus
                value={renaming}
                onChange={(e) => setRenaming(e.target.value)}
                onKeyDown={(e) => e.key === "Escape" && setRenaming(null)}
                aria-label="Conversation title"
                maxLength={120}
                className="h-7 w-56 rounded-md border border-line-strong bg-surface px-2 text-callout focus:border-accent focus-visible:outline-[3px] focus-visible:outline-[var(--focus-halo)]"
              />
              <Button type="submit" size="sm" variant="secondary">
                Save
              </Button>
            </form>
          ) : active ? (
            <span className="text-caption text-fg-tertiary">{chapters.data?.find((ch) => ch.id === active.chapterId)?.name ?? "Whole course"}</span>
          ) : (
            <Select inputSize="sm" aria-label="Scope for a new conversation" value={scopeChapter} onChange={(e) => setScopeChapter(e.target.value)} className="w-48">
              <option value="">Whole course</option>
              {(chapters.data ?? []).map((ch) => (
                <option key={ch.id} value={ch.id}>
                  {ch.name}
                </option>
              ))}
            </Select>
          )}
          <div className="ml-auto flex items-center gap-1">
            {s && !s.isDemo ? (
              <button type="button" onClick={() => openUrl(MANAGE_USAGE_URL).catch(() => {})} className="text-caption text-fg-secondary hover:text-fg hover:underline [cursor:pointer]">
                Using ChatGPT plan · Manage usage
              </button>
            ) : (
              <ProvenanceChip kind="demo" label="Demo tutor" />
            )}
            <ContextDisclosure courseId={course.id} purpose="tutor" chapterId={active?.chapterId ?? (scopeChapter || null)} query={draft || null} />
            {active && (
              <Menu>
                <MenuTrigger asChild>
                  <Button size="icon-sm" variant="ghost" aria-label="Conversation actions">
                    <MoreHorizontal />
                  </Button>
                </MenuTrigger>
                <MenuContent>
                  <MenuItem icon={<Pencil />} onSelect={() => setRenaming(active.title)}>
                    Rename
                  </MenuItem>
                  <MenuItem icon={<Trash2 />} destructive onSelect={() => archive.mutate(active.id)}>
                    Remove conversation
                  </MenuItem>
                </MenuContent>
              </Menu>
            )}
          </div>
        </div>

        <div ref={listRef} className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
          <div className="mx-auto flex max-w-[720px] flex-col gap-5">
            {s?.isDemo && (
              <Banner tone="info" title="Demo tutor" actions={<Button size="sm" variant="secondary" onClick={() => navigate("/settings")}>Connect ChatGPT</Button>}>
                Without ChatGPT, the tutor only quotes the most relevant passages from your materials. Nothing leaves this computer.
              </Banner>
            )}
            {s && (s.status === "needs_reauth" || s.status === "usage_limited" || s.status === "not_eligible") && !error && (
              <Banner tone="warning" title={s.status === "usage_limited" ? "ChatGPT usage limit reached" : s.status === "not_eligible" ? "ChatGPT plan not available" : "Reconnect ChatGPT"}>
                {s.statusDetail ?? "AI features are paused. Everything else keeps working."}
              </Banner>
            )}
            {!activeId && shown.length === 0 && !pending && (
              <EmptyState icon={Bot} title={`Ask about ${course.code}`} className="pt-8">
                Answers come from this course's materials, with links to the exact page. The tutor tells you when your materials don't cover something.
              </EmptyState>
            )}
            <ul className="flex flex-col">
              {shown.map((m) => (
                <MessageRow key={m.id} m={m} onAddToCheatSheet={onAddToCheatSheet} />
              ))}
              {pending && (
                <>
                  {!shown.some((m) => m.role === "user" && m.content === pending.text && m.createdAt > Date.now() - 60_000) && (
                    <MessageRow m={{ id: "pending-user", conversationId: "", role: "user", content: pending.text, state: "complete", sources: [], provider: null, model: null, isDemo: false, errorCode: null, createdAt: Date.now() }} />
                  )}
                  <li className="mt-4 flex gap-3" aria-live="polite" aria-busy="true">
                    <div className="mt-0.5 flex size-6 shrink-0 items-center justify-center rounded-pill border border-line bg-surface">
                      <Bot className="size-3.5 text-fg-secondary" aria-hidden />
                    </div>
                    <div className="min-w-0 flex-1">
                      <p className="mb-1 text-caption text-fg-secondary">Tutor</p>
                      {pending.streamed ? (
                        <div className="prose-reading" dangerouslySetInnerHTML={{ __html: renderMarkdown(pending.streamed) }} />
                      ) : (
                        <p className="text-callout text-fg-tertiary">Reading your materials…</p>
                      )}
                    </div>
                  </li>
                </>
              )}
            </ul>
            {error && errorBanner(error.e, () => send(error.text, error.requestId), () => navigate("/settings"))}
          </div>
        </div>

        <form
          className="border-t border-line-subtle bg-window/90 px-6 py-3 backdrop-blur"
          onSubmit={(e) => {
            e.preventDefault();
            if (draft.trim() && !pending) send(draft.trim());
          }}
        >
          <div className="mx-auto flex max-w-[720px] items-end gap-2">
            <Textarea
              ref={inputRef}
              rows={2}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={onKeyDown}
              placeholder={`Ask about ${course.code}…`}
              aria-label="Message the tutor"
              className="max-h-48 min-h-11 resize-none text-body-lg"
              maxLength={8000}
            />
            {pending ? (
              <Button variant="secondary" icon={<Square />} onClick={stop}>
                Stop
              </Button>
            ) : (
              <Button type="submit" variant="primary" icon={<Send />} disabled={!draft.trim()}>
                Send
                {draft.trim() && <Kbd className="ml-1 bg-white/20 text-accent-fg">{shortcutLabel("mod+enter")}</Kbd>}
              </Button>
            )}
          </div>
        </form>
      </section>
    </div>
    </div>
  );
}
