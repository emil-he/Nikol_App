import { MessageCircleQuestion } from "lucide-react";
import { EmptyState } from "@/components/ui/misc";
import type { Course } from "@/lib/ipc/types";
/** Interim placeholder — replaced when this feature's phase is implemented. */
export function PracticeTab(_: { course: Course }) {
  return (
    <EmptyState icon={MessageCircleQuestion} title="Practice">
      This part of StudySpace is being built in a later phase.
    </EmptyState>
  );
}
