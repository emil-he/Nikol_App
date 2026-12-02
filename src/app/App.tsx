import * as React from "react";
import { RouterProvider } from "react-router-dom";
import { QueryClientProvider } from "@tanstack/react-query";
import { queryClient } from "@/lib/query";
import { api } from "@/lib/ipc/api";
import { TooltipProvider } from "@/components/ui/overlay";
import { Toaster } from "@/components/ui/toast";
import { ErrorState } from "@/components/ui/misc";
import { Onboarding } from "@/features/onboarding/Onboarding";
import { useApp } from "./appStore";
import { applyAppearance, watchSystemTheme } from "./theme";
import { router } from "./routes";
import { ExtractionWorker } from "@/features/documents/ExtractionWorker";
import { SourceViewerHost } from "@/features/documents/SourceViewerHost";

export function App() {
  const boot = useApp((s) => s.boot);
  const settings = useApp((s) => s.settings);
  const setBoot = useApp((s) => s.setBoot);
  const [error, setError] = React.useState<unknown>(null);

  const load = React.useCallback(() => {
    setError(null);
    api.core
      .bootstrap(Intl.DateTimeFormat().resolvedOptions().timeZone)
      .then((b) => {
        applyAppearance(b.settings, b.platform);
        setBoot(b);
      })
      .catch(setError);
  }, [setBoot]);

  React.useEffect(load, [load]);
  React.useEffect(() => {
    if (settings && boot) applyAppearance(settings, boot.platform);
  }, [settings, boot]);
  React.useEffect(() => {
    if (!boot) return;
    return watchSystemTheme(() => useApp.getState().settings, boot.platform);
  }, [boot]);

  if (error) return <ErrorState error={error} onRetry={load} />;
  if (!boot || !settings) return <div className="h-full bg-window" aria-busy="true" />;

  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider delayDuration={500}>
        {settings.onboardingCompleted ? <RouterProvider router={router} /> : <Onboarding />}
        {/* documents: background PDF extraction queue + global source viewer (Phase 5) */}
        <ExtractionWorker />
        <SourceViewerHost />
        <Toaster />
      </TooltipProvider>
    </QueryClientProvider>
  );
}
