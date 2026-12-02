-- StudySpace schema v3 (Phase 3: assessments, assignments, planner).

-- Assignment milestones (spec §4).
CREATE TABLE assignment_milestone (
  id            TEXT PRIMARY KEY,
  assignment_id TEXT    NOT NULL REFERENCES assignment(id),
  title         TEXT    NOT NULL CHECK (length(trim(title)) > 0),
  due_at        INTEGER,
  done_at       INTEGER,
  sort_order    INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
);
CREATE INDEX ix_milestone_assignment ON assignment_milestone(assignment_id, sort_order);

CREATE INDEX ix_task_assessment ON study_task(assessment_id);
CREATE INDEX ix_task_assignment ON study_task(assignment_id);
CREATE INDEX ix_plan_status ON plan_version(status, generated_at);
