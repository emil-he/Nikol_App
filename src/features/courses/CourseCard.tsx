import { Link, useNavigate } from "react-router-dom";
import { Archive, ArchiveRestore, BadgeCheck, BookOpen, CalendarClock, CalendarPlus, ListChecks, MoreHorizontal, Pencil, Pin, PinOff, Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from "@/components/ui/overlay";
import { Meter } from "@/components/ui/misc";
import { Badge } from "@/components/ui/status";
import { formatDate, percent, plural, relativeDays } from "@/lib/format";
import type { CourseSummary } from "@/lib/ipc/types";
import { useTimezone } from "@/app/appStore";

const NO_TOPICS = "No confirmed topics yet — confirm the topic inventory to track this.";

export function CourseCard({
  course,
  now,
  onPin,
  onArchive,
  onEdit,
}: {
  course: CourseSummary;
  now: number;
  onPin: (pinned: boolean) => void;
  onArchive: (archived: boolean) => void;
  onEdit: () => void;
}) {
  const tz = useTimezone();
  const navigate = useNavigate();
  const c = course;
  const href = `/courses/${c.id}`;
  return (
    <article
      data-course={c.color}
      data-archived={c.archived || undefined}
      className="group relative flex min-h-[212px] flex-col overflow-hidden rounded-lg border border-line bg-surface transition-[border-color,box-shadow,transform] duration-[140ms] ease-standard hover:-translate-y-px hover:border-line-strong hover:shadow-2 motion-reduce:hover:translate-y-0"
    >
      <div className="flex items-center gap-1.5 border-b border-course-tint-border bg-course-tint px-4 py-3">
        <span className="size-1.5 rounded-pill bg-course" aria-hidden />
        <span className="text-caption font-semibold tracking-[0.02em] text-course">{c.code}</span>
        {c.isExample && <Badge className="ml-1">Example</Badge>}
        {c.archived && (
          <Badge className="ml-1 gap-1">
            <Archive className="size-3" aria-hidden />
            Archived
          </Badge>
        )}
        <span className="ml-auto truncate text-caption font-normal text-fg-tertiary">{c.semesterLabel ?? ""}</span>
      </div>
      <div className="flex flex-1 flex-col p-4">
        <h3 className="line-clamp-2 text-title-3 text-fg">
          {/* Whole card is one link target; overflow menu is a separate tab stop. */}
          <Link to={href} className="outline-none after:absolute after:inset-0 after:content-[''] focus-visible:after:rounded-lg focus-visible:after:outline-2 focus-visible:after:outline-offset-2 focus-visible:after:outline-focus [cursor:default]">
            {c.title}
          </Link>
        </h3>
        <div className="mt-3 text-caption font-normal">
          {c.nextAssessment ? (
            <p className="flex items-center gap-1.5 text-fg-secondary">
              <CalendarClock className="size-3.5 shrink-0" aria-hidden />
              <span className="truncate">
                {c.nextAssessment.title} · {formatDate(c.nextAssessment.dueAt, tz)}
                <span className="text-fg-tertiary"> · {relativeDays(c.nextAssessment.dueAt, now, tz)}</span>
              </span>
            </p>
          ) : (
            <p className="relative z-10 flex items-center gap-1.5 text-fg-tertiary">
              No upcoming assessment
              <button
                type="button"
                onClick={() => navigate(`/courses/${c.id}/settings#assessments`)}
                className="inline-flex items-center gap-1 text-accent-text hover:underline [cursor:pointer]"
              >
                <CalendarPlus className="size-3" aria-hidden /> Add
              </button>
            </p>
          )}
        </div>
        <div className="mt-auto flex flex-col gap-1.5 pt-4">
          <Meter
            label="Reading"
            icon={BookOpen}
            tone="reading"
            value={c.chaptersRead}
            max={c.chapterCount}
            display={`${c.chaptersRead}/${c.chapterCount}`}
            naHint="No chapters yet — add chapters to track reading."
          />
          <Meter
            label="Coverage"
            icon={ListChecks}
            tone="coverage"
            value={c.assessedTopics}
            max={c.confirmedTopics}
            display={percent(c.assessedTopics, c.confirmedTopics)}
            naHint={NO_TOPICS}
          />
          <Meter
            label="Mastery"
            icon={BadgeCheck}
            tone="mastery"
            value={c.masteredTopics}
            max={c.confirmedTopics}
            display={percent(c.masteredTopics, c.confirmedTopics)}
            naHint={NO_TOPICS}
          />
        </div>
      </div>
      <div className="relative z-10 flex items-center justify-between border-t border-line-subtle px-4 py-1.5">
        <span className="text-caption font-normal text-fg-tertiary">{plural(c.chapterCount, "chapter")}</span>
        <Menu>
          <MenuTrigger asChild>
            <Button variant="ghost" size="icon-sm" aria-label={`Actions for ${c.code}`}>
              <MoreHorizontal />
            </Button>
          </MenuTrigger>
          <MenuContent>
            <MenuItem icon={<BookOpen />} onSelect={() => navigate(href)}>
              Open
            </MenuItem>
            <MenuItem icon={<Pencil />} onSelect={onEdit}>
              Edit details
            </MenuItem>
            <MenuItem icon={c.pinned ? <PinOff /> : <Pin />} onSelect={() => onPin(!c.pinned)}>
              {c.pinned ? "Unpin from sidebar" : "Pin to sidebar"}
            </MenuItem>
            <MenuSeparator />
            <MenuItem icon={c.archived ? <ArchiveRestore /> : <Archive />} onSelect={() => onArchive(!c.archived)}>
              {c.archived ? "Restore" : "Archive"}
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>
    </article>
  );
}

export function NewCourseCard({ onClick }: { onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex min-h-[212px] flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-line bg-transparent text-callout font-medium text-fg-secondary transition-colors duration-[140ms] hover:border-line-strong hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
    >
      <Plus className="size-5" aria-hidden />
      New course
    </button>
  );
}
