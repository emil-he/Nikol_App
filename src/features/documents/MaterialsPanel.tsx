import type { Chapter, Course } from "@/lib/ipc/types";
/** Course materials (Phase 5). Renders nothing until document import exists. */
export function MaterialsPanel(_: { course: Course; chapterId: string | null; chapters: Chapter[] }) {
  return null;
}
