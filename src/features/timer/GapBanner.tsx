import * as React from "react";
import { useTimezone } from "@/app/appStore";
import { Button } from "@/components/ui/button";
import { Banner } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { formatTime } from "@/lib/format";
import { pendingGaps, timerApi, type GapDto, type SessionDto } from "@/lib/ipc/timer";
import { errorText, useInvalidateTime } from "./useTimer";

/** Persistent banner for uncertain time; stays until the user decides (DESIGN_SYSTEM §6.12). */
const GAP_COPY: Record<GapDto["reason"], string> = {
  app_not_running: "StudySpace wasn't running",
  suspended: "Your computer appeared to be asleep",
  clock_jump: "Your computer's clock moved backwards",
};

export function GapBanner({ session, onEdit }: { session: SessionDto; onEdit?: () => void }) {
  const tz = useTimezone();
  const invalidate = useInvalidateTime();
  const [busy, setBusy] = React.useState(false);
  const gaps = pendingGaps(session);
  if (gaps.length === 0) return null;
  const g = gaps[0]!;
  const resolve = async (r: "included" | "excluded") => {
    setBusy(true);
    try {
      await timerApi.resolveGap(g.id, r);
      invalidate();
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const span = `${formatTime(g.start, tz)} and ${formatTime(g.end, tz)}`;
  const mins = Math.round((g.end - g.start) / 60_000);
  return (
    <Banner
      tone="warning"
      title={g.reason === "clock_jump" ? `${GAP_COPY[g.reason]} by ${mins} min — add that time back?` : `${GAP_COPY[g.reason]} between ${span} — include this time?`}
      actions={
        <>
          <Button size="sm" variant="secondary" disabled={busy} onClick={() => resolve("excluded")}>
            {g.reason === "clock_jump" ? "Don't add" : "Exclude"}
          </Button>
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => resolve("included")}>
            {g.reason === "clock_jump" ? "Add it" : "Include"}
          </Button>
          {onEdit && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={onEdit}>
              Edit…
            </Button>
          )}
        </>
      }
    >
      {g.reason === "clock_jump"
        ? "The session may be short by this amount. Nothing is added unless you choose."
        : `${mins} min ${gaps.length > 1 ? `(and ${gaps.length - 1} more gap${gaps.length > 2 ? "s" : ""}) ` : ""}not counted until you decide. Excluding is the default.`}
    </Banner>
  );
}

