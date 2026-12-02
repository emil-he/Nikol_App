import { call } from "./client";

/** Mirrors `src-tauri/src/services/backup.rs`. */
export interface BackupStatus {
  lastBackupAt: number | null;
  lastBackupPath: string | null;
  dataDir: string;
}
export interface BackupSummary {
  path: string;
  createdAt: number;
  schemaVersion: number;
  fileCount: number;
  totalBytes: number;
}
export interface BackupCounts {
  courses: number;
  documents: number;
  sessions: number;
  attempts: number;
  cheatEntries: number;
  files: number;
}
export interface RestoreInspection {
  token: string;
  createdAt: number;
  appVersion: string;
  schemaVersion: number;
  needsMigration: boolean;
  totalBytes: number;
  counts: BackupCounts;
  current: BackupCounts;
}
export interface RestoreResult {
  preRestoreBackup: string;
}

export const backupApi = {
  status: () => call<BackupStatus>("backup_status"),
  /** `grant` comes from `filesApi.pickSave("backup", …)`. */
  exportTo: (grant: string) => call<BackupSummary>("backup_export", { grant }),
  /** `grant` comes from `filesApi.pickOpen("backup")`. */
  inspect: (grant: string) => call<RestoreInspection>("backup_inspect", { grant }),
  discard: (token: string) => call<void>("backup_discard", { token }),
  restore: (token: string) => call<RestoreResult>("backup_restore", { token }),
};

export const backupKeys = { status: ["backup", "status"] as const };

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}
