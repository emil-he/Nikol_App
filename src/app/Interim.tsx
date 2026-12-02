import { Construction } from "lucide-react";
import { Page } from "./shell/AppShell";
import { ToolbarSlot } from "./shell/Toolbar";
import { EmptyState } from "@/components/ui/misc";

/** Development-only placeholder for routes whose phase is not implemented yet. */
export function Interim({ title }: { title: string }) {
  return (
    <Page>
      <ToolbarSlot title={title} />
      <EmptyState icon={Construction} title={title}>
        This part of StudySpace is being built in a later phase.
      </EmptyState>
    </Page>
  );
}
