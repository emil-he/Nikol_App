import * as React from "react";
import { createPortal } from "react-dom";
import { useNavigate, useParams } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Check,
  CircleCheck,
  FileText,
  Flag,
  Globe,
  Info,
  Layers,
  Lightbulb,
  Loader2,
  Pause,
  ShieldCheck,
  SkipForward,
  TriangleAlert,
  X,
} from "lucide-react";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { useApp } from "@/app/appStore";
import { Button, Kbd } from "@/components/ui/button";
import { Badge, Banner, CourseChip, InlineNote, ProvenanceChip } from "@/components/ui/status";
import { ErrorState, Skeleton } from "@/components/ui/misc";
import { Popover, PopoverContent, PopoverTrigger, Tooltip } from "@/components/ui/overlay";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { isIpcError, requestId } from "@/lib/ipc/client";
import { practiceApi, practiceKeys, QUESTION_TYPE_LABELS, ROUND_LABELS, type PracticeSession, type PresentedQuestion } from "@/lib/ipc/practice";
import { revisionApi, revisionKeys } from "@/lib/ipc/revision";
import { matchesShortcut, shortcutLabel } from "@/lib/platform";
import { AddToCheatSheetButton } from "@/features/cheatsheets/AddToCheatSheet";
import { FeedbackPanel } from "./FeedbackPanel";
import { MathText } from "./MathText";
import { canSubmit, choiceIndexForKey, gradingErrorCopy, isEditable, progressSegments, roundProgressText, wordCount } from "./practiceState";

const POLICY = {
  strict: { Icon: ShieldCheck, label: "Strict sources" },
  exam_only: { Icon: Layers, label: "Exam scope" },
  general: { Icon: Globe, label: "General — outside knowledge labeled" },
} as const;

