import * as React from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus, Trash2, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Input, Select } from "@/components/ui/field";
import { Inspector } from "@/components/ui/overlay";
import { Banner, InlineNote } from "@/components/ui/status";
import { Skeleton } from "@/components/ui/misc";
import { toast } from "@/components/ui/toast";
import { useTimezone } from "@/app/appStore";
import { api } from "@/lib/ipc/api";
import { isIpcError, requestId } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import { formatDuration, formatTime, formatDate } from "@/lib/format";
import { ACTIVITY_LABELS, attributionOf, pendingGaps, timerApi, timerKeys, type Activity, type Attribution, type SegmentInput, type SessionDto } from "@/lib/ipc/timer";
import { utcToZonedInput, zonedInputToUtc } from "@/lib/zoned";
import { AttributionFields } from "./AttributionFields";
import { errorText, useInvalidateTime } from "./useTimer";
import { GapBanner } from "./GapBanner";

interface Overlap {
  id: string;
  title: string;
  startedAt: number;
  endedAt: number | null;
}

function overlapsOf(e: unknown): Overlap[] {
  if (!isIpcError(e) || e.code !== "conflict") return [];
  const d = e.details as { overlaps?: Overlap[] } | undefined;
  return d?.overlaps ?? [];
}

function OverlapNotice({ overlaps }: { overlaps: Overlap[] }) {
  const tz = useTimezone();
  if (!overlaps.length) return null;
  return (
    <Banner tone="danger" title="This time is already logged">
      Each minute can only be logged once. Adjust the times, or edit the other session first:
      <ul className="mt-1 list-disc pl-5">
        {overlaps.map((o) => (
          <li key={o.id}>
            {o.title || "Untitled session"} · {formatDate(o.startedAt, tz)} {formatTime(o.startedAt, tz)}–{o.endedAt ? formatTime(o.endedAt, tz) : "now"}
          </li>
        ))}
      </ul>
    </Banner>
  );
}

function TimeRangeFields({
  start,
  end,
  onStart,
  onEnd,
  tz,
}: {
  start: string;
  end: string;
  onStart: (v: string) => void;
  onEnd: (v: string) => void;
  tz: string;
}) {
  return (
    <div className="grid grid-cols-2 gap-3">
      <Field label="Start" htmlFor="sess-start" help={`Times in ${tz}.`}>
        <Input id="sess-start" type="datetime-local" value={start} onChange={(e) => onStart(e.target.value)} />
      </Field>
      <Field label="End" htmlFor="sess-end">
        <Input id="sess-end" type="datetime-local" value={end} onChange={(e) => onEnd(e.target.value)} />
      </Field>
    </div>
  );
}

