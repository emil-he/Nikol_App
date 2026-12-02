import { useQuery } from "@tanstack/react-query";
import { aiApi, aiKeys, type AiStatus } from "@/lib/ipc/ai";

/** Live ChatGPT connection status (cheap; reads local metadata only). */
export function useAiStatus() {
  return useQuery({ queryKey: aiKeys.status, queryFn: aiApi.status, refetchInterval: 60_000 });
}

/** One-line status used in the sidebar footer and popovers. */
export function describeAi(s: AiStatus | undefined): { label: string; tone: "ok" | "warn" | "off" } {
  if (!s) return { label: "…", tone: "off" };
  switch (s.status) {
    case "connected":
      return s.planUsageEnabled ? { label: "Connected", tone: "ok" } : { label: "Plan not enabled", tone: "warn" };
    case "needs_reauth":
      return { label: "Needs sign-in", tone: "warn" };
    case "usage_limited":
      return { label: "Usage limit reached", tone: "warn" };
    case "not_eligible":
      return { label: "Not eligible", tone: "warn" };
    case "error":
      return { label: "Error", tone: "warn" };
    default:
      return { label: "Not connected", tone: "off" };
  }
}
