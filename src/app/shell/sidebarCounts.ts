import { useQuery } from "@tanstack/react-query";
import { call } from "@/lib/ipc/client";

export interface SidebarCounts {
  revision?: number;
  assignments?: number;
}

/**
 * Real counts only (hidden at 0): open revision items due now, and assignments
 * due within 7 days. Backed by `sidebar_counts` (services::dashboard).
 */
export function useSidebarCounts(): SidebarCounts {
  const { data } = useQuery({
    queryKey: ["sidebar-counts"],
    queryFn: () => call<{ revisionDue: number; assignmentsDueSoon: number }>("sidebar_counts"),
    refetchInterval: 60_000,
    retry: false,
  });
  return { revision: data?.revisionDue || undefined, assignments: data?.assignmentsDueSoon || undefined };
}
