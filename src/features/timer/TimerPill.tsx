import * as React from "react";
import { useNavigate } from "react-router-dom";
import { Pause, Play, Square, Timer, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/overlay";
import { CourseChip, Badge } from "@/components/ui/status";
import { cn } from "@/lib/cn";
import { formatClock, formatTime, spokenDuration } from "@/lib/format";
import { useNow } from "@/lib/useNow";
import { useTimezone } from "@/app/appStore";
import { ACTIVITY_LABELS, liveSeconds, pendingGaps, type Attribution, type TimerState } from "@/lib/ipc/timer";
import { useTimerActions, useTimerBridge, useTimerState } from "./useTimer";
import { AttributionFields } from "./AttributionFields";
import { CloseWhileRunningDialog, QuitWhileRunningDialog } from "./CloseDialog";

/** Live H:MM:SS with dimmed seconds (DESIGN_SYSTEM §6.12). */
export function ClockDigits({ seconds, className, secondsClassName }: { seconds: number; className?: string; secondsClassName?: string }) {
  const c = formatClock(seconds);
  return (
    <span className={cn("tabular-nums", className)}>
      {c.main}
      <span className={cn("opacity-60", secondsClassName)}>:{c.seconds}</span>
    </span>
  );
}

export function useLiveSeconds(st: TimerState | undefined) {
  const running = st?.session?.state === "running";
  const now = useNow(running ? 1000 : 60_000);
  return st ? liveSeconds(st, Math.max(now, st.snapshotAt)) : 0;
}

/** Persistent compact timer in the toolbar (every route). */
export function TimerPill() {
  const navigate = useNavigate();
  const tz = useTimezone();
  const [closeAsk, setCloseAsk] = React.useState(false);
  const [quitAsk, setQuitAsk] = React.useState(false);
  const onCloseRequested = React.useCallback(() => setCloseAsk(true), []);
  const onQuitRequested = React.useCallback(() => setQuitAsk(true), []);
  useTimerBridge(onCloseRequested, onQuitRequested);
  const { data } = useTimerState();
  const actions = useTimerActions();
  const secs = useLiveSeconds(data);
  const [open, setOpen] = React.useState(false);
  const [draft, setDraft] = React.useState<Attribution>({ activity: "other" });
  const s = data?.session ?? null;
  const state = s?.state ?? "idle";
  const needsReview = pendingGaps(s).length > 0;

  // Announce state changes only (never every second).
  const [announce, setAnnounce] = React.useState("");
  const prevState = React.useRef(state);
  React.useEffect(() => {
    if (prevState.current !== state) {
      setAnnounce(state === "running" ? "Timer running" : state === "paused" ? "Timer paused" : state === "stopped_pending_save" ? "Timer stopped, not saved yet" : "Timer idle");
      prevState.current = state;
    }
  }, [state]);

  const label = needsReview
    ? `Timer needs review: uncertain time to include or exclude. ${spokenDuration(secs)} counted so far`
    : state === "idle"
      ? "Start timer"
      : `Timer ${state === "running" ? "running" : state === "paused" ? "paused" : "stopped, not saved"}, ${spokenDuration(secs)}${s?.courseTitle ? `, ${s.courseTitle}` : ""}`;

  const pill = (
    <span className="flex h-7 items-center rounded-pill border border-line bg-raised shadow-1 transition-colors duration-[140ms] hover:border-line-strong">
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={label}
          className="flex h-full items-center gap-2 rounded-pill pl-2.5 pr-2 text-callout font-medium outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
        >
          {state === "idle" && (
            <>
              <Timer className="size-3.5 text-fg-secondary" aria-hidden />
              <span className="text-fg-secondary">Start timer</span>
            </>
          )}
          {state === "running" && (
            <>
              <span
                data-course={s?.courseColor ?? undefined}
                className={cn("size-2 shrink-0 rounded-pill breathe", s?.courseColor ? "bg-course" : "bg-fg-secondary")}
                aria-hidden
              />
              <ClockDigits seconds={secs} className="min-w-[52px] text-fg" />
            </>
          )}
          {state === "paused" && (
            <>
              <Pause className="size-3 shrink-0 text-warning-fg" aria-hidden />
              <ClockDigits seconds={secs} className="min-w-[52px] text-fg-secondary" />
            </>
          )}
          {state === "stopped_pending_save" && (
            <>
              <Square className="size-3 shrink-0 text-warning-fg" aria-hidden />
              <ClockDigits seconds={secs} className="min-w-[52px] text-fg-secondary" />
              <span className="text-caption text-warning-fg">Unsaved</span>
            </>
          )}
          {s?.courseCode && state !== "idle" && <span className="hidden text-caption font-medium text-fg-tertiary min-[1100px]:inline">{s.courseCode}</span>}
          {needsReview && <TriangleAlert className="size-3 shrink-0 text-warning-fg" aria-hidden />}
        </button>
      </PopoverTrigger>
      {(state === "running" || state === "paused") && (
        <button
          type="button"
          aria-label={state === "running" ? "Pause timer" : "Resume timer"}
          disabled={actions.busy}
          onClick={() => (state === "running" ? actions.pause.mutate() : actions.resume.mutate())}
          className="mr-1 flex size-[22px] items-center justify-center rounded-pill text-fg-secondary hover:bg-hover hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus disabled:opacity-50"
        >
          {state === "running" ? <Pause className="size-3" /> : <Play className="size-3" />}
        </button>
      )}
    </span>
  );

  return (
    <>
      <span className="sr-only" aria-live="polite">
        {announce}
      </span>
      <Popover open={open} onOpenChange={setOpen}>
        {pill}
        <PopoverContent className="w-80">
          {state === "idle" ? (
            <form
              className="flex flex-col gap-3"
              onSubmit={(e) => {
                e.preventDefault();
                actions.start.mutate(draft, { onSuccess: () => setOpen(false) });
              }}
            >
              <h2 className="text-title-3 text-fg">Start a study session</h2>
              <AttributionFields compact idPrefix="pill" value={draft} onChange={setDraft} />
              <div className="flex items-center justify-between pt-1">
                <Button
                  variant="link"
                  size="sm"
                  onClick={() => {
                    setOpen(false);
                    navigate("/timer");
                  }}
                >
                  Open Timer
                </Button>
                <Button type="submit" variant="primary" size="sm" icon={<Play />} loading={actions.start.isPending}>
                  Start
                </Button>
              </div>
            </form>
          ) : (
            <div className="flex flex-col gap-3">
              <div>
                <p className="truncate text-title-3 text-fg">{s?.title || "Untitled session"}</p>
                <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                  {s?.courseCode && s.courseColor ? <CourseChip color={s.courseColor} code={s.courseCode} /> : <Badge>Uncategorized</Badge>}
                  {s?.chapterName && <Badge>{s.chapterName}</Badge>}
                  <Badge>{ACTIVITY_LABELS[s!.activity]}</Badge>
                </div>
              </div>
              <ClockDigits seconds={secs} className="font-display text-stat text-fg" />
              <p className="text-caption font-normal text-fg-tertiary">
                Started {formatTime(s!.startedAt, tz)}
                {s!.pausedS >= 60 ? ` · paused ${Math.floor(s!.pausedS / 60)} min` : ""}
              </p>
              <div className="flex items-center gap-2">
                {state === "running" && (
                  <Button variant="primary" size="sm" icon={<Pause />} onClick={() => actions.pause.mutate()} loading={actions.pause.isPending}>
                    Pause
                  </Button>
                )}
                {state === "paused" && (
                  <Button variant="primary" size="sm" icon={<Play />} onClick={() => actions.resume.mutate()} loading={actions.resume.isPending}>
                    Resume
                  </Button>
                )}
                {(state === "running" || state === "paused") && (
                  <Button
                    size="sm"
                    icon={<Square />}
                    onClick={() =>
                      actions.stop.mutate(undefined, {
                        onSuccess: () => {
                          setOpen(false);
                          navigate("/timer");
                        },
                      })
                    }
                  >
                    Stop
                  </Button>
                )}
                {state === "stopped_pending_save" && (
                  <Button
                    variant="primary"
                    size="sm"
                    onClick={() => {
                      setOpen(false);
                      navigate("/timer");
                    }}
                  >
                    Review and save
                  </Button>
                )}
                <Button
                  variant="ghost"
                  size="sm"
                  className="ml-auto"
                  onClick={() => {
                    setOpen(false);
                    navigate("/timer");
                  }}
                >
                  Open Timer
                </Button>
              </div>
            </div>
          )}
        </PopoverContent>
      </Popover>
      <CloseWhileRunningDialog open={closeAsk} onOpenChange={setCloseAsk} />
      <QuitWhileRunningDialog open={quitAsk} onOpenChange={setQuitAsk} />
    </>
  );
}