/** Add a session you forgot to time (retroactive / manual entry). */
export function ManualEntryPanel({ onClose }: { onClose: () => void }) {
  const tz = useTimezone();
  const qc = useQueryClient();
  const invalidate = useInvalidateTime();
  const now = Date.now();
  // Default to the hour before now, or before the running session so the first submit can't overlap it.
  const active = useQuery({ queryKey: timerKeys.state, queryFn: timerApi.state }).data?.session ?? null;
  const defaultEnd = active ? Math.min(now, active.startedAt) : now;
  const [attr, setAttr] = React.useState<Attribution>({ activity: "other" });
  const [start, setStart] = React.useState(utcToZonedInput(defaultEnd - 3600_000, tz));
  const [end, setEnd] = React.useState(utcToZonedInput(defaultEnd, tz));
  const [breakMin, setBreakMin] = React.useState("0");
  const [error, setError] = React.useState<string | null>(null);
  const [overlaps, setOverlaps] = React.useState<Overlap[]>([]);
  const [busy, setBusy] = React.useState(false);
  const rid = React.useRef(requestId());
  const s = zonedInputToUtc(start, tz);
  const e = zonedInputToUtc(end, tz);
  const brk = Math.max(0, Math.round(Number(breakMin) || 0));
  const preview = s !== null && e !== null && e > s ? Math.max(0, (e - s) / 1000 - brk * 60) : null;

  const submit = async () => {
    setError(null);
    setOverlaps([]);
    if (s === null || e === null) return setError("Enter a valid start and end.");
    setBusy(true);
    try {
      await timerApi.createManual({ attribution: attr, startedAt: s, endedAt: e, breakS: brk * 60 }, rid.current);
      invalidate();
      qc.invalidateQueries({ queryKey: timerKeys.state });
      toast.success(`Added ${formatDuration(preview ?? 0)}`);
      onClose();
    } catch (x) {
      rid.current = requestId();
      setOverlaps(overlapsOf(x));
      setError(overlapsOf(x).length ? null : errorText(x));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Inspector
      title="Add study time"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" loading={busy} onClick={submit}>
            Add session
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <TimeRangeFields start={start} end={end} onStart={setStart} onEnd={setEnd} tz={tz} />
        <Field label="Breaks inside this period" htmlFor="sess-break" help="Subtracted from the total.">
          <div className="flex items-center gap-2">
            <Input id="sess-break" inputMode="numeric" className="w-20 tabular-nums" value={breakMin} onChange={(x) => setBreakMin(x.target.value)} />
            <span className="text-callout text-fg-secondary">minutes</span>
          </div>
        </Field>
        <p className="text-callout text-fg-secondary">
          Counts as <span className="font-medium tabular-nums text-fg">{preview === null ? "—" : formatDuration(preview)}</span>
        </p>
        <AttributionFields compact idPrefix="manual" value={attr} onChange={setAttr} show={{ title: true, notes: true }} />
        <OverlapNotice overlaps={overlaps} />
        {error && <InlineNote tone="danger">{error}</InlineNote>}
      </div>
    </Inspector>
  );
}

interface SplitRow {
  key: string;
  mode: "minutes" | "range";
  minutes: string;
  start: string;
  end: string;
  courseId: string | null;
  chapterId: string | null;
  activity: Activity | "";
}

function SplitEditor({ session, onSaved }: { session: SessionDto; onSaved: (s: SessionDto) => void }) {
  const tz = useTimezone();
  const chapters = useQuery({ queryKey: qk.chapters(session.courseId ?? "none"), queryFn: () => api.chapters.list(session.courseId!), enabled: !!session.courseId });
  const toRow = (g: SessionDto["segments"][number]): SplitRow => ({
    key: g.id,
    mode: g.startAt !== null ? "range" : "minutes",
    minutes: String(Math.round(g.allocationS / 60)),
    start: g.startAt !== null ? utcToZonedInput(g.startAt, tz) : "",
    end: g.endAt !== null ? utcToZonedInput(g.endAt, tz) : "",
    courseId: g.courseId,
    chapterId: g.chapterId,
    activity: g.activity ?? "",
  });
  const [rows, setRows] = React.useState<SplitRow[]>(session.segments.map(toRow));
  const [error, setError] = React.useState<string | null>(null);
  const [busy, setBusy] = React.useState(false);
  const allocated = rows.filter((r) => r.mode === "minutes").reduce((a, r) => a + (Number(r.minutes) || 0) * 60, 0);
  const add = () =>
    setRows([...rows, { key: crypto.randomUUID(), mode: "minutes", minutes: "", start: "", end: "", courseId: session.courseId, chapterId: null, activity: "" }]);
  const save = async () => {
    setError(null);
    setBusy(true);
    try {
      const segs: SegmentInput[] = rows.map((r) =>
        r.mode === "minutes"
          ? { allocationS: Math.round((Number(r.minutes) || 0) * 60), courseId: r.courseId, chapterId: r.chapterId, activity: r.activity || null }
          : { startAt: zonedInputToUtc(r.start, tz), endAt: zonedInputToUtc(r.end, tz), courseId: r.courseId, chapterId: r.chapterId, activity: r.activity || null },
      );
      onSaved(await timerApi.setSegments(session.id, segs));
      toast.success(segs.length ? "Split saved" : "Split removed");
    } catch (x) {
      setError(errorText(x));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section aria-labelledby="split-title" className="flex flex-col gap-3">
      <div className="flex items-center justify-between">
        <h3 id="split-title" className="text-callout font-semibold text-fg">
          Split across chapters
        </h3>
        <Button size="sm" variant="ghost" icon={<Plus />} onClick={add} disabled={!session.courseId}>
          Add part
        </Button>
      </div>
      {!session.courseId ? (
        <p className="text-caption font-normal text-fg-tertiary">Choose a course for this session to split it across chapters.</p>
      ) : rows.length === 0 ? (
        <p className="text-caption font-normal text-fg-tertiary">All {formatDuration(session.netS)} count toward the session's own course and chapter.</p>
      ) : (
        <ul className="flex flex-col gap-2">
          {rows.map((r, i) => (
            <li key={r.key} className="flex flex-col gap-2 rounded-md bg-inset p-2.5">
              <div className="flex items-center gap-2">
                <Select inputSize="sm" aria-label="Chapter" value={r.chapterId ?? ""} onChange={(e) => setRows(rows.map((x, j) => (j === i ? { ...x, chapterId: e.target.value || null } : x)))}>
                  <option value="">Whole course</option>
                  {(chapters.data ?? []).map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </Select>
                {r.mode === "minutes" ? (
                  <>
                    <Input
                      inputSize="sm"
                      inputMode="numeric"
                      aria-label="Minutes"
                      className="w-16 tabular-nums"
                      value={r.minutes}
                      onChange={(e) => setRows(rows.map((x, j) => (j === i ? { ...x, minutes: e.target.value } : x)))}
                    />
                    <span className="text-caption text-fg-tertiary">min</span>
                  </>
                ) : (
                  <span className="whitespace-nowrap text-caption tabular-nums text-fg-secondary">
                    {r.start.slice(11)}–{r.end.slice(11)}
                  </span>
                )}
                <Button size="icon-sm" variant="ghost" aria-label="Remove part" onClick={() => setRows(rows.filter((_, j) => j !== i))}>
                  <X />
                </Button>
              </div>
              <div className="flex items-center gap-2">
                <Select inputSize="sm" aria-label="Activity" value={r.activity} onChange={(e) => setRows(rows.map((x, j) => (j === i ? { ...x, activity: e.target.value as Activity } : x)))}>
                  <option value="">Same activity</option>
                  {(Object.keys(ACTIVITY_LABELS) as Activity[]).map((a) => (
                    <option key={a} value={a}>
                      {ACTIVITY_LABELS[a]}
                    </option>
                  ))}
                </Select>
              </div>
            </li>
          ))}
        </ul>
      )}
      {rows.length > 0 && (
        <p className="text-caption font-normal tabular-nums text-fg-secondary">
          {formatDuration(allocated)} split · {formatDuration(Math.max(0, session.netS - allocated))} stays with the session ·{" "}
          {allocated > session.netS ? <span className="text-danger-fg">over by {formatDuration(allocated - session.netS)}</span> : `of ${formatDuration(session.netS)}`}
        </p>
      )}
      {error && <InlineNote tone="danger">{error}</InlineNote>}
      {(rows.length > 0 || session.segments.length > 0) && (
        <div className="flex justify-end">
          <Button size="sm" variant="secondary" loading={busy} onClick={save} disabled={allocated > session.netS}>
            Save split
          </Button>
        </div>
      )}
    </section>
  );
}

/** Edit a saved session: attribution, times, split, uncertain time, delete. */
export function SessionEditPanel({ id, onClose }: { id: string; onClose: () => void }) {
  const tz = useTimezone();
  const invalidate = useInvalidateTime();
  const q = useQuery({ queryKey: ["session", id], queryFn: () => timerApi.session(id) });
  const [s, setS] = React.useState<SessionDto | null>(null);
  const [attr, setAttr] = React.useState<Attribution>({});
  const [start, setStart] = React.useState("");
  const [end, setEnd] = React.useState("");
  const [reason, setReason] = React.useState("");
  const [error, setError] = React.useState<string | null>(null);
  const [overlaps, setOverlaps] = React.useState<Overlap[]>([]);
  const [busy, setBusy] = React.useState(false);

  const load = React.useCallback(
    (x: SessionDto) => {
      setS(x);
      setAttr(attributionOf(x));
      setStart(utcToZonedInput(x.startedAt, tz));
      setEnd(x.endedAt ? utcToZonedInput(x.endedAt, tz) : "");
    },
    [tz],
  );
  React.useEffect(() => {
    if (q.data) load(q.data);
  }, [q.data, load]);

  if (!s) {
    return (
      <Inspector title="Session" onClose={onClose}>
        {q.isError ? <InlineNote tone="danger">{errorText(q.error)}</InlineNote> : <Skeleton className="h-40" />}
      </Inspector>
    );
  }

  const save = async () => {
    setError(null);
    setOverlaps([]);
    const a = zonedInputToUtc(start, tz);
    const b = zonedInputToUtc(end, tz);
    if (a === null || b === null) return setError("Enter a valid start and end.");
    setBusy(true);
    try {
      const next = await timerApi.update(s.id, { expectedRevision: s.revision, attribution: attr, startedAt: a, endedAt: b, reason: reason || null });
      load(next);
      setReason("");
      invalidate();
      toast.success("Session updated");
    } catch (x) {
      setOverlaps(overlapsOf(x));
      setError(overlapsOf(x).length ? null : errorText(x));
    } finally {
      setBusy(false);
    }
  };
  const remove = async () => {
    try {
      await timerApi.setDeleted(s.id, true);
      invalidate();
      onClose();
      toast.success("Session deleted", {
        label: "Undo",
        run: () =>
          timerApi
            .setDeleted(s.id, false)
            .then(invalidate)
            .catch((e) => toast.error(errorText(e))),
      });
    } catch (x) {
      setError(errorText(x));
    }
  };

  return (
    <Inspector
      title={s.title || "Untitled session"}
      onClose={onClose}
      footer={
        <>
          <Button variant="destructive-ghost" icon={<Trash2 />} onClick={remove} className="mr-auto">
            Delete
          </Button>
          <Button variant="ghost" onClick={onClose}>
            Close
          </Button>
          <Button variant="primary" loading={busy} onClick={save}>
            Save changes
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-5">
        <p className="text-callout text-fg-secondary">
          Counts as <span className="font-medium tabular-nums text-fg">{s.netS < 60 ? `${s.netS} s` : formatDuration(s.netS)}</span>
          {s.pausedS >= 60 && <> · paused {formatDuration(s.pausedS)}</>}
          {s.origin !== "timer" && <> · added manually</>}
          {s.edited && <> · edited</>}
        </p>
        {pendingGaps(s).length > 0 && <GapBanner session={s} />}
        <TimeRangeFields start={start} end={end} onStart={setStart} onEnd={setEnd} tz={tz} />
        <AttributionFields compact idPrefix="edit" value={attr} onChange={setAttr} show={{ title: true, notes: true, chapter: s.segments.length === 0 }} />
        {s.segments.length > 0 && (
          <div className="flex flex-col gap-1.5">
            <p className="text-callout font-medium text-fg">Chapters</p>
            <ul className="rounded-md bg-inset px-3 py-2 text-callout">
              {s.segments.map((g) => (
                <li key={g.id} className="flex h-7 items-center justify-between gap-2">
                  <span className="truncate text-fg">{g.chapterName ?? "Whole course"}</span>
                  <span className="tabular-nums text-fg-secondary">{formatDuration(g.allocationS)}</span>
                </li>
              ))}
              {s.netS - s.segments.reduce((a, g) => a + g.allocationS, 0) > 0 && (
                <li className="flex h-7 items-center justify-between gap-2 text-fg-tertiary">
                  <span>Unallocated</span>
                  <span className="tabular-nums">{formatDuration(s.netS - s.segments.reduce((a, g) => a + g.allocationS, 0))}</span>
                </li>
              )}
            </ul>
            <p className="text-caption font-normal text-fg-tertiary">This session is split. Change chapters in “Split across chapters” below.</p>
          </div>
        )}
        <Field label="Reason for the change" htmlFor="edit-reason" optional help="Kept in the session's edit history.">
          <Input id="edit-reason" value={reason} onChange={(e) => setReason(e.target.value)} placeholder="e.g. Forgot to stop the timer" />
        </Field>
        <OverlapNotice overlaps={overlaps} />
        {error && <InlineNote tone="danger">{error}</InlineNote>}
        <div className="border-t border-line-subtle pt-4">
          <SplitEditor
            key={s.revision}
            session={s}
            onSaved={(next) => {
              load(next);
              invalidate();
            }}
          />
        </div>
      </div>
    </Inspector>
  );
}
