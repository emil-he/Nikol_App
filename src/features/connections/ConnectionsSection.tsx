import { CalendarDays } from "lucide-react";
import { Card, CardHeader } from "@/components/ui/misc";
import { ChatGptCard } from "./ChatGptCard";

/** Settings › Connections. ChatGPT is live; Google Calendar arrives in Phase 4. */
export function ConnectionsSection() {
  return (
    <Card>
      <CardHeader title="Connections" />
      <div className="flex flex-col gap-6 p-5">
        <ChatGptCard />
        <div className="flex items-start gap-3 border-t border-line-subtle pt-5">
          <div className="flex size-8 shrink-0 items-center justify-center rounded-md border border-line-subtle bg-inset">
            <CalendarDays className="size-4 text-fg-secondary" aria-hidden />
          </div>
          <div>
            <p className="text-body font-medium text-fg">Google Calendar</p>
            <p className="text-callout text-fg-secondary">Read your busy times so study blocks never clash with meetings or classes. Read-only.</p>
            <p className="mt-1 text-caption font-normal text-fg-tertiary">Not available yet — calendar sync is being built.</p>
          </div>
        </div>
      </div>
    </Card>
  );
}
