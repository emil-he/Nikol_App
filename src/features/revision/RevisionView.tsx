import { Flag } from "lucide-react";
import { EmptyState } from "@/components/ui/misc";

/** Interim placeholder — replaced when this feature's phase is implemented. */
export function RevisionView(_: { courseId?: string }) {
  return (
    <EmptyState icon={Flag} title="Revision">
      This part of StudySpace is being built in a later phase.
    </EmptyState>
  );
}
