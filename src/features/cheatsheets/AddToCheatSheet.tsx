import { NotebookPen } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip } from "@/components/ui/overlay";

/**
 * CONTRACT STUB (Phase 6 branch). Phase 7 owns this file and replaces it at
 * merge with the real popover (design §6.10 item 4) and `cheat_entry_save`.
 * The exported types and signature must stay exactly as below.
 */
export type CheatSource =
  | { kind: "question"; courseId: string; questionId: string; attemptId: string | null; answerVisible: boolean; onRevealRequest?: () => Promise<void> }
  | { kind: "feedback"; courseId: string; attemptId: string }
  | { kind: "chat"; courseId: string; messageId: string; text: string };

export function AddToCheatSheetButton(props: { source: CheatSource; size?: "sm" | "md"; className?: string }) {
  return (
    <Tooltip content="Available after merge">
      <span tabIndex={0} className={props.className}>
        <Button variant="secondary" size={props.size ?? "sm"} icon={<NotebookPen />} disabled>
          Add to cheat sheet
        </Button>
      </span>
    </Tooltip>
  );
}
