import * as React from "react";
import { useNavigate } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { documentDir, join } from "@tauri-apps/api/path";
import { ArchiveRestore, Copy, DatabaseBackup, FolderOpen, KeyRound, Table2, TriangleAlert } from "lucide-react";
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

function fileName(p: string): string {
  return p.split(/[\\/]/).pop() ?? p;
}
function dirName(p: string): string {
  const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  return i > 0 ? p.slice(0, i) : p;
}
const isMacPlatform = () => document.documentElement.dataset.platform === "macos";
const revealLabel = () => (isMacPlatform() ? "Show in Finder" : "Show in Explorer");
function reveal(path: string) {
  revealItemInDir(path).catch((e) => toast.error(errMsg(e)));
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
  const losses = COUNT_ROWS.filter((r) => r.key !== "files" && inspection.current[r.key] > inspection.counts[r.key]).map((r) => ({
    ...r,
    lost: inspection.current[r.key] - inspection.counts[r.key],
  }));
  return (
    // After a restore, any way of closing reloads, so the app never shows stale data.
    <Dialog open onOpenChange={(o) => !o && !restore.isPending && cancel()}>
      {done ? (
        <DialogContent
          title="Restore complete"
          description="Reload to open the restored data."
          footer={
            <Button variant="primary" onClick={() => onClose(true)} autoFocus>
              Reload StudySpace
            </Button>
          }
        >
          <div className="flex items-center justify-between gap-3 rounded-md bg-inset px-3 py-2 text-callout text-fg-secondary">
            Your previous data was saved first.
            <Button size="sm" variant="ghost" icon={<FolderOpen />} onClick={() => reveal(done)}>
              {revealLabel()}
            </Button>
          </div>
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
              {COUNT_ROWS.map((r) => {
                const lost = r.key === "files" ? 0 : inspection.current[r.key] - inspection.counts[r.key];
                return (
                  <tr key={r.key} className="h-8 border-t border-line-subtle">
                    <td className="text-fg">{r.label}</td>
                    <td className="text-right tabular-nums text-fg">{inspection.counts[r.key]}</td>
                    <td className="text-right tabular-nums text-fg-secondary">
                      {r.key === "files" ? (
                        <span className="text-fg-tertiary">not counted</span>
                      ) : (
                        <>
                          {inspection.current[r.key]}
                          {lost > 0 && (
                            <span className="ml-2 inline-flex items-center gap-1 text-warning-fg">
                              <TriangleAlert className="size-3" aria-hidden />−{lost}
                            </span>
                          )}
                        </>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {losses.length > 0 && (
            <p className="mt-3 text-callout text-warning-fg">
              You'll lose {losses.map((l) => `${l.lost} ${l.label.toLowerCase()}`).join(", ")} added since this backup.
            </p>
          )}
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
      // Default to the folder of the last backup, else Documents — never the app's data folder.
      const last = status.data?.lastBackupPath;
      const folder = last ? dirName(last) : await documentDir().catch(() => null);
      const name = `StudySpace backup ${localDateKey(Date.now())}.studyspace-backup.zip`;
      const path = await saveDialog({
        defaultPath: folder ? await join(folder, name) : name,
        filters: [{ name: "StudySpace backup", extensions: ["zip"] }],
      });
      if (!path) return null;
      return backupApi.exportTo(path);
    },
    onSuccess: (s) => {
      if (!s) return;
      qc.invalidateQueries({ queryKey: backupKeys.status });
      toast.success(
        `Backup saved · ${formatBytes(s.totalBytes)}${s.fileCount > 0 ? ` incl. ${s.fileCount} course file${s.fileCount === 1 ? "" : "s"}` : ""}`,
      );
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
            <code className="min-w-0 flex-1 break-all rounded-sm bg-inset px-2 py-1 font-mono text-caption font-normal text-fg">{boot.dataDir}</code>
            <Button size="sm" variant="ghost" icon={<FolderOpen />} onClick={() => reveal(boot.dataDir)}>
              {revealLabel()}
            </Button>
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
            {last ? (
              <p className="mt-1 flex flex-wrap items-center gap-x-2 text-caption font-normal text-fg-tertiary">
                <span>
                  Last backup {relativeTime(last, now)} · {formatDateTime(last)}
                  {status.data?.lastBackupPath && <> · {fileName(status.data.lastBackupPath)}</>}
                </span>
                {status.data?.lastBackupPath && (
                  <Button size="sm" variant="link" onClick={() => reveal(status.data!.lastBackupPath!)}>
                    {revealLabel()}
                  </Button>
                )}
              </p>
            ) : (
              <p className="mt-1 text-caption font-normal text-fg-tertiary">No backup made yet. Save it somewhere other than this computer's StudySpace folder, e.g. an external drive.</p>
            )}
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
