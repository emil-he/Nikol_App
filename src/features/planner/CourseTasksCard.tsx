import { useQuery } from "@tanstack/react-query";
import { Card, CardHeader } from "@/components/ui/misc";
import { plannerApi, planKeys } from "@/lib/ipc/planner";
import { TaskList } from "./TaskEditor";

/** Course › Overview: the course's open study tasks (spec §10.2). */
export function CourseTasksCard({ courseId }: { courseId: string }) {
  const tasks = useQuery({ queryKey: planKeys.tasks({ courseId }), queryFn: () => plannerApi.tasks.list({ courseId }) });
  return (
    <Card>
      <CardHeader title="Study tasks" />
      <div className="px-5 py-3">
        <TaskList
          courseId={courseId}
          tasks={tasks.data ?? []}
          emptyText="No open tasks. Add specific tasks (e.g. “Ch 5 Round 2 — comparisons”) so the planner can schedule them."
        />
      </div>
    </Card>
  );
}
