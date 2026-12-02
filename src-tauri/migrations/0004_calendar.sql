-- StudySpace schema v3 (Phase 4): Google Calendar read-only sync bookkeeping.
-- Events stay in `calendar_event` (v1). Full syncs are staged in memory and applied
-- in one transaction, so no staging table is needed (see docs/CALENDAR_SYNC.md).

-- Primary flag from calendarList (used for the default selection) and remote removal.
ALTER TABLE calendar ADD COLUMN is_primary INTEGER NOT NULL DEFAULT 0;
ALTER TABLE calendar ADD COLUMN removed_at INTEGER;

-- When the last successful *full* sync ran; the bounded full-sync window is rolled
-- forward by a periodic full resync.
ALTER TABLE sync_state ADD COLUMN last_full_sync_at INTEGER;

CREATE INDEX ix_calendar_event_series ON calendar_event(account_id, calendar_id, recurring_event_id);
CREATE INDEX ix_calendar_account ON calendar(account_id, selected);
