import * as React from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { ListTree } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/overlay";
import { ProvenanceChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { aiApi, aiKeys } from "@/lib/ipc/ai";
import { isIpcError, requestId } from "@/lib/ipc/client";
import type { Course } from "@/lib/ipc/types";
import { plural } from "@/lib/format";
import { ContextDisclosure } from "./ContextDisclosure";

/** "Suggest topics" from imported materials. Suggestions arrive as *proposed* topics the student must confirm. */
export function InventoryProposer({ course, chapterId, onProposed }: { course: Course; chapterId: string | null; onProposed: () => void }) {
  const [open, setOpen] = React.useState(false);
  const status = useQuery({ queryKey: aiKeys.status, queryFn: aiApi.status });
  const demo = status.data?.isDemo ?? true;
  const run = useMutation({
    mutationFn: () => aiApi.proposeInventory(course.id, chapterId, requestId()),
    onSuccess: (r) => {
      setOpen(false);
      onProposed();
      if (r.created === 0) toast.info("No new topics were found in these materials.");
      else toast.success(`${plural(r.created, "topic")} suggested — review them below`);
    },
    onError: (e) => toast.error(isIpcError(e) ? e.message : "Topic suggestions failed."),
  });
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost" icon={<ListTree />}>
          Suggest topics
        </Button>
      </PopoverTrigger>
      <PopoverContent className="w-[360px]">
        <h3 className="flex items-center gap-2 text-title-3 text-fg">
          Suggest topics {demo && <ProvenanceChip kind="demo" />}
        </h3>
        <p className="mt-1 text-callout text-fg-secondary">
          {demo
            ? "The demo provider lists the opening sentence of passages in your materials. Connect ChatGPT for a real topic inventory."
            : "ChatGPT reads this " + (chapterId ? "chapter's" : "course's") + " materials and proposes examinable concepts, each linked to its source."}{" "}
          Nothing counts toward coverage until you confirm it.
        </p>
        <div className="mt-3 flex items-center justify-between">
          <ContextDisclosure courseId={course.id} purpose="inventory" chapterId={chapterId} />
          <Button size="sm" variant="primary" loading={run.isPending} onClick={() => run.mutate()}>
            Suggest
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
