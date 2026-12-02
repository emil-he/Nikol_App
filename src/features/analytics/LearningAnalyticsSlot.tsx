import { LearningSection } from "./LearningSection";

/** Learning analytics on the global Analytics page (all active courses; the example course is excluded). */
export function LearningAnalyticsSlot() {
  return <LearningSection courseId={null} />;
}
