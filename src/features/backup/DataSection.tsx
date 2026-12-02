import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { ArchiveRestore, Copy, DatabaseBackup, KeyRound, Table2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardHeader } from "@/components/ui/misc";
import { Dialog, DialogContent } from "@/components/ui/overlay";
import { Banner, InlineNote } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { useApp, useTimezone } from "@/app/appStore";
import { isIpcError } from "@/lib/ipc/client";
import { backupApi, backupKeys, formatBytes, type BackupCounts, type RestoreInspection } from "@/lib/ipc/backup";
import { formatDateTime, localDateKey, relativeTime } from "@/lib/format";
import { useNow } from "@/lib/useNow";

function errMsg(e: unknown) {
  return isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

const COUNT_ROWS: { key: keyof BackupCounts; label: string }[] = [
  { key: "courses", label: "Courses" },
  { key: "documents", label: "Documents" },
  { key: "files", label: "Stored files" },
  { key: "sessions", label: "Study sessions" },
  { key: "attempts", label: "Practice attempts" },
  { key: "cheatEntries", label: "Cheat-sheet entries" },
];

function RestoreDialog({ inspection, onClose }: { inspection: RestoreInspection; onClose: (restored: boolean) => void }) {
  const tz = useTimezone();
  const [done, setDone] = React.useState<string | null>(null);
  const restore = useMutation({
    mutationFn: () => backupApi.restore(inspection.token),
    onSuccess: (r) => setDone(r.preRestoreBackup),
    onError: (e) => toast.error(errMsg(e)),
  });
  const cancel = () => {
    if (!done) backupApi.discard(inspection.token).catch(() => {});
    onClose(!!done);
  };
  return (
    <Dialog open onOpenChange={(o) => !o && !restore.isPending && cancel()}>
      {done ? (
        <DialogContent
          title="Backup restored"
          description="StudySpace now shows the restored data. Your previous data was saved first."
          footer={
            <Button variant="primary" onClick={() => onClose(true)}>
              Reload StudySpace
            </Button>
          }
        >
          <p className="text-callout text-fg-secondary">
            Previous data: <code className="break-all font-mono text-caption text-fg">{done}</code>
          </p>
          <InlineNote tone="info" className="mt-3">
            Reconnect ChatGPT and Google Calendar in Settings › Connections — backups never contain sign-ins.
          </InlineNote>
        </DialogContent>
      ) : (
        <DialogContent
          size="lg"
          title="Replace your current data with this backup?"
          description={`Backup from ${formatDateTime(inspection.createdAt, tz)} · StudySpace ${inspection.appVersion} · ${formatBytes(inspection.totalBytes)}`}
          onOpenAutoFocus={(e) => e.preventDefault()}
          footer={
            <>
              <Button variant="secondary" onClick={cancel} disabled={restore.isPending} autoFocus>
                Cancel
              </Button>
              <Button variant="destructive" loading={restore.isPending} onClick={() => restore.mutate()}>
                Replace current data with this backup
              </Button>
            </>
          }
        >
          <table className="w-full text-callout">
            <caption className="sr-only">What the backup contains compared with your current data</caption>
            <thead>
              <tr className="text-left text-caption text-fg-tertiary">
                <th className="pb-1 font-medium">Contents</th>
                <th className="pb-1 text-right font-medium">In backup</th>
                <th className="pb-1 text-right font-medium">Now</th>
              </tr>
            </thead>
            <tbody>
              {COUNT_ROWS.map((r) => (
                <tr key={r.key} className="h-8 border-t border-line-subtle">
                  <td className="text-fg">{r.label}</td>
                  <td className="text-right tabular-nums text-fg">{inspection.counts[r.key]}</td>
                  <td className="text-right tabular-nums text-fg-secondary">{r.key === "files" ? "—" : inspection.current[r.key]}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <Banner tone="warning" className="mt-4" title="Everything currently in StudySpace will be replaced">
            A copy of your current data is saved to the backups folder first, so this can be undone by restoring that copy.
            {inspection.needsMigration && " The backup was made with an older version and will be upgraded."}
          </Banner>
        </DialogContent>
      )}
    </Dialog>
  );
}

/** Settings › Data & backup (spec §14, §17). */
export function DataSection() {
  const boot = useApp((s) => s.boot)!;
  const navigate = useNavigate();
  const qc = useQueryClient();
  const now = useNow(60_000);
  const status = useQuery({ queryKey: backupKeys.status, queryFn: backupApi.status });
  const [inspection, setInspection] = React.useState<RestoreInspection | null>(null);

  const backup = useMutation({
    mutationFn: async () => {
      const path = await saveDialog({
        defaultPath: `StudySpace backup ${localDateKey(Date.now())}.studyspace-backup.zip`,
        filters: [{ name: "StudySpace backup", extensions: ["zip"] }],
      });
      if (!path) return null;
      return backupApi.exportTo(path);
    },
    onSuccess: (s) => {
      if (!s) return;
      qc.invalidateQueries({ queryKey: backupKeys.status });
      toast.success(`Backup saved · ${s.fileCount} file${s.fileCount === 1 ? "" : "s"}, ${formatBytes(s.totalBytes)}`);
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  const inspect = useMutation({
    mutationFn: async () => {
      const path = await openDialog({ multiple: false, directory: false, filters: [{ name: "StudySpace backup", extensions: ["zip"] }] });
      if (!path || Array.isArray(path)) return null;
      return backupApi.inspect(path);
    },
    onSuccess: (i) => i && setInspection(i),
    onError: (e) => toast.error(errMsg(e)),
  });

  const last = status.data?.lastBackupAt ?? null;

  return (
    <Card>
      <CardHeader title="Data & backup" />
      <div className="flex flex-col gap-5 p-5">
        <div>
          <p className="text-body font-medium text-fg">Where your data lives</p>
          <div className="mt-1 flex items-center gap-2">
            <code className="min-w-0 flex-1 break-all rounded-sm bg-inset px-2 py-1 font-mono text-caption text-fg">{boot.dataDir}</code>
            <Button
              size="sm"
              variant="ghost"
              icon={<Copy />}
              onClick={() => navigator.clipboard?.writeText(boot.dataDir).then(() => toast.info("Path copied"))}
            >
              Copy
            </Button>
          </div>
          <p className="mt-1 text-caption font-normal text-fg-tertiary">
            Everything stays on this computer. The database isn't encrypted by StudySpace — keep FileVault (macOS) or BitLocker (Windows) turned on.
          </p>
        </div>

        <div className="flex items-start justify-between gap-6 border-t border-line-subtle pt-5">
          <div>
            <p className="text-body font-medium text-fg">Back up</p>
            <p className="text-callout text-fg-secondary">One file with your courses, materials, practice history, cheat sheets and study time.</p>
            <p className="mt-1 text-caption font-normal text-fg-tertiary">
              {last ? `Last backup ${relativeTime(last, now)} · ${formatDateTime(last)}` : "No backup made yet."}
            </p>
          </div>
          <Button variant="secondary" icon={<DatabaseBackup />} loading={backup.isPending} onClick={() => backup.mutate()}>
            Back up now
          </Button>
        </div>

        <div className="flex items-start justify-between gap-6 border-t border-line-subtle pt-5">
          <div>
            <p className="text-body font-medium text-fg">Restore</p>
            <p className="text-callout text-fg-secondary">Replace everything here with a backup. You'll see what it contains before anything changes.</p>
          </div>
          <Button variant="secondary" icon={<ArchiveRestore />} loading={inspect.isPending} onClick={() => inspect.mutate()}>
            Restore from backup…
          </Button>
        </div>

        <div className="flex items-start justify-between gap-6 border-t border-line-subtle pt-5">
          <div>
            <p className="text-body font-medium text-fg">Export study time</p>
            <p className="text-callout text-fg-secondary">Time logs export as CSV from the Timer page, for any date range.</p>
          </div>
          <Button variant="ghost" icon={<Table2 />} onClick={() => navigate("/timer")}>
            Open Timer
          </Button>
        </div>

        <p className="flex items-start gap-2 rounded-md bg-inset px-3 py-2 text-caption font-normal text-fg-secondary">
          <KeyRound className="mt-0.5 size-3.5 shrink-0 text-fg-tertiary" aria-hidden />
          Backups never include passwords or sign-in tokens. After restoring, reconnect ChatGPT and Google Calendar.
        </p>
      </div>
      {inspection && (
        <RestoreDialog
          inspection={inspection}
          onClose={(restored) => {
            setInspection(null);
            if (restored) window.location.reload();
          }}
        />
      )}
    </Card>
  );
}
