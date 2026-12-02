import { QueryClient } from "@tanstack/react-query";
import { isIpcError } from "./ipc/client";

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 15_000,
      refetchOnWindowFocus: true,
      retry: (count, err) => count < 2 && isIpcError(err) && err.retryable,
    },
    mutations: { retry: false },
  },
});

/** Central query keys so invalidation stays consistent across features. */
export const qk = {
  settings: ["settings"] as const,
  courses: (includeArchived: boolean) => ["courses", { includeArchived }] as const,
  coursesAll: ["courses"] as const,
  course: (id: string) => ["course", id] as const,
  chapters: (courseId: string) => ["chapters", courseId] as const,
  topics: (courseId: string) => ["topics", courseId] as const,
  semesters: ["semesters"] as const,
};
