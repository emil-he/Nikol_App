import { ChartNoAxesColumn } from "lucide-react";
import { EmptyState } from "@/components/ui/misc";
import type { Course } from "@/lib/ipc/types";
/** Interim placeholder — replaced when this feature's phase is implemented. */
export function CourseAnalyticsTab(_: { course: Course }) {
  return (
    <EmptyState icon={ChartNoAxesColumn} title="Course analytics">
      This part of StudySpace is being built in a later phase.
    </EmptyState>
  );
}
