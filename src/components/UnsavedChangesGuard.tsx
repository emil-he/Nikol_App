import * as React from "react";
import { UNSAFE_DataRouterContext, useBlocker } from "react-router-dom";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent } from "@/components/ui/overlay";

/**
 * Asks before navigating to another page while `when` is true (unsaved edits).
 * Only active inside the app's data router; renders nothing elsewhere (tests,
 * non-routed previews), so it is safe to mount anywhere.
 */
export function UnsavedChangesGuard({ when, what = "your changes" }: { when: boolean; what?: string }) {
  const dataRouter = React.useContext(UNSAFE_DataRouterContext);
  if (!dataRouter) return null;
  return <BlockerDialog when={when} what={what} />;
}

function BlockerDialog({ when, what }: { when: boolean; what: string }) {
  const blocker = useBlocker(({ currentLocation, nextLocation }) => when && (currentLocation.pathname !== nextLocation.pathname || currentLocation.search !== nextLocation.search));
  const open = blocker.state === "blocked";
  return (
    <Dialog open={open} onOpenChange={(o) => !o && blocker.state === "blocked" && blocker.reset()}>
      <DialogContent
        title="Discard unsaved changes?"
        description={`You're leaving this page with ${what} not saved.`}
        footer={
          <>
            <Button variant="secondary" autoFocus onClick={() => blocker.state === "blocked" && blocker.reset()}>
              Keep editing
            </Button>
            <Button variant="destructive" onClick={() => blocker.state === "blocked" && blocker.proceed()}>
              Discard changes
            </Button>
          </>
        }
      />
    </Dialog>
  );
}
