import type { Course } from "@/lib/ipc/types";
/** "Suggest topics from materials" action (Phase 5). Renders nothing until AI exists. */
export function InventoryProposer(_: { course: Course; chapterId: string | null; onProposed: () => void }) {
  return null;
}
