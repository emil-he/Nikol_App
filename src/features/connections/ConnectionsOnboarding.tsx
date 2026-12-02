import { ChatGptCard } from "./ChatGptCard";
import { GoogleCalendarCard } from "./GoogleCalendarCard";

/** Onboarding connections step. Both are optional; skipping keeps the app fully usable. */
export function ConnectionsOnboarding() {
  return (
    <div className="flex flex-col gap-5 rounded-lg border border-line bg-surface p-5">
      <ChatGptCard />
      <div className="border-t border-line-subtle pt-5">
        <GoogleCalendarCard compact />
      </div>
    </div>
  );
}
