# ADR-0012: Backup format and restore swap strategy

- **Status:** Accepted (Phase 7, 2026-12-02)
- **Context:** Spec §14/§17 require a full backup (database + managed files) without secrets, and a restore that validates in staging, backs up the current workspace, replaces atomically and never overwrites without confirmation (T24, T28). The app holds one long-lived SQLite connection (`Db`, ADR-0003) shared by background loops (timer checkpoints, calendar polling), so closing and reopening the database file under them is fragile, and renaming a live SQLite file on Windows fails while it is open.

## Decision

1. **Format:** a zip (`zip` crate, approved) with `db.sqlite3`, `files/**` and `manifest.json` (format/version, app + schema version, creation time, size + SHA-256 per file). The database is a SQLite backup-API snapshot; credential references are scrubbed and the snapshot is `VACUUM`ed before zipping.
2. **Two-step restore:** `backup_inspect` extracts into `restore-staging/<token>` with strict entry validation and full hash/integrity/schema checks and returns counts; `backup_restore(token)` performs the change. The token is the user's explicit confirmation.
3. **Database swap without closing the connection:** `Db::replace_from(path)` runs SQLite's online-backup API *into* the live connection (`Connection::restore`) while holding the connection mutex. SQLite writes the destination inside a single write transaction that commits only on completion, so a failure leaves the previous contents, and no other command can observe a partial state. Connection pragmas are re-applied and the schema version is checked afterwards.
4. **Files swap:** rename `files/` → `files.old-<token>` and staged `files/` → `files/` (same volume). Failures after the DB swap roll the DB back from the pre-restore copy and the folder back by rename.
5. **Pre-restore copy:** always written to `backups/pre-restore-<ts>-<token>/` before anything changes, and kept.
6. Restore is refused while a timer session is active (the running session would silently disappear); the window reloads after success.

## Consequences

- No app restart is required; background tasks keep their `Arc<Db>` and simply read restored data.
- Restore temporarily needs ~2× the workspace size on disk (staging + pre-restore copy).
- The swap is atomic per step but not across DB+files as one unit; the rollback path covers the gap and is tested by injected failures (T28).
- Keychain items from the previous install are left untouched; the restored DB says "not connected", so they are unused until the user reconnects (which overwrites them).
