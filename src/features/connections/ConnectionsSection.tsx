import { Card, CardHeader } from "@/components/ui/misc";
import { ChatGptCard } from "./ChatGptCard";
import { GoogleCalendarCard } from "./GoogleCalendarCard";

/** Settings › Connections: ChatGPT (Phase 5) and Google Calendar (Phase 4) as divider rows, no nested cards. */
export function ConnectionsSection() {
  return (
    <Card>
      <CardHeader title="Connections" />
      <div className="flex flex-col gap-6 p-5">
        <ChatGptCard />
        <div className="border-t border-line-subtle pt-5">
          <GoogleCalendarCard />
        </div>
      </div>
    </Card>
  );
}
