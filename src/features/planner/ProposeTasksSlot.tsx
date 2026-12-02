import * as React from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Bot, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Banner } from "@/components/ui/status";
import { insightsApi, type SuggestionSet } from "@/lib/ipc/insights";
import { aiApi, aiKeys } from "@/lib/ipc/ai";
import { isIpcError } from "@/lib/ipc/client";
import type { Assignment } from "@/lib/ipc/planner";
import { ContextDisclosure } from "@/features/documents/ContextDisclosure";
import { SuggestionReview } from "./SuggestedTasks";

/**
 * "Propose tasks" for an assignment (spec §4: the AI proposes an editable task
 * breakdown that the user approves). Uses the active provider: ChatGPT when
 * connected, otherwise the labelled demo provider. Nothing is created until the
 * user confirms in the review list.
 */
export function ProposeTasksSlot({ assignment }: { assignment: Assignment }) {
  const status = useQuery({ queryKey: aiKeys.status, queryFn: aiApi.status });
  const [result, setResult] = React.useState<SuggestionSet | null>(null);
  const propose = useMutation({
    mutationFn: () => insightsApi.proposeForAssignment(assignment.id),
    onSuccess: setResult,
  });
  const demo = status.data?.isDemo ?? true;
  return (
    <div className="flex flex-col items-end gap-1">
      <div className="flex items-center gap-2">
        <ContextDisclosure courseId={assignment.courseId} purpose="tasks" query={assignment.title} label="What will be sent" />
        <Button size="sm" variant="secondary" icon={<Bot />} loading={propose.isPending} onClick={() => propose.mutate()}>
          {demo ? "Propose tasks (demo)" : "Propose tasks"}
        </Button>
      </div>
      {propose.isError && (
        <Banner tone="danger" title="No proposals" className="mt-2 w-full">
          {isIpcError(propose.error) ? propose.error.message : "The proposal failed. Your tasks are unchanged."}
        </Banner>
      )}
      {result && (
        <div className="mt-3 w-full rounded-lg border border-line bg-surface p-4">
          <div className="mb-3 flex items-center justify-between">
            <h4 className="text-callout font-semibold text-fg">Proposed tasks — review before adding</h4>
            <Button size="icon-sm" variant="ghost" aria-label="Dismiss proposals" onClick={() => setResult(null)}>
              <X />
            </Button>
          </div>
          {result.items.length === 0 ? (
            <p className="text-callout text-fg-secondary">Every proposed task already exists for this assignment.</p>
          ) : (
            <SuggestionReview sets={[result]} onDone={() => setResult(null)} />
          )}
        </div>
      )}
    </div>
  );
}