function errMsg(e: unknown) {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

/** Focused one-question-at-a-time practice (spec §7.2, design §6.10). */
export function PracticeScreen() {
  const { roundId = "" } = useParams();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const setFocusMode = useApp((s) => s.setFocusMode);
  const key = practiceKeys.session(roundId);
  const session = useQuery({ queryKey: key, queryFn: () => practiceApi.open(roundId), staleTime: Infinity, refetchOnWindowFocus: false });

  React.useEffect(() => {
    setFocusMode(true);
    return () => setFocusMode(false);
  }, [setFocusMode]);

  const setSession = (s: PracticeSession) => qc.setQueryData(key, s);
  const setCurrent = (q: PresentedQuestion) => qc.setQueryData<PracticeSession>(key, (old) => (old ? { ...old, current: q } : old));
  const refreshProgress = async () => {
    // Re-read round progress/items without moving the cursor.
    const s = qc.getQueryData<PracticeSession>(key);
    if (s?.current) setSession(await practiceApi.goto(roundId, s.current.questionId));
    qc.invalidateQueries({ queryKey: practiceKeys.rounds(s?.course.id ?? "") });
    qc.invalidateQueries({ queryKey: revisionKeys.all });
  };

  if (session.isError) return <ErrorState error={session.error} onRetry={() => session.refetch()} />;
  if (!session.data)
    return (
      <div className="mx-auto max-w-[680px] px-6 pt-16">
        <Skeleton className="h-8 w-64" />
        <Skeleton className="mt-6 h-72" />
      </div>
    );
  const s = session.data;
  const exit = () => navigate(`/courses/${s.course.id}/practice`);

  return (
    <div className="flex h-full flex-col" data-course={s.course.color}>
      <ToolbarSlot
        title={
          <span className="flex items-center gap-1.5 text-title-3">
            <span className="font-normal text-fg-secondary">{s.course.code}</span>
            <span className="text-fg-tertiary">›</span>
            <span>Practice</span>
          </span>
        }
      />
      <ScopeBar
        session={s}
        onPause={async () => {
          await practiceApi.pauseRound(roundId).catch(() => {});
          exit();
        }}
        onExit={exit}
        onJump={async (qid) => setSession(await practiceApi.goto(roundId, qid))}
      />
      <div className="min-h-0 flex-1 overflow-y-auto" data-practice-scroll>
        <div className="mx-auto w-full max-w-[680px] px-6 pb-12 pt-6">
          {s.current ? (
            <QuestionView key={s.current.questionId} session={s} q={s.current} setCurrent={setCurrent} setSession={setSession} refreshProgress={refreshProgress} />
          ) : (
            <RoundComplete session={s} onBack={exit} />
          )}
        </div>
      </div>
      {/* Action bar slot: pinned to the bottom of the content area (design §6.10). */}
      <div id="practice-actions" className="shrink-0" />
    </div>
  );
}

function ScopeBar({ session: s, onPause, onExit, onJump }: { session: PracticeSession; onPause: () => void; onExit: () => void; onJump: (q: string) => void }) {
  const cur = s.current;
  const segs = progressSegments(s.items, cur?.questionId ?? null, cur?.followUpOf ?? null);
  const pos = cur?.position ?? s.round.total;
  const p = POLICY[s.policy] ?? POLICY.strict;
  const where = [s.round.chapterName, s.round.title || ROUND_LABELS[s.round.roundType]].filter(Boolean).join(" · ");
  return (
    <div className="chrome shrink-0 border-b border-line-subtle bg-window px-6 py-2">
      <div className="mx-auto flex max-w-[1100px] flex-wrap items-center gap-x-4 gap-y-2">
        <div className="flex min-w-0 items-center gap-2">
          <CourseChip color={s.course.color} code={s.course.code} />
          <span className="truncate text-callout text-fg-secondary">{where}</span>
          <Badge className="gap-1">
            <p.Icon className="size-3" aria-hidden />
            {p.label}
          </Badge>
        </div>
        <div className="ml-auto flex items-center gap-3">
          <div className="flex flex-col items-end gap-1">
            <div className="flex items-center gap-2">
              <span className="text-caption tabular-nums text-fg-secondary">
                Question {Math.min(pos, Math.max(1, s.round.total))} of {s.round.total}
              </span>
              <ol className="flex gap-0.5" aria-label="Round progress">
                {segs.map((g) => (
                  <li key={g.questionId}>
                    <button
                      type="button"
                      onClick={() => onJump(g.questionId)}
                      aria-label={g.label}
                      aria-current={g.kind === "current" ? "step" : undefined}
                      className={cn(
                        "block h-1 w-5 rounded-pill focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus",
                        g.kind === "current" ? "bg-accent" : g.kind === "done" ? "bg-fg-secondary" : g.kind === "skipped" ? "bg-meter-track hatch-busy" : "bg-meter-track",
                      )}
                    />
                  </li>
                ))}
              </ol>
            </div>
            <span className="text-caption font-normal tabular-nums text-fg-tertiary">{roundProgressText(s.round)}</span>
          </div>
          <Button variant="ghost" size="sm" icon={<Pause />} onClick={onPause}>
            Pause round
          </Button>
          <Button variant="ghost" size="sm" icon={<X />} onClick={onExit}>
            Exit
          </Button>
        </div>
      </div>
    </div>
  );
}

function QuestionView({
  session,
  q,
  setCurrent,
  setSession,
  refreshProgress,
}: {
  session: PracticeSession;
  q: PresentedQuestion;
  setCurrent: (q: PresentedQuestion) => void;
  setSession: (s: PracticeSession) => void;
  refreshProgress: () => Promise<void>;
}) {
  const qc = useQueryClient();
  const [answer, setAnswer] = React.useState(q.draftAnswer);
  const [choiceIds, setChoiceIds] = React.useState<string[]>(q.draftChoiceIds);
  const [savedAt, setSavedAt] = React.useState<number | null>(q.draftSavedAt);
  const [flagged, setFlagged] = React.useState(q.flagged);
  const [idkOpen, setIdkOpen] = React.useState(false);
  const [hintConfirm, setHintConfirm] = React.useState(false);
  // "Resumed where you left off" only on the first load of a resumed question.
  const [showResumed, setShowResumed] = React.useState(
    () => session.resumed && session.current?.questionId === q.questionId && (!!q.draftAnswer || q.state !== "presenting") && !q.result,
  );
  const skipHintConfirm = React.useMemo(() => {
    try {
      return sessionStorage.getItem(`hint-ok:${q.roundId}`) === "1";
    } catch {
      return false;
    }
  }, [q.roundId]);
  const navigate = useNavigate();
  const [submitError, setSubmitError] = React.useState<unknown>(null);
  const submitRid = React.useRef<string | null>(null);
  const textRef = React.useRef<HTMLTextAreaElement>(null);
  const cheatRef = React.useRef<HTMLDivElement>(null);
  const failed = !!q.pendingAttempt && (q.pendingAttempt.status === "failed" || q.pendingAttempt.status === "cancelled");
  // A durable failed attempt locks the answer: Retry grades exactly what was stored (review P1-2).
  const editable = isEditable(q.state) && !q.pendingAttempt;
  const evaluated = !!q.result;
  const evaluating = q.state === "evaluating" || q.pendingAttempt?.status === "evaluating";
  const assisted = q.hintUsed || q.answerRevealed || q.correction || !!q.followUpOf;

  React.useEffect(() => setFlagged(q.flagged), [q.flagged]);

  // ---- autosave (debounced; "Draft saved" only after the backend confirms)
  const saveTimer = React.useRef<number | undefined>(undefined);
  const scheduleSave = (a: string, c: string[]) => {
    if (!editable) return;
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(async () => {
      try {
        setSavedAt(await practiceApi.saveDraft(q.roundId, q.questionId, a, c));
      } catch {
        setSavedAt(null);
      }
    }, 600);
  };
  React.useEffect(() => () => window.clearTimeout(saveTimer.current), []);

  const submit = useMutation({
    mutationFn: (iDontKnow: boolean) => {
      submitRid.current ??= requestId();
      window.clearTimeout(saveTimer.current);
      return practiceApi.submit(q.roundId, q.questionId, { answer, choiceIds, iDontKnow, requestId: submitRid.current });
    },
    onMutate: () => {
      setShowResumed(false);
      setSubmitError(null);
      setCurrent({ ...q, state: "evaluating", draftAnswer: answer, draftChoiceIds: choiceIds });
    },
    onSuccess: async (next) => {
      submitRid.current = null;
      setCurrent(next);
      await refreshProgress();
    },
    onError: async (e) => {
      submitRid.current = null;
      setSubmitError(e);
      // Reload the item: the attempt may be durable and failed (Retry), or not created (edit and resubmit).
      try {
        setCurrent(await practiceApi.goto(q.roundId, q.questionId).then((s) => s.current!));
      } catch {
        /* keep local state */
      }
    },
  });
  const retry = useMutation({
    mutationFn: () => practiceApi.retryEvaluation(q.roundId, q.questionId, q.pendingAttempt!.id),
    onMutate: () => setSubmitError(null),
    onSuccess: async (next) => {
      setCurrent(next);
      await refreshProgress();
    },
    onError: async (e) => {
      setSubmitError(e);
      setCurrent(await practiceApi.goto(q.roundId, q.questionId).then((s) => s.current!));
    },
  });
  const cancelEval = useMutation({
    mutationFn: () => practiceApi.cancelEvaluation(q.pendingAttempt?.id ?? ""),
    onSuccess: async () => setCurrent(await practiceApi.goto(q.roundId, q.questionId).then((s) => s.current!)),
  });
  const editAndResubmit = useMutation({
    mutationFn: () => practiceApi.cancelEvaluation(q.pendingAttempt!.id),
    onSuccess: async () => {
      setSubmitError(null);
      const next = await practiceApi.goto(q.roundId, q.questionId).then((s) => s.current!);
      setAnswer(next.draftAnswer);
      setChoiceIds(next.draftChoiceIds);
      setCurrent(next);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const hint = useMutation({ mutationFn: () => practiceApi.hint(q.roundId, q.questionId), onSuccess: setCurrent, onError: (e) => toast.error(errMsg(e)) });
  const next = useMutation({ mutationFn: () => practiceApi.next(q.roundId), onSuccess: setSession, onError: (e) => toast.error(errMsg(e)) });
  const skip = useMutation({ mutationFn: () => practiceApi.skip(q.roundId, q.questionId), onSuccess: setSession, onError: (e) => toast.error(errMsg(e)) });
  const tryAgain = useMutation({ mutationFn: () => practiceApi.tryAgain(q.roundId, q.questionId), onSuccess: setCurrent, onError: (e) => toast.error(errMsg(e)) });
  const followUp = useMutation({ mutationFn: () => practiceApi.followUp(q.roundId, q.questionId), onSuccess: setSession, onError: (e) => toast.error(errMsg(e)) });
  const dispute = useMutation({
    mutationFn: (v: { reason: string; o: { rubricItemId: string; points: number }[] }) => practiceApi.dispute(q.result!.attempt.id, v.reason, v.o),
    onSuccess: async () => {
      setCurrent(await practiceApi.goto(q.roundId, q.questionId).then((s) => s.current!));
      qc.invalidateQueries({ queryKey: revisionKeys.all });
      toast.success("Grade corrected");
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const flag = useMutation({
    mutationFn: (v: boolean) => revisionApi.flag(q.questionId, v),
    onMutate: (v) => setFlagged(v),
    onSuccess: (v) => {
      setFlagged(v);
      qc.invalidateQueries({ queryKey: revisionKeys.all });
    },
    onError: (e, v) => {
      setFlagged(!v);
      toast.error(errMsg(e));
    },
  });

  const canSend = canSubmit(q, answer, choiceIds) && !submit.isPending;

  // ---- keyboard
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (matchesShortcut(e, "mod+enter")) {
        e.preventDefault();
        if (evaluated && !next.isPending) next.mutate();
        else if (q.pendingAttempt?.status === "failed" && !retry.isPending) retry.mutate();
        else if (canSend) submit.mutate(false);
        return;
      }
      if (matchesShortcut(e, "mod+shift+r")) {
        e.preventDefault();
        flag.mutate(!flagged);
        return;
      }
      if (matchesShortcut(e, "mod+shift+c")) {
        e.preventDefault();
        cheatRef.current?.querySelector<HTMLButtonElement>("button:not([disabled])")?.click();
        return;
      }
      const t = e.target as HTMLElement | null;
      const typing = t?.closest("input, textarea, [contenteditable='true']");
      if (q.qtype === "mcq" && editable && !typing && !e.metaKey && !e.ctrlKey && !e.altKey) {
        const i = choiceIndexForKey(e.key, q.choices.length);
        if (i !== null) {
          e.preventDefault();
          const c = [q.choices[i]!.id];
          setChoiceIds(c);
          scheduleSave("", c);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  React.useEffect(() => {
    if (editable && q.qtype !== "mcq") textRef.current?.focus({ preventScroll: true });
  }, [editable, q.qtype]);

  const src = q.sources.find((x) => x.available) ?? q.sources[0];
  const words = wordCount(answer);

  return (
    <>
      {showResumed && (
        <InlineNote tone="info" className="mb-3">
          Resumed where you left off.
        </InlineNote>
      )}
      <article aria-labelledby="question-prompt" className="rounded-lg border border-line bg-surface px-8 py-7">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-caption font-normal text-fg-tertiary">
          <Badge>{QUESTION_TYPE_LABELS[q.qtype]}</Badge>
          <span className="tabular-nums">{q.maxPoints} pts</span>
          {src && (
            <span className="flex min-w-0 items-center gap-1" title="The question is based on this source">
              <FileText className="size-3 shrink-0" aria-hidden />
              <span className="truncate">
                {src.documentName}
                {src.pageLabel ? ` · p. ${src.pageLabel}` : ""}
              </span>
            </span>
          )}
          {q.topics[0] && <span className="truncate">{q.topics.map((t) => t.title).join(", ")}</span>}
          {q.followUpOf && <ProvenanceChip kind="proposed" label="Follow-up" />}
          {q.isDemo && <ProvenanceChip kind="demo" />}
          {editable && !q.hintUsed && !hintConfirm && (
            <Tooltip content="Using a hint makes this attempt assisted">
              <Button
                variant="ghost"
                size="sm"
                icon={<Lightbulb />}
                className="ml-auto"
                onClick={() => (skipHintConfirm ? hint.mutate() : setHintConfirm(true))}
                loading={hint.isPending}
                aria-expanded={hintConfirm}
              >
                Hint
              </Button>
            </Tooltip>
          )}
        </div>
        {hintConfirm && editable && !q.hintUsed && (
          <div role="group" aria-label="Confirm hint" className="mt-3 flex flex-wrap items-center gap-2 rounded-md border border-warning-border bg-warning-bg px-3 py-2">
            <TriangleAlert className="size-3.5 shrink-0 text-warning-fg" aria-hidden />
            <span className="text-callout text-fg">Show a hint? This attempt will count as assisted.</span>
            <label className="ml-auto flex items-center gap-1.5 text-caption text-fg-secondary">
              <input
                type="checkbox"
                className="size-3.5 accent-[var(--accent)]"
                onChange={(e) => {
                  try {
                    if (e.target.checked) sessionStorage.setItem(`hint-ok:${q.roundId}`, "1");
                    else sessionStorage.removeItem(`hint-ok:${q.roundId}`);
                  } catch {
                    /* per-viewer convenience only */
                  }
                }}
              />
              Don't ask again this round
            </label>
            <Button size="sm" variant="ghost" onClick={() => setHintConfirm(false)}>
              Cancel
            </Button>
            <Button
              size="sm"
              variant="secondary"
              autoFocus
              onClick={() => {
                setHintConfirm(false);
                hint.mutate();
              }}
            >
              Show hint
            </Button>
          </div>
        )}
        <h1 id="question-prompt" className="mt-4 max-w-[68ch] font-serif text-question font-normal text-fg">
          <MathText text={q.text} />
        </h1>
        {q.hintText && (
          <p className="mt-3 flex items-start gap-2 rounded-md bg-inset px-3 py-2 text-callout text-fg-secondary">
            <Lightbulb className="mt-0.5 size-3.5 shrink-0 text-warning-fg" aria-hidden />
            {q.hintText}
          </p>
        )}
        {assisted && !evaluated && (
          <InlineNote tone="warning" className="mt-3">
            {q.correction || q.followUpOf ? "Answering right after feedback counts as a correction, not an independent attempt." : "This attempt will count as assisted."}
          </InlineNote>
        )}
        {q.revealed && (
          <div className="mt-4 rounded-md border border-warning-border bg-warning-bg px-4 py-3">
            <p className="flex items-center gap-1.5 text-callout font-semibold text-fg">
              <TriangleAlert className="size-3.5 text-warning-fg" aria-hidden /> Answer revealed
            </p>
            <ul className="mt-1 list-disc pl-5 font-serif text-reading text-fg">
              {q.revealed.correctChoiceIds.length > 0
                ? q.choices.filter((c) => q.revealed!.correctChoiceIds.includes(c.id)).map((c) => <li key={c.id}><MathText text={c.text} /></li>)
                : q.revealed.rubric.map((r) => (
                    <li key={r.id}>
                      <MathText text={r.expected} /> <span className="font-sans text-caption text-fg-tertiary">({r.points} pts)</span>
                    </li>
                  ))}
            </ul>
          </div>
        )}

        <div className="mt-6">
          {q.qtype === "mcq" ? (
            <div role="radiogroup" aria-labelledby="question-prompt" className="flex flex-col gap-2">
              {q.choices.map((c) => {
                const selected = choiceIds.includes(c.id);
                const correct = q.result?.evaluation.correctChoiceIds.includes(c.id);
                return (
                  <button
                    key={c.id}
                    type="button"
                    role="radio"
                    aria-checked={selected}
                    disabled={!editable}
                    onClick={() => {
                      const v = [c.id];
                      setChoiceIds(v);
                      scheduleSave("", v);
                    }}
                    className={cn(
                      "flex min-h-12 w-full items-center gap-3 rounded-md border px-3 py-2.5 text-left text-body-lg text-fg transition-colors duration-[140ms] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus disabled:cursor-default",
                      selected ? "border-accent bg-accent-soft" : "border-line hover:border-line-strong",
                      evaluated && correct && "border-success-border bg-success-bg",
                    )}
                  >
                    <span className="flex size-[22px] shrink-0 items-center justify-center rounded-xs bg-inset font-mono text-caption text-fg-secondary">{c.key}</span>
                    <span className="min-w-0 flex-1">
                      <MathText text={c.text} />
                    </span>
                    {evaluated && correct && (
                      <span className="flex shrink-0 items-center gap-1 text-caption text-success-fg">
                        <CircleCheck className="size-4" aria-hidden /> Correct
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          ) : editable ? (
            <div className="relative">
              <textarea
                ref={textRef}
                value={answer}
                onChange={(e) => {
                  setAnswer(e.target.value);
                  setSavedAt(null);
                  scheduleSave(e.target.value, choiceIds);
                }}
                aria-label="Your answer"
                placeholder="Write your answer in your own words…"
                autoCorrect={q.qtype === "calculation" ? "off" : undefined}
                spellCheck={q.qtype === "calculation" ? false : undefined}
                autoCapitalize={q.qtype === "calculation" ? "off" : undefined}
                className="block min-h-40 w-full resize-y rounded-lg border border-line-strong bg-surface px-3.5 py-3 text-body-lg text-fg placeholder:text-fg-tertiary focus:border-accent focus-visible:outline-[3px] focus-visible:outline-offset-0 focus-visible:outline-[var(--focus-halo)]"
                style={{ maxHeight: 480 }}
              />
              <span className="pointer-events-none absolute bottom-2 right-3 text-caption font-normal tabular-nums text-fg-tertiary">{words} words</span>
            </div>
          ) : (
            <div className="whitespace-pre-wrap rounded-lg bg-inset px-3.5 py-3 text-body-lg text-fg" aria-label="Your answer" aria-readonly="true" role="textbox">
              {q.result?.attempt.answerText || q.pendingAttempt?.answerText || answer || <span className="text-fg-tertiary">No answer (I don't know)</span>}
            </div>
          )}
          <div className="mt-1.5 h-4 text-caption font-normal text-fg-tertiary" aria-live="polite">
            {editable && savedAt ? "Draft saved" : ""}
          </div>
        </div>

        {(evaluating || submit.isPending || retry.isPending) && (
          <div className="mt-2 flex items-center gap-2 text-callout text-fg-secondary" role="status">
            <Loader2 className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />
            Grading against the rubric…
            {q.pendingAttempt && (
              <Button variant="ghost" size="sm" onClick={() => cancelEval.mutate()} className="ml-auto">
                Cancel
              </Button>
            )}
          </div>
        )}
        {(failed || !!submitError) && !evaluating && !submit.isPending && !retry.isPending && (() => {
          const code = submitError && isIpcError(submitError) ? submitError.code : q.pendingAttempt?.errorCode;
          const copy = gradingErrorCopy(code, submitError ? errMsg(submitError) : q.pendingAttempt?.errorMessage);
          return (
            <Banner
              tone="danger"
              className="mt-3"
              title="This answer couldn't be graded"
              actions={
                copy.connect ? (
                  <Button size="sm" variant="secondary" onClick={() => navigate("/settings")}>
                    Connect ChatGPT
                  </Button>
                ) : undefined
              }
            >
              {copy.text} No grade was recorded{q.pendingAttempt ? "; your answer is saved." : "."}
            </Banner>
          );
        })()}
      </article>

      {q.result && (
        <div className="mt-5">
          <FeedbackPanel
            result={q.result}
            maxPoints={q.maxPoints}
            choices={q.choices}
            isFollowUp={!!q.followUpOf}
            topics={q.topics}
            onFollowUp={() => followUp.mutate()}
            followUpBusy={followUp.isPending}
            onTryAgain={() => tryAgain.mutate()}
            onDispute={(reason, o) => dispute.mutate({ reason, o })}
            disputeBusy={dispute.isPending}
          />
        </div>
      )}

      {/* Action bar: the left group is visible in every state (design §6.10). */}
      <ActionBarPortal>
      <div className="mx-auto flex h-16 w-full max-w-[680px] items-center gap-2 px-6">
        <Tooltip content={`${flagged ? "Remove revision flag" : "Mark for revision"} (${shortcutLabel("mod+shift+r")})`} side="top">
          <Button
            variant="secondary"
            size="sm"
            aria-pressed={flagged}
            icon={<Flag className={flagged ? "fill-current" : undefined} />}
            onClick={() => flag.mutate(!flagged)}
            className={flagged ? "border-accent-soft-border bg-accent-soft text-accent-text" : undefined}
          >
            {flagged ? "Marked for revision" : "Mark for revision"}
          </Button>
        </Tooltip>
        <div ref={cheatRef} data-practice-cheat>
          <AddToCheatSheetButton
            size="sm"
            source={
              evaluated
                ? { kind: "feedback", courseId: session.course.id, attemptId: q.result!.attempt.id }
                : {
                    kind: "question",
                    courseId: session.course.id,
                    questionId: q.questionId,
                    attemptId: q.pendingAttempt?.id ?? null,
                    answerVisible: q.answerRevealed,
                    onRevealRequest: async () => setCurrent(await practiceApi.reveal(q.roundId, q.questionId)),
                  }
            }
          />
        </div>
        <div className="ml-auto flex items-center gap-2">
          {q.pendingAttempt?.status === "failed" ? (
            <>
              <Tooltip content="Your saved answer will be replaced" side="top">
                <Button variant="ghost" onClick={() => editAndResubmit.mutate()} loading={editAndResubmit.isPending}>
                  Edit and resubmit
                </Button>
              </Tooltip>
              <Button variant="primary" onClick={() => retry.mutate()} loading={retry.isPending}>
                Retry grading <Kbd className="ml-1 bg-white/15 text-accent-fg">{shortcutLabel("mod+enter")}</Kbd>
              </Button>
            </>
          ) : evaluated ? (
            <Button variant="primary" onClick={() => next.mutate()} loading={next.isPending}>
              Next question <Kbd className="ml-1 bg-white/15 text-accent-fg">{shortcutLabel("mod+enter")}</Kbd>
            </Button>
          ) : (
            <>
              <Button variant="ghost" icon={<SkipForward />} onClick={() => skip.mutate()} disabled={evaluating || submit.isPending || !!q.pendingAttempt}>
                Skip
              </Button>
              <Popover open={idkOpen} onOpenChange={setIdkOpen}>
                <PopoverTrigger asChild>
                  <Button variant="ghost" disabled={!editable || submit.isPending}>
                    I don't know
                  </Button>
                </PopoverTrigger>
                <PopoverContent side="top" className="w-72">
                  <p className="text-callout text-fg">Record this as “I don't know”?</p>
                  <p className="mt-1 text-caption font-normal text-fg-secondary">It counts as an attempt with 0 points and shows you the answer. Skip instead if you want to come back to it.</p>
                  <div className="mt-3 flex justify-end gap-2">
                    <Button size="sm" variant="ghost" onClick={() => setIdkOpen(false)}>
                      Cancel
                    </Button>
                    <Button
                      size="sm"
                      variant="primary"
                      icon={<Check />}
                      onClick={() => {
                        setIdkOpen(false);
                        submit.mutate(true);
                      }}
                    >
                      Record
                    </Button>
                  </div>
                </PopoverContent>
              </Popover>
              <Button variant="primary" disabled={!canSend} loading={submit.isPending} onClick={() => submit.mutate(false)}>
                Submit <Kbd className={cn("ml-1", canSend ? "bg-white/15 text-accent-fg" : "bg-transparent text-fg-disabled")}>{shortcutLabel("mod+enter")}</Kbd>
              </Button>
            </>
          )}
        </div>
      </div>
      </ActionBarPortal>
      {!evaluated && editable && q.qtype === "mcq" && (
        <p className="mt-2 flex items-center gap-1.5 text-caption font-normal text-fg-tertiary">
          <Info className="size-3" aria-hidden /> Press A–{q.choices[q.choices.length - 1]?.key ?? "D"} or 1–{q.choices.length} to choose an option.
        </p>
      )}
    </>
  );
}

/** Renders children into the pinned action-bar slot below the scroll area. */
function ActionBarPortal({ children }: { children: React.ReactNode }) {
  const [el, setEl] = React.useState<HTMLElement | null>(null);
  React.useLayoutEffect(() => setEl(document.getElementById("practice-actions")), []);
  if (!el) return null;
  return createPortal(<div className="border-t border-line-subtle bg-window">{children}</div>, el);
}

function RoundComplete({ session: s, onBack }: { session: PracticeSession; onBack: () => void }) {
  const navigate = useNavigate();
  const mixed = useMutation({
    mutationFn: () => practiceApi.createMixedWeak(s.course.id),
    onSuccess: (id) => navigate(`/practice/${id}`),
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <section className="rounded-lg border border-line bg-surface px-8 py-8 text-center">
      <CircleCheck className="mx-auto size-8 text-success-fg" aria-hidden />
      <h1 className="mt-3 text-title-2 text-fg">{s.round.total === 0 ? "This round has no questions yet" : "Round complete"}</h1>
      {s.round.total > 0 ? (
        <p className="mt-1 text-body text-fg-secondary">
          {s.round.attempted} of {s.round.total} questions answered · {s.round.independent} independently
          {s.round.skipped ? ` · ${s.round.skipped} skipped` : ""}. Finishing a round doesn't mark topics as covered — your results do.
        </p>
      ) : (
        <p className="mt-1 text-body text-fg-secondary">Generate or write questions for it from the Practice tab.</p>
      )}
      <div className="mt-5 flex justify-center gap-2">
        <Button variant="secondary" onClick={onBack}>
          Back to practice
        </Button>
        {s.round.total > 0 && (
          <Button variant="primary" onClick={() => mixed.mutate()} loading={mixed.isPending}>
            Practice weak topics
          </Button>
        )}
      </div>
    </section>
  );
}
