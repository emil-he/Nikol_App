import { TryExampleCourse } from "./ExampleCourse";
import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Library, Plus } from "lucide-react";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { Button } from "@/components/ui/button";
import { SearchInput, Select, Checkbox } from "@/components/ui/field";
import { EmptyState, ErrorState, Skeleton } from "@/components/ui/misc";
import { Inspector } from "@/components/ui/overlay";
import { toast } from "@/components/ui/toast";
import { api } from "@/lib/ipc/api";
import { isIpcError } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import { matchesShortcut } from "@/lib/platform";
import type { Course, CourseSummary } from "@/lib/ipc/types";
import { CourseCard, NewCourseCard } from "./CourseCard";
import { CourseForm } from "./CourseForm";
import { useNow } from "@/lib/useNow";

type Sort = "recent" | "deadline" | "code" | "title";

function sortCourses(list: CourseSummary[], sort: Sort): CourseSummary[] {
  const out = [...list];
  out.sort((a, b) => {
    if (a.archived !== b.archived) return a.archived ? 1 : -1;
    switch (sort) {
      case "recent":
        return (b.lastOpenedAt ?? b.createdAt) - (a.lastOpenedAt ?? a.createdAt);
      case "deadline":
        return (a.nextAssessment?.dueAt ?? Infinity) - (b.nextAssessment?.dueAt ?? Infinity) || a.code.localeCompare(b.code);
      case "title":
        return a.title.localeCompare(b.title);
      default:
        return a.code.localeCompare(b.code, undefined, { numeric: true });
    }
  });
  return out;
}

export function CourseLibrary() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const now = useNow(60_000);
  const [showArchived, setShowArchived] = React.useState(false);
  const [query, setQuery] = React.useState("");
  const [sort, setSort] = React.useState<Sort>("recent");
  const [panel, setPanel] = React.useState<{ mode: "new" } | { mode: "edit"; course: Course } | null>(null);
  const searchRef = React.useRef<HTMLInputElement>(null);
  const courses = useQuery({ queryKey: qk.courses(showArchived), queryFn: () => api.courses.list(showArchived) });

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (matchesShortcut(e, "mod+f")) {
        e.preventDefault();
        searchRef.current?.focus();
      }
      if (matchesShortcut(e, "mod+n")) {
        e.preventDefault();
        setPanel({ mode: "new" });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const pin = useMutation({
    mutationFn: ({ id, pinned }: { id: string; pinned: boolean }) => api.courses.setPinned(id, pinned),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.coursesAll }),
  });
  const archive = useMutation({
    mutationFn: ({ id, archived }: { id: string; archived: boolean }) => api.courses.setArchived(id, archived),
    onSuccess: (c, v) => {
      qc.invalidateQueries({ queryKey: qk.coursesAll });
      toast.success(v.archived ? `Archived ${c.code}` : `Restored ${c.code}`, v.archived ? { label: "Undo", run: () => archive.mutate({ id: c.id, archived: false }) } : undefined);
    },
    onError: (e) => toast.error(isIpcError(e) ? e.message : "Could not update the course."),
  });

  const filtered = React.useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = (courses.data ?? []).filter((c) => !q || c.code.toLowerCase().includes(q) || c.title.toLowerCase().includes(q));
    return sortCourses(list, sort);
  }, [courses.data, query, sort]);

  const aside = panel ? (
    <Inspector title={panel.mode === "new" ? "New course" : `Edit ${panel.course.code}`} onClose={() => setPanel(null)}>
      <CourseForm
        compact
        course={panel.mode === "edit" ? panel.course : undefined}
        onDone={(c) => {
          setPanel(null);
          if (panel.mode === "new") navigate(`/courses/${c.id}`);
        }}
      />
    </Inspector>
  ) : null;

  const hasAny = (courses.data?.length ?? 0) > 0;

  return (
    <Page aside={aside}>
      <ToolbarSlot title="Courses" />
      {courses.isError ? (
        <ErrorState error={courses.error} onRetry={() => courses.refetch()} />
      ) : courses.isLoading ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(264px,1fr))] gap-4 pt-12">
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-[212px] rounded-lg" />
          ))}
        </div>
      ) : !hasAny && !showArchived ? (
        <EmptyState
          icon={Library}
          title="No courses yet"
          action={
            <>
              <Button variant="primary" icon={<Plus />} onClick={() => setPanel({ mode: "new" })}>
                New course
              </Button>
              <TryExampleCourse />
            </>
          }
        >
          Add a course to collect its materials, practice questions and deadlines in one place.
        </EmptyState>
      ) : (
        <>
          <div className="mb-6 flex flex-wrap items-center gap-3">
            <SearchInput value={query} onChange={setQuery} placeholder="Search courses" className="w-60" inputRef={searchRef} />
            <label className="flex items-center gap-2 text-callout text-fg-secondary">
              Sort
              <Select inputSize="sm" value={sort} onChange={(e) => setSort(e.target.value as Sort)} className="w-40">
                <option value="recent">Recently opened</option>
                <option value="deadline">Next deadline</option>
                <option value="code">Code</option>
                <option value="title">Title</option>
              </Select>
            </label>
            <Checkbox checked={showArchived} onChange={setShowArchived} label="Show archived" />
            <Button variant="primary" icon={<Plus />} onClick={() => setPanel({ mode: "new" })} className="ml-auto">
              New course
            </Button>
          </div>
          {filtered.length === 0 ? (
            <p className="py-12 text-center text-body text-fg-secondary">No courses match “{query}”.</p>
          ) : (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(264px,1fr))] gap-4">
              {filtered.map((c) => (
                <CourseCard
                  key={c.id}
                  course={c}
                  now={now}
                  onPin={(pinned) => pin.mutate({ id: c.id, pinned })}
                  onArchive={(archived) => archive.mutate({ id: c.id, archived })}
                  onEdit={async () => setPanel({ mode: "edit", course: await api.courses.get(c.id) })}
                />
              ))}
              {!query && <NewCourseCard onClick={() => setPanel({ mode: "new" })} />}
            </div>
          )}
        </>
      )}
    </Page>
  );
}
