import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { toast } from "@/components/ui/toast";
import { isIpcError } from "@/lib/ipc/client";
import { matchesShortcut } from "@/lib/platform";
import { timerApi, timerKeys, type Attribution, type SaveInput, type TimerState } from "@/lib/ipc/timer";

export function useTimerState() {
  return useQuery({ queryKey: timerKeys.state, queryFn: timerApi.state, staleTime: Infinity });
}

export function errorText(e: unknown, fallback = "Something went wrong.") {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : fallback;
}

/** Invalidate everything that shows logged time. */
export function useInvalidateTime() {
  const qc = useQueryClient();
  return React.useCallback(() => {
    qc.invalidateQueries({ queryKey: timerKeys.history });
    qc.invalidateQueries({ queryKey: timerKeys.analytics });
  }, [qc]);
}

export function useTimerActions() {
  const qc = useQueryClient();
  const invalidateTime = useInvalidateTime();
  const set = (st: TimerState) => qc.setQueryData(timerKeys.state, st);
  const onError = (e: unknown) => toast.error(errorText(e, "The timer couldn't be updated."));
  const start = useMutation({ mutationFn: (a: Attribution) => timerApi.start(a), onSuccess: set, onError });
  const pause = useMutation({ mutationFn: () => timerApi.pause(), onSuccess: set, onError });
  const resume = useMutation({ mutationFn: () => timerApi.resume(), onSuccess: set, onError });
  const stop = useMutation({ mutationFn: () => timerApi.stop(), onSuccess: set, onError });
  const discard = useMutation({
    mutationFn: () => timerApi.discard(),
    onSuccess: (st) => {
      set(st);
      invalidateTime();
      toast.info("Session discarded");
    },
    onError,
  });
  const save = useMutation({
    mutationFn: (input: SaveInput) => timerApi.save(input),
    onSuccess: async (s) => {
      set(await timerApi.state());
      invalidateTime();
      const m = Math.floor(s.netS / 60);
      toast.success(`Session saved · ${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")} min`);
    },
    onError,
  });
  const update = useMutation({ mutationFn: (a: Attribution) => timerApi.updateActive(a), onSuccess: set, onError });
  const busy = start.isPending || pause.isPending || resume.isPending || stop.isPending || save.isPending || discard.isPending;
  return { start, pause, resume, stop, save, discard, update, busy };
}

/**
 * Mounted once in the shell (via TimerPill): keeps the cache in sync with
 * `timer://state`, handles ⌘⇧T, the menu "Start or Pause Timer" item, a stop
 * from the tray (navigate to save), and the close-while-running question.
 */
export function useTimerBridge(onCloseRequested: () => void, onQuitRequested: () => void) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const invalidateTime = useInvalidateTime();
  const { data } = useTimerState();
  const actions = useTimerActions();
  const stateRef = React.useRef(data);
  stateRef.current = data;

  React.useEffect(() => {
    const subs = [
      listen<TimerState>("timer://state", (e) => {
        const prev = qc.getQueryData<TimerState>(timerKeys.state);
        qc.setQueryData(timerKeys.state, e.payload);
        if (prev?.session?.state !== e.payload.session?.state || prev?.session?.gaps.length !== e.payload.session?.gaps.length) invalidateTime();
      }),
      listen("timer://needs-save", () => navigate("/timer")),
      listen("app://close-requested", () => onCloseRequested()),
      listen("app://quit-requested", () => onQuitRequested()),
    ];
    return () => {
      subs.forEach((p) => p.then((un) => un()));
    };
  }, [qc, navigate, invalidateTime, onCloseRequested, onQuitRequested]);

  const toggle = React.useCallback(() => {
    const s = stateRef.current?.session;
    if (!s) navigate("/timer");
    else if (s.state === "running") actions.pause.mutate();
    else if (s.state === "paused") actions.resume.mutate();
    else navigate("/timer");
  }, [actions.pause, actions.resume, navigate]);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (matchesShortcut(e, "mod+shift+t")) {
        e.preventDefault();
        toggle();
      }
    };
    const onMenu = (e: Event) => {
      if ((e as CustomEvent<string>).detail === "study:timer-toggle") toggle();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("studyspace:menu", onMenu);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("studyspace:menu", onMenu);
    };
  }, [toggle]);
}
