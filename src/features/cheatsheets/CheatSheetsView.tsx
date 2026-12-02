import { NotebookPen } from "lucide-react";
import { EmptyState } from "@/components/ui/misc";

/** Interim placeholder — replaced when this feature's phase is implemented. */
export function CheatSheetsView(_: { courseId?: string }) {
  return (
    <EmptyState icon={NotebookPen} title="Cheat sheets">
      This part of StudySpace is being built in a later phase.
    </EmptyState>
  );
}
