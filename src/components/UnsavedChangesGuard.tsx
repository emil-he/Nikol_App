import * as React from "react";
import { UNSAFE_DataRouterContext, useBlocker } from "react-router-dom";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent } from "@/components/ui/overlay";

export interface UnsavedChangesGuardProps {
  when: boolean;
  /** What is unsaved, used in the message, e.g. "“WACC components”" or "this entry". */
  what?: string;
  /** Saves the work; reject/throw to stay on the page (e.g. a duplicate needs a decision). */
  onSave?: () => Promise<void>;
  /** Whether saving is currently possible. */
  canSave?: boolean;
  /** Shown when saving isn't possible, e.g. "it needs a body". */
  cannotSaveReason?: string;
}

/**
 * Asks before navigating to another page while `when` is true (unsaved edits),
 * with Keep editing · Discard changes · Save and leave (desktop convention).
 * Only active inside the app's data router; renders nothing elsewhere (tests,
 * non-routed previews), so it is safe to mount anywhere.
 */
export function UnsavedChangesGuard(props: UnsavedChangesGuardProps) {
  const dataRouter = React.useContext(UNSAFE_DataRouterContext);
  if (!dataRouter) return null;
  return <BlockerDialog {...props} />;
}

function BlockerDialog({ when, what = "your changes", onSave, canSave = false, cannotSaveReason }: UnsavedChangesGuardProps) {
  const blocker = useBlocker(({ currentLocation, nextLocation }) => when && (currentLocation.pathname !== nextLocation.pathname || currentLocation.search !== nextLocation.search));
  const [saving, setSaving] = React.useState(false);
  const open = blocker.state === "blocked";
  const reset = () => blocker.state === "blocked" && blocker.reset();
  const saveAndLeave = async () => {
    if (!onSave) return;
    setSaving(true);
    try {
      await onSave();
      if (blocker.state === "blocked") blocker.proceed();
    } catch {
      reset();
    } finally {
      setSaving(false);
    }
  };
  const showSave = !!onSave && canSave;
  return (
    <Dialog open={open} onOpenChange={(o) => !o && reset()}>
      <DialogContent
        title="Discard unsaved changes?"
        description={
          <>
            {what} {what === "your changes" ? "aren't" : "hasn't been"} saved.
            {onSave && !canSave && cannotSaveReason ? ` It can't be saved yet — ${cannotSaveReason}.` : ""}
          </>
        }
        footer={
          <>
            <Button variant="secondary" autoFocus onClick={reset} disabled={saving}>
              Keep editing
            </Button>
            <Button variant={showSave ? "destructive-ghost" : "destructive"} onClick={() => blocker.state === "blocked" && blocker.proceed()} disabled={saving}>
              Discard changes
            </Button>
            {showSave && (
              <Button variant="primary" onClick={saveAndLeave} loading={saving}>
                Save and leave
              </Button>
            )}
          </>
        }
      />
    </Dialog>
  );
}
