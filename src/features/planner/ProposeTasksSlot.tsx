import type { Assignment } from "@/lib/ipc/planner";

/**
 * Slot for the AI "Propose tasks" action (spec §4: AI proposes an editable task
 * breakdown that the user approves). Provided by the AI phases; renders nothing
 * until a provider-backed implementation exists — never a fake button.
 */
export function ProposeTasksSlot(_: { assignment: Assignment }) {
  return null;
}
