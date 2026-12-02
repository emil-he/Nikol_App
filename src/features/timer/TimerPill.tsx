import { useNavigate } from "react-router-dom";
import { Timer } from "lucide-react";

/** Interim pill: opens the Timer page. Replaced by the live global timer in Phase 2. */
export function TimerPill() {
  const navigate = useNavigate();
  return (
    <button
      type="button"
      onClick={() => navigate("/timer")}
      className="flex h-7 items-center gap-1.5 rounded-pill border border-line bg-raised px-2.5 text-callout font-medium text-fg-secondary shadow-1 hover:border-line-strong hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
    >
      <Timer className="size-3.5" aria-hidden />
      Start timer
    </button>
  );
}
