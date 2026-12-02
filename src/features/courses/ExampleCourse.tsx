import { useNavigate } from "react-router-dom";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FlaskConical, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/misc";
import { toast } from "@/components/ui/toast";
import { insightsApi } from "@/lib/ipc/insights";
import { isIpcError } from "@/lib/ipc/client";
import { qk } from "@/lib/query";

/** "Try the example course" (spec §3.2: optional, synthetic, removable). */
export function TryExampleCourse({ stay, onCreated }: { stay?: boolean; onCreated?: (id: string) => void }) {
  // Also rendered during onboarding, which sits outside the router: navigate via the hash.
  const qc = useQueryClient();
  const create = useMutation({
    mutationFn: insightsApi.createExample,
    onSuccess: (id) => {
      qc.invalidateQueries({ queryKey: qk.coursesAll });
      qc.invalidateQueries({ queryKey: ["insights"] });
      toast.success("Example course added — remove it any time from its Settings tab");
      onCreated?.(id);
      if (!stay) window.location.hash = `#/courses/${id}`;
    },
    onError: (e) => toast.error(isIpcError(e) ? e.message : "The example course couldn't be created."),
  });
  return (
    <div className="flex flex-col items-center gap-1 text-center">
      <Button variant="link" icon={<FlaskConical />} loading={create.isPending} onClick={() => create.mutate()}>
        Try the example course
      </Button>
      <p className="text-caption font-normal text-fg-tertiary">Synthetic study-skills content to explore. It's kept out of your analytics.</p>
    </div>
  );
}

function useRemoveExample() {
  const navigate = useNavigate();
  const qc = useQueryClient();
  return useMutation({
    mutationFn: insightsApi.removeExample,
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: qk.coursesAll });
      qc.invalidateQueries({ queryKey: ["insights"] });
      qc.invalidateQueries({ queryKey: ["planning"] });
      toast.success("Example course removed");
      navigate("/courses");
    },
    onError: (e) => toast.error(isIpcError(e) ? e.message : "The example course couldn't be removed."),
  });
}

/** Ghost action for the example-course banner (design review #8, P3-1). */
export function RemoveExampleButton() {
  const remove = useRemoveExample();
  return (
    <Button size="sm" variant="ghost" icon={<Trash2 />} loading={remove.isPending} onClick={() => remove.mutate()}>
      Remove example course
    </Button>
  );
}

/** One-click removal for the example course (it is synthetic, so no typed confirmation). */
export function RemoveExampleCourse() {
  const remove = useRemoveExample();
  return (
    <Card>
      <CardHeader title="Example course" />
      <div className="flex items-start justify-between gap-6 p-5">
        <p className="text-callout text-fg-secondary">
          This course was created with synthetic content so you can explore StudySpace. Removing it deletes everything in it, including any practice or time you logged against it.
        </p>
        <Button variant="destructive-ghost" icon={<Trash2 />} loading={remove.isPending} onClick={() => remove.mutate()}>
          Remove example course
        </Button>
      </div>
    </Card>
  );
}
