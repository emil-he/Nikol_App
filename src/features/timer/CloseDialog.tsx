import * as React from "react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/field";
import { Dialog, DialogContent } from "@/components/ui/overlay";
import { toast } from "@/components/ui/toast";
import { timerApi } from "@/lib/ipc/timer";
import { isMac } from "@/lib/platform";
import { errorText } from "./useTimer";

/** Cmd-Q / "Quit StudySpace" while a timer is active (macOS pattern; also used from the tray). */
export function QuitWhileRunningDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (v: boolean) => void }) {
  const [busy, setBusy] = React.useState(false);
  const quit = async (pauseFirst: boolean) => {
    setBusy(true);
    try {
      await timerApi.quit(pauseFirst);
    } catch (e) {
      toast.error(errorText(e));
      setBusy(false);
    }
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        title="Quit StudySpace?"
        description="The timer is running. If you quit, you'll be asked about the time StudySpace wasn't running when you reopen it."
        footer={
          <>
            <Button variant="secondary" autoFocus disabled={busy} onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button variant="secondary" disabled={busy} onClick={() => quit(true)}>
              Pause & Quit
            </Button>
            <Button variant="primary" disabled={busy} onClick={() => quit(false)}>
              Quit
            </Button>
          </>
        }
      />
    </Dialog>
  );
}

/** Windows: asked once when the window is closed while a timer is active (closeToTray = null). */
export function CloseWhileRunningDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (v: boolean) => void }) {
  const [remember, setRemember] = React.useState(true);
  const [busy, setBusy] = React.useState(false);
  const where = isMac() ? "menu bar" : "system tray";
  const choose = async (choice: "tray" | "quit") => {
    setBusy(true);
    try {
      await timerApi.closeChoice(choice, remember);
      onOpenChange(false);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        title="A study session is still running"
        description={`Keep StudySpace running in the ${where} so the timer keeps counting, or quit. If you quit, the session is saved and you'll be asked about the time StudySpace wasn't running when you reopen it.`}
        footer={
          <>
            <Button variant="secondary" disabled={busy} onClick={() => choose("quit")}>
              Quit StudySpace
            </Button>
            <Button variant="primary" autoFocus disabled={busy} onClick={() => choose("tray")}>
              Keep running in the {where}
            </Button>
          </>
        }
      >
        <Checkbox checked={remember} onChange={setRemember} label="Remember my choice" description="You can change this in Settings › Timer." />
      </DialogContent>
    </Dialog>
  );
}
