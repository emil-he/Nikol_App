import { useNavigate } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { Plus, Sunrise } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/misc";
import { api } from "@/lib/ipc/api";
import { qk } from "@/lib/query";
import { formatLongDate } from "@/lib/format";
import { useTimezone } from "@/app/appStore";
import { useNow } from "@/lib/useNow";

/** Interim Overview (full dashboard in Phase 8). */
export function Overview() {
  const tz = useTimezone();
  const now = useNow(60_000);
  const navigate = useNavigate();
  const courses = useQuery({ queryKey: qk.courses(false), queryFn: () => api.courses.list(false) });
  return (
    <Page>
      <ToolbarSlot title="Overview" />
      <h1 className="pt-2 font-display text-display text-fg">{formatLongDate(now, tz)}</h1>
      {courses.data && courses.data.length === 0 && (
        <EmptyState
          icon={Sunrise}
          title="Your day will appear here"
          action={
            <Button variant="primary" icon={<Plus />} onClick={() => navigate("/courses")}>
              Add a course
            </Button>
          }
        >
          Once you add a course and a deadline, today's plan, reviews and study time show up here.
        </EmptyState>
      )}
    </Page>
  );
}
