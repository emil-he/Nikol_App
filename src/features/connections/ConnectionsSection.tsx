import { Card, CardHeader } from "@/components/ui/misc";
import { ConnectionsOnboarding } from "./ConnectionsOnboarding";

/** Interim Settings › Connections (live in Phases 4–5). */
export function ConnectionsSection() {
  return (
    <Card>
      <CardHeader title="Connections" />
      <div className="p-5">
        <ConnectionsOnboarding fullCalendar />
      </div>
    </Card>
  );
}
