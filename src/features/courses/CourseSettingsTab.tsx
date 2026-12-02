import { RemoveExampleCourse } from "./ExampleCourse";
import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, ArchiveRestore, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Input } from "@/components/ui/field";
import { Card, CardHeader } from "@/components/ui/misc";
import { Dialog, DialogClose, DialogContent } from "@/components/ui/overlay";
import { toast } from "@/components/ui/toast";
import { api } from "@/lib/ipc/api";
import { isIpcError } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import type { Course } from "@/lib/ipc/types";
import { CourseForm } from "./CourseForm";
import { AssessmentsSection } from "@/features/planner/AssessmentsSection";

export function CourseSettingsTab({ course }: { course: Course }) {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const [deleteOpen, setDeleteOpen] = React.useState(false);
  const archive = useMutation({
    mutationFn: (archived: boolean) => api.courses.setArchived(course.id, archived),
    onSuccess: (c) => {
      qc.setQueryData(qk.course(c.id), c);
      qc.invalidateQueries({ queryKey: qk.coursesAll });
      toast.success(c.archivedAt ? `Archived ${c.code}` : `Restored ${c.code}`);
    },
    onError: (e) => toast.error(isIpcError(e) ? e.message : "Could not update the course."),
  });

  React.useEffect(() => {
    if (window.location.hash.endsWith("#assessments")) document.getElementById("assessments")?.scrollIntoView();
  }, []);

  return (
    <div className="flex max-w-[760px] flex-col gap-6">
      <Card>
        <CardHeader title="Course details" />
        <div className="p-5">
          <CourseForm course={course} />
        </div>
      </Card>
      <div id="assessments">
        <AssessmentsSection course={course} />
      </div>
      {course.isExample && <RemoveExampleCourse />}
      <Card hidden={course.isExample}>
        <CardHeader title="Archive or delete" />
        <div className="flex flex-col gap-4 p-5">
          <div className="flex items-start justify-between gap-6">
            <div>
              <p className="text-body font-medium text-fg">{course.archivedAt ? "Restore course" : "Archive course"}</p>
              <p className="text-callout text-fg-secondary">
                Archiving keeps every grade, study hour, document and cheat sheet, and removes the course from planning and default views. You can restore it at any time.
              </p>
            </div>
            <Button
              variant="secondary"
              icon={course.archivedAt ? <ArchiveRestore /> : <Archive />}
              loading={archive.isPending}
              onClick={() => archive.mutate(!course.archivedAt)}
            >
              {course.archivedAt ? "Restore" : "Archive"}
            </Button>
          </div>
          <div className="flex items-start justify-between gap-6 border-t border-line-subtle pt-4">
            <div>
              <p className="text-body font-medium text-fg">Delete permanently</p>
              <p className="text-callout text-fg-secondary">Removes the course and everything in it from this computer. This cannot be undone. Logged study time is kept as uncategorized.</p>
            </div>
            <Button variant="destructive-ghost" icon={<Trash2 />} onClick={() => setDeleteOpen(true)}>
              Delete…
            </Button>
          </div>
        </div>
      </Card>
      <DeleteCourseDialog
        course={course}
        open={deleteOpen}
        onOpenChange={setDeleteOpen}
        onDeleted={() => {
          qc.invalidateQueries({ queryKey: qk.coursesAll });
          navigate("/courses");
        }}
      />
    </div>
  );
}

function DeleteCourseDialog({ course, open, onOpenChange, onDeleted }: { course: Course; open: boolean; onOpenChange: (v: boolean) => void; onDeleted: () => void }) {
  const [confirm, setConfirm] = React.useState("");
  const preview = useQuery({ queryKey: ["delete-preview", course.id], queryFn: () => api.courses.deletePreview(course.id), enabled: open });
  const del = useMutation({
    mutationFn: () => api.courses.deletePermanently(course.id, confirm),
    onSuccess: () => {
      onOpenChange(false);
      toast.success(`Deleted ${course.code}`);
      onDeleted();
    },
    onError: (e) => toast.error(isIpcError(e) ? e.message : "Delete failed."),
  });
  React.useEffect(() => {
    if (!open) setConfirm("");
  }, [open]);
  const nonZero = (preview.data?.counts ?? []).filter(([, n]) => n > 0);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        title={`Delete “${course.code}” permanently?`}
        description="Consider archiving instead — it keeps your history and can be undone."
        onOpenAutoFocus={(e) => e.preventDefault()}
        footer={
          <>
            <DialogClose asChild>
              <Button variant="secondary" autoFocus>
                Cancel
              </Button>
            </DialogClose>
            <Button variant="destructive" disabled={confirm.trim() !== course.code} loading={del.isPending} onClick={() => del.mutate()}>
              Delete “{course.code}” permanently
            </Button>
          </>
        }
      >
        <div className="rounded-md bg-inset p-3 text-callout text-fg-secondary">
          {preview.isLoading ? (
            "Counting records…"
          ) : nonZero.length === 0 ? (
            "This course has no chapters, documents or practice history yet."
          ) : (
            <ul className="grid grid-cols-2 gap-x-4 gap-y-0.5">
              {nonZero.map(([label, n]) => (
                <li key={label}>
                  <span className="tabular-nums text-fg">{n}</span> {label}
                </li>
              ))}
            </ul>
          )}
          {(preview.data?.sessionsKeptUncategorized ?? 0) > 0 && (
            <p className="mt-2">{preview.data!.sessionsKeptUncategorized} study sessions will be kept as uncategorized time.</p>
          )}
        </div>
        <Field label={`Type ${course.code} to confirm`} htmlFor="confirm-code" className="mt-4">
          <Input id="confirm-code" value={confirm} onChange={(e) => setConfirm(e.target.value)} autoComplete="off" />
        </Field>
      </DialogContent>
    </Dialog>
  );
}
