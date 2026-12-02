import { Bot } from "lucide-react";
import { GoogleCalendarCard } from "./GoogleCalendarCard";

/** Interim connections step — live Connect buttons arrive with Phases 4 (Google) and 5 (ChatGPT). */
export function ConnectionsOnboarding({ fullCalendar = false }: { fullCalendar?: boolean }) {
  return (
    <ul className="flex flex-col gap-3">
      {[
        { Icon: Bot, title: "ChatGPT", body: "Use your ChatGPT Plus or Pro plan for the tutor, question generation and grading." },
      ].map(({ Icon, title, body }) => (
        <li key={title} className="flex items-start gap-3 rounded-lg border border-line bg-surface p-4">
          <Icon className="mt-0.5 size-4 text-fg-secondary" aria-hidden />
          <div>
            <p className="text-body font-medium text-fg">{title}</p>
            <p className="text-callout text-fg-secondary">{body}</p>
            <p className="mt-1 text-caption font-normal text-fg-tertiary">Available in Settings › Connections.</p>
          </div>
        </li>
      ))}
      <li className="rounded-lg border border-line bg-surface p-4">
        <GoogleCalendarCard compact={!fullCalendar} />
      </li>
    </ul>
  );
}
