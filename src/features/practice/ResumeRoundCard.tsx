import { useNavigate } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { Play } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/misc";
import { practiceApi, practiceKeys } from "@/lib/ipc/practice";

/** "Continue: Ch 5 · Round 2, question 5 of 10" on Course › Overview. Renders nothing without an open round. */
export function ResumeRoundCard({ courseId }: { courseId: string }) {
  const navigate = useNavigate();
  const target = useQuery({ queryKey: practiceKeys.resume(courseId), queryFn: () => practiceApi.resumeTarget(courseId) });
  const t = target.data;
  if (!t) return null;
  const where = [t.round.chapterName, t.round.title].filter(Boolean).join(" · ");
  return (
    <Card className="flex flex-wrap items-center gap-3 p-5">
      <div className="min-w-0 flex-1">
        <p className="text-body text-fg">
          Continue: <span className="font-medium">{where}</span>
          <span className="tabular-nums text-fg-secondary">
            {" "}
            · question {Math.min(t.position, Math.max(1, t.round.total))} of {t.round.total}
          </span>
        </p>
        <p className="text-caption font-normal tabular-nums text-fg-tertiary">
          Attempted {t.round.attempted} · Independent {t.round.independent}
          {t.hasDraft ? " · unsent draft saved" : ""}
        </p>
      </div>
      <Button variant="secondary" icon={<Play />} onClick={() => navigate(`/practice/${t.round.id}`)}>
        Resume round
      </Button>
    </Card>
  );
}
