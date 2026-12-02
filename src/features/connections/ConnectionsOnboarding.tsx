import { CalendarDays } from "lucide-react";
import { ChatGptCard } from "./ChatGptCard";

/** Onboarding connections step. Both are optional; skipping keeps the app fully usable. */
export function ConnectionsOnboarding() {
  return (
    <ul className="flex flex-col gap-3">
      <li className="rounded-lg border border-line bg-surface p-4">
        <ChatGptCard />
      </li>
      <li className="flex items-start gap-3 rounded-lg border border-line bg-surface p-4">
        <CalendarDays className="mt-0.5 size-4 text-fg-secondary" aria-hidden />
        <div>
          <p className="text-body font-medium text-fg">Google Calendar</p>
          <p className="text-callout text-fg-secondary">Read your busy times so study blocks never clash with meetings or classes. Read-only.</p>
          <p className="mt-1 text-caption font-normal text-fg-tertiary">Coming soon — you'll find it in Settings › Connections.</p>
        </div>
      </li>
    </ul>
  );
}
