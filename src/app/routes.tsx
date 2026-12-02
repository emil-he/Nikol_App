import { createHashRouter, Navigate } from "react-router-dom";
import { AppShell } from "./shell/AppShell";
import { Overview } from "@/features/dashboard/Overview";
import { CourseLibrary } from "@/features/courses/CourseLibrary";
import { CourseWorkspace } from "@/features/courses/CourseWorkspace";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { TimerPage } from "@/features/timer/TimerPage";
import { AnalyticsPage } from "@/features/analytics/AnalyticsPage";
import { PlannerPage } from "@/features/planner/PlannerPage";
import { AssignmentsPage } from "@/features/planner/AssignmentsPage";
import { RevisionView } from "@/features/revision/RevisionView";
import { PracticeScreen } from "@/features/practice/PracticeScreen";
import { useApp } from "./appStore";
import { CheatSheetsPage } from "@/features/cheatsheets/CheatSheetsPage";

function Landing() {
  const landing = useApp((s) => s.settings?.landingPage);
  return landing === "courses" ? <Navigate to="/courses" replace /> : <Overview />;
}

export const router = createHashRouter([
  {
    element: <AppShell />,
    children: [
      { path: "/", element: <Landing /> },
      { path: "/overview", element: <Overview /> },
      { path: "/courses", element: <CourseLibrary /> },
      { path: "/courses/:courseId", element: <CourseWorkspace /> },
      { path: "/courses/:courseId/:tab", element: <CourseWorkspace /> },
      { path: "/planner", element: <PlannerPage /> },
      { path: "/assignments", element: <AssignmentsPage /> },
      { path: "/timer", element: <TimerPage /> },
      { path: "/analytics", element: <AnalyticsPage /> },
      { path: "/revision", element: <RevisionView /> },
      { path: "/practice/:roundId", element: <PracticeScreen /> },
      { path: "/cheatsheets", element: <CheatSheetsPage /> },
      { path: "/settings", element: <SettingsPage /> },
      { path: "*", element: <Navigate to="/" replace /> },
    ],
  },
]);
