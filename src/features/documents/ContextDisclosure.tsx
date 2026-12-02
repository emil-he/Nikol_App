import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { Info, ShieldCheck } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/overlay";
import { aiApi, aiKeys, type AiPurpose } from "@/lib/ipc/ai";
import { plural } from "@/lib/format";

const POLICY: Record<string, string> = {
  strict: "Strict — selected sources only",
  exam_only: "Exam scope — examinable material",
  general: "General — outside knowledge labeled",
};

/**
 * "What will be sent" disclosure (spec §6.2): lists the course excerpts and
 * settings an AI request would include. Local storage ≠ local inference.
 */
export function ContextDisclosure({
  courseId,
  purpose,
  chapterId,
  query,
  label = "What will be sent",
}: {
  courseId: string;
  purpose: AiPurpose;
  chapterId?: string | null;
  query?: string | null;
  label?: string;
}) {
  const [open, setOpen] = React.useState(false);
  const status = useQuery({ queryKey: aiKeys.status, queryFn: aiApi.status });
  const preview = useQuery({
    queryKey: ["ai-preview", courseId, purpose, chapterId ?? null, query ?? null],
    queryFn: () => aiApi.preview(courseId, purpose, { chapterId, query }),
    enabled: open,
  });
  const p = preview.data;
  const demo = status.data?.isDemo ?? true;
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="sm" icon={<Info />}>
          {label}
        </Button>
      </PopoverTrigger>
      <PopoverContent className="w-[380px]">
        <h3 className="flex items-center gap-1.5 text-title-3 text-fg">
          <ShieldCheck className="size-4 text-fg-secondary" aria-hidden /> What will be sent
        </h3>
        <p className="mt-1 text-callout text-fg-secondary">
          {demo
            ? "ChatGPT isn't connected, so nothing leaves this computer — the demo provider works locally."
            : "Sent to OpenAI using your ChatGPT plan. Tokens and other courses' data are never included."}
        </p>
        {preview.isLoading && <p className="mt-3 text-callout text-fg-tertiary">Checking…</p>}
        {p && (
          <div className="mt-3 flex flex-col gap-2 text-callout">
            <p className="text-fg">
              <span className="text-fg-secondary">Course:</span> {p.courseLabel}
            </p>
            <p className="text-fg">
              <span className="text-fg-secondary">Source policy:</span> {POLICY[p.policy] ?? p.policy}
            </p>
            <div>
              <p className="text-fg-secondary">
                {p.items.length > 0 ? `${plural(p.items.length, "excerpt")} · ${p.totalChars.toLocaleString()} characters` : "No excerpts"}
              </p>
              {p.items.length > 0 && (
                <ul className="mt-1 max-h-40 overflow-y-auto rounded-md bg-inset p-2 text-caption font-normal">
                  {p.items.map((i) => (
                    <li key={i.label} className="flex justify-between gap-2 py-0.5">
                      <span className="truncate text-fg">
                        {i.label} · {i.documentName}
                        {i.pageLabel ? ` · p. ${i.pageLabel}` : ""}
                      </span>
                      <span className="shrink-0 text-fg-tertiary">{i.examinable ? "examinable" : "supporting"}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
            <p className="text-caption font-normal text-fg-tertiary">
              Also included: your study-style preferences
              {p.includesCourseInstructions ? ", this course's tutor instructions" : ""}
              {p.includesTopicHistory ? ", recent topic results" : ""}
              {purpose === "tutor" ? " and the last few messages of this conversation" : ""}.
            </p>
            {p.notes.map((n) => (
              <p key={n} className="text-caption font-normal text-fg-tertiary">
                {n}
              </p>
            ))}
          </div>
        )}
      </PopoverContent>
    </Popover>
  );
}
