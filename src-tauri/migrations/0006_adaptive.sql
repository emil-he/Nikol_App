-- StudySpace schema v6 (Phase 8): revision workload → planner review tasks.
--
-- Open revision items are grouped into system-managed `study_task` rows
-- (task_type 'review', origin 'revision') per course and local due day.
-- This table records which revision item (at which due time) a review task
-- covers, so a completed review task keeps "covering" that occurrence and the
-- item is only re-tasked after its due time changes (e.g. after a retest).

CREATE TABLE revision_task_item (
  task_id          TEXT    NOT NULL REFERENCES study_task(id),
  revision_item_id TEXT    NOT NULL REFERENCES revision_item(id),
  item_due_at      INTEGER,            -- revision_item.due_at when it was assigned (NULL = undated flag)
  bucket           TEXT    NOT NULL,   -- 'YYYY-MM-DD' local due day, or 'undated'
  created_at       INTEGER NOT NULL,
  PRIMARY KEY (task_id, revision_item_id)
);
CREATE INDEX ix_revision_task_item_item ON revision_task_item(revision_item_id);
CREATE INDEX ix_revision_task_item_bucket ON revision_task_item(bucket);
