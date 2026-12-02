-- StudySpace schema v1
-- Conventions (see docs/DATABASE_SCHEMA.md):
--   * IDs are TEXT UUIDv7 (time-ordered, stable across renames).
--   * Instants are INTEGER milliseconds since Unix epoch, UTC (`*_at`).
--   * Local calendar dates are TEXT 'YYYY-MM-DD'; local times are INTEGER minutes after midnight.
--   * Durations are INTEGER seconds (`*_s`).
--   * Historical records are never cascade-deleted; entities are archived (`archived_at`) or
--     tombstoned (`deleted_at`) and purged explicitly.
--   * Booleans are INTEGER 0/1.

CREATE TABLE app_meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- Profile / settings (single row)
-- ---------------------------------------------------------------------------
CREATE TABLE settings (
  id                       INTEGER PRIMARY KEY CHECK (id = 1),
  profile_name             TEXT,
  timezone                 TEXT    NOT NULL,
  theme                    TEXT    NOT NULL DEFAULT 'system' CHECK (theme IN ('system','light','dark')),
  week_start               INTEGER NOT NULL DEFAULT 1 CHECK (week_start BETWEEN 1 AND 7), -- ISO: 1 = Monday
  landing_page             TEXT    NOT NULL DEFAULT 'overview' CHECK (landing_page IN ('overview','courses')),
  onboarding_completed_at  INTEGER,
  preferences_json         TEXT    NOT NULL DEFAULT '{}',   -- validated by Rust `Preferences`
  updated_at               INTEGER NOT NULL
);

CREATE TABLE semester (
  id          TEXT PRIMARY KEY,
  label       TEXT NOT NULL CHECK (length(trim(label)) > 0),
  start_date  TEXT,
  end_date    TEXT,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  archived_at INTEGER,
  CHECK (start_date IS NULL OR end_date IS NULL OR end_date >= start_date)
);

-- ---------------------------------------------------------------------------
-- Courses, chapters, topics
-- ---------------------------------------------------------------------------
CREATE TABLE course (
  id                  TEXT PRIMARY KEY,
  semester_id         TEXT REFERENCES semester(id),
  code                TEXT    NOT NULL CHECK (length(trim(code)) > 0),
  title               TEXT    NOT NULL CHECK (length(trim(title)) > 0),
  professor           TEXT,
  color               TEXT    NOT NULL CHECK (color IN ('ink','sky','lagoon','pine','moss','ochre','clay','rose','plum','slate')),
  instructions        TEXT    NOT NULL DEFAULT '',
  target_grade        TEXT,
  study_hour_target_s INTEGER CHECK (study_hour_target_s IS NULL OR study_hour_target_s >= 0),
  exam_format         TEXT,
  source_policy       TEXT    NOT NULL DEFAULT 'strict' CHECK (source_policy IN ('strict','exam_only','general')),
  pinned              INTEGER NOT NULL DEFAULT 0,
  is_example          INTEGER NOT NULL DEFAULT 0,
  last_opened_at      INTEGER,
  created_at          INTEGER NOT NULL,
  updated_at          INTEGER NOT NULL,
  archived_at         INTEGER
);
CREATE INDEX ix_course_archived ON course(archived_at);

CREATE TABLE chapter (
  id            TEXT PRIMARY KEY,
  course_id     TEXT    NOT NULL REFERENCES course(id),
  name          TEXT    NOT NULL CHECK (length(trim(name)) > 0),
  sort_order    INTEGER NOT NULL,
  reading_state TEXT    NOT NULL DEFAULT 'unread' CHECK (reading_state IN ('unread','in_progress','read')),
  notes         TEXT    NOT NULL DEFAULT '',
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  archived_at   INTEGER
);
CREATE INDEX ix_chapter_course ON chapter(course_id, sort_order);

CREATE TABLE topic (
  id               TEXT PRIMARY KEY,
  course_id        TEXT    NOT NULL REFERENCES course(id),
  chapter_id       TEXT    REFERENCES chapter(id),
  title            TEXT    NOT NULL CHECK (length(trim(title)) > 0),
  concept_type     TEXT    NOT NULL DEFAULT 'other' CHECK (concept_type IN
                     ('definition','comparison','framework','list','case','formula','graph','procedure','exception','application','other')),
  scope            TEXT    NOT NULL DEFAULT 'in_scope' CHECK (scope IN ('in_scope','out_of_scope','unknown')),
  difficulty       INTEGER CHECK (difficulty IS NULL OR difficulty BETWEEN 1 AND 5),
  expected_minutes INTEGER CHECK (expected_minutes IS NULL OR expected_minutes >= 0),
  inventory_status TEXT    NOT NULL DEFAULT 'proposed' CHECK (inventory_status IN ('proposed','confirmed','rejected')),
  origin           TEXT    NOT NULL DEFAULT 'manual' CHECK (origin IN ('manual','ai','demo')),
  notes            TEXT    NOT NULL DEFAULT '',
  sort_order       INTEGER NOT NULL DEFAULT 0,
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL,
  archived_at      INTEGER
);
CREATE INDEX ix_topic_course ON topic(course_id, chapter_id, inventory_status);

-- ---------------------------------------------------------------------------
-- Assessments, assignments, tasks
-- ---------------------------------------------------------------------------
CREATE TABLE assessment (
  id                   TEXT PRIMARY KEY,
  course_id            TEXT    NOT NULL REFERENCES course(id),
  title                TEXT    NOT NULL CHECK (length(trim(title)) > 0),
  kind                 TEXT    NOT NULL DEFAULT 'exam' CHECK (kind IN ('exam','midterm','final','quiz','presentation','other')),
  due_at               INTEGER NOT NULL,           -- resolved instant (UTC ms)
  date_only            INTEGER NOT NULL DEFAULT 0,
  due_date             TEXT,                       -- local date when date_only = 1
  cutoff_minute        INTEGER,                    -- explicit local cutoff used to resolve date-only due dates
  timezone             TEXT    NOT NULL,
  weight               REAL    CHECK (weight IS NULL OR (weight >= 0 AND weight <= 100)),
  score                REAL    CHECK (score IS NULL OR score >= 0),
  max_score            REAL    CHECK (max_score IS NULL OR max_score > 0),
  format               TEXT,
  scope_all            INTEGER NOT NULL DEFAULT 1,
  final_review_minutes INTEGER NOT NULL DEFAULT 0 CHECK (final_review_minutes >= 0),
  status               TEXT    NOT NULL DEFAULT 'upcoming' CHECK (status IN ('upcoming','done','cancelled')),
  notes                TEXT    NOT NULL DEFAULT '',
  created_at           INTEGER NOT NULL,
  updated_at           INTEGER NOT NULL,
  archived_at          INTEGER,
  CHECK (date_only = 0 OR (due_date IS NOT NULL AND cutoff_minute IS NOT NULL))
);
CREATE INDEX ix_assessment_course_due ON assessment(course_id, due_at);

CREATE TABLE assessment_chapter (
  assessment_id TEXT NOT NULL REFERENCES assessment(id),
  chapter_id    TEXT NOT NULL REFERENCES chapter(id),
  PRIMARY KEY (assessment_id, chapter_id)
);

CREATE TABLE assessment_topic (
  assessment_id TEXT NOT NULL REFERENCES assessment(id),
  topic_id      TEXT NOT NULL REFERENCES topic(id),
  PRIMARY KEY (assessment_id, topic_id)
);

CREATE TABLE assignment (
  id            TEXT PRIMARY KEY,
  course_id     TEXT    NOT NULL REFERENCES course(id),
  title         TEXT    NOT NULL CHECK (length(trim(title)) > 0),
  instructions  TEXT    NOT NULL DEFAULT '',
  rubric        TEXT    NOT NULL DEFAULT '',
  due_at        INTEGER NOT NULL,
  date_only     INTEGER NOT NULL DEFAULT 0,
  due_date      TEXT,
  cutoff_minute INTEGER,
  timezone      TEXT    NOT NULL,
  weight        REAL    CHECK (weight IS NULL OR (weight >= 0 AND weight <= 100)),
  score         REAL,
  max_score     REAL,
  estimate_s    INTEGER CHECK (estimate_s IS NULL OR estimate_s >= 0),
  status        TEXT    NOT NULL DEFAULT 'backlog' CHECK (status IN
                  ('backlog','ready','scheduled','in_progress','partial','completed','skipped','cancelled')),
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  archived_at   INTEGER
);
CREATE INDEX ix_assignment_course_due ON assignment(course_id, due_at);

CREATE TABLE study_task (
  id                  TEXT PRIMARY KEY,
  course_id           TEXT    NOT NULL REFERENCES course(id),
  chapter_id          TEXT    REFERENCES chapter(id),
  topic_id            TEXT    REFERENCES topic(id),
  assignment_id       TEXT    REFERENCES assignment(id),
  assessment_id       TEXT    REFERENCES assessment(id),
  revision_item_id    TEXT,
  title               TEXT    NOT NULL CHECK (length(trim(title)) > 0),
  completion_criteria TEXT    NOT NULL DEFAULT '',
  task_type           TEXT    NOT NULL DEFAULT 'other' CHECK (task_type IN
                        ('reading','active_recall','review','practice','writing','research','mock','final_review','other')),
  estimate_s          INTEGER NOT NULL CHECK (estimate_s >= 0),
  remaining_s         INTEGER NOT NULL CHECK (remaining_s >= 0),
  earliest_start_at   INTEGER,
  deadline_at         INTEGER,
  importance          REAL    CHECK (importance IS NULL OR (importance >= 0 AND importance <= 1)),
  splittable          INTEGER NOT NULL DEFAULT 1,
  min_block_s         INTEGER CHECK (min_block_s IS NULL OR min_block_s > 0),
  status              TEXT    NOT NULL DEFAULT 'ready' CHECK (status IN
                        ('backlog','ready','scheduled','in_progress','partial','completed','skipped','cancelled')),
  origin              TEXT    NOT NULL DEFAULT 'manual' CHECK (origin IN ('manual','ai','revision','system')),
  sort_order          INTEGER NOT NULL DEFAULT 0,
  created_at          INTEGER NOT NULL,
  updated_at          INTEGER NOT NULL,
  completed_at        INTEGER,
  archived_at         INTEGER,
  CHECK (earliest_start_at IS NULL OR deadline_at IS NULL OR deadline_at > earliest_start_at)
);
CREATE INDEX ix_task_course_status ON study_task(course_id, status);
CREATE INDEX ix_task_deadline ON study_task(deadline_at);

CREATE TABLE task_dependency (
  task_id         TEXT NOT NULL REFERENCES study_task(id),
  prerequisite_id TEXT NOT NULL REFERENCES study_task(id),
  PRIMARY KEY (task_id, prerequisite_id),
  CHECK (task_id <> prerequisite_id)
);

-- ---------------------------------------------------------------------------
-- Documents and retrieval
-- ---------------------------------------------------------------------------
CREATE TABLE document (
  id                TEXT PRIMARY KEY,
  course_id         TEXT    NOT NULL REFERENCES course(id),
  display_name      TEXT    NOT NULL CHECK (length(trim(display_name)) > 0),
  category          TEXT    NOT NULL DEFAULT 'other' CHECK (category IN
                      ('exam_slides','lecture_slides','textbook','notes','rubric','past_exam','other')),
  examinable        INTEGER NOT NULL DEFAULT 1,
  retrieval_enabled INTEGER NOT NULL DEFAULT 1,
  active_version_id TEXT,
  created_at        INTEGER NOT NULL,
  updated_at        INTEGER NOT NULL,
  deleted_at        INTEGER
);
CREATE INDEX ix_document_course ON document(course_id);

CREATE TABLE document_chapter (
  document_id TEXT NOT NULL REFERENCES document(id),
  chapter_id  TEXT NOT NULL REFERENCES chapter(id),
  PRIMARY KEY (document_id, chapter_id)
);

CREATE TABLE document_version (
  id                TEXT PRIMARY KEY,
  document_id       TEXT    NOT NULL REFERENCES document(id),
  course_id         TEXT    NOT NULL REFERENCES course(id),
  version_no        INTEGER NOT NULL,
  content_hash      TEXT    NOT NULL,              -- sha256 hex of original bytes
  original_filename TEXT    NOT NULL,
  media_type        TEXT    NOT NULL,
  size_bytes        INTEGER NOT NULL CHECK (size_bytes >= 0),
  managed_path      TEXT,                          -- relative to app data dir; NULL after purge
  page_count        INTEGER,
  extraction_status TEXT    NOT NULL DEFAULT 'queued' CHECK (extraction_status IN
                      ('queued','extracting','indexing','ready','partial','failed','cancelled')),
  extraction_error  TEXT,
  scan_suspected    INTEGER NOT NULL DEFAULT 0,
  imported_at       INTEGER NOT NULL,
  extracted_at      INTEGER,
  purged_at         INTEGER,
  UNIQUE (document_id, version_no)
);
CREATE INDEX ix_docver_course_hash ON document_version(course_id, content_hash);

CREATE TABLE document_chunk (
  id            TEXT PRIMARY KEY,
  version_id    TEXT    NOT NULL REFERENCES document_version(id),
  course_id     TEXT    NOT NULL REFERENCES course(id),
  page_index    INTEGER NOT NULL CHECK (page_index >= 0),  -- 0-based physical page/slide
  display_label TEXT    NOT NULL,                          -- printed page label, e.g. "14" or "iv"
  ordinal       INTEGER NOT NULL,
  text          TEXT    NOT NULL,
  char_start    INTEGER NOT NULL,
  char_end      INTEGER NOT NULL,
  token_estimate INTEGER NOT NULL,
  quality       TEXT    NOT NULL DEFAULT 'ok' CHECK (quality IN ('ok','low_text','garbled')),
  CHECK (char_end >= char_start)
);
CREATE INDEX ix_chunk_version ON document_chunk(version_id, page_index, ordinal);

CREATE VIRTUAL TABLE chunk_fts USING fts5(
  text,
  chunk_id UNINDEXED,
  course_id UNINDEXED,
  version_id UNINDEXED,
  tokenize = 'porter unicode61 remove_diacritics 2'
);

CREATE TABLE topic_source (
  topic_id TEXT NOT NULL REFERENCES topic(id),
  chunk_id TEXT NOT NULL REFERENCES document_chunk(id),
  PRIMARY KEY (topic_id, chunk_id)
);

-- ---------------------------------------------------------------------------
-- Practice: rounds, questions, attempts, evaluations
-- ---------------------------------------------------------------------------
CREATE TABLE study_round (
  id                 TEXT PRIMARY KEY,
  course_id          TEXT    NOT NULL REFERENCES course(id),
  chapter_id         TEXT    REFERENCES chapter(id),
  round_type         TEXT    NOT NULL CHECK (round_type IN
                       ('definitions','comparisons','lists','cases','application','mock','review','mixed_weak','custom')),
  title              TEXT    NOT NULL,
  sequence_no        INTEGER NOT NULL DEFAULT 0,
  status             TEXT    NOT NULL DEFAULT 'not_started' CHECK (status IN ('not_started','in_progress','paused','complete')),
  config_json        TEXT    NOT NULL DEFAULT '{}',
  cursor_question_id TEXT,
  created_at         INTEGER NOT NULL,
  updated_at         INTEGER NOT NULL,
  completed_at       INTEGER,
  archived_at        INTEGER
);
CREATE INDEX ix_round_course ON study_round(course_id, chapter_id);

CREATE TABLE question (
  id                    TEXT PRIMARY KEY,
  course_id             TEXT    NOT NULL REFERENCES course(id),
  round_id              TEXT    REFERENCES study_round(id),
  ordinal               INTEGER NOT NULL DEFAULT 0,
  text                  TEXT    NOT NULL CHECK (length(trim(text)) > 0),
  normalized_text       TEXT    NOT NULL,
  qtype                 TEXT    NOT NULL CHECK (qtype IN ('written','mcq','case','calculation')),
  difficulty            INTEGER CHECK (difficulty IS NULL OR difficulty BETWEEN 1 AND 5),
  max_points            REAL    NOT NULL CHECK (max_points > 0),
  choices_json          TEXT,           -- [{id,text}] for mcq
  correct_choice_ids_json TEXT,         -- never sent to UI before submission
  rationale             TEXT    NOT NULL DEFAULT '',
  origin                TEXT    NOT NULL DEFAULT 'ai' CHECK (origin IN ('ai','manual','demo')),
  provider              TEXT,
  model                 TEXT,
  prompt_version        TEXT,
  generation_request_id TEXT,
  created_at            INTEGER NOT NULL,
  archived_at           INTEGER
);
CREATE UNIQUE INDEX ux_question_course_text ON question(course_id, normalized_text) WHERE archived_at IS NULL;
CREATE INDEX ix_question_round ON question(round_id, ordinal);

CREATE TABLE question_topic (
  question_id TEXT NOT NULL REFERENCES question(id),
  topic_id    TEXT NOT NULL REFERENCES topic(id),
  PRIMARY KEY (question_id, topic_id)
);

CREATE TABLE question_source (
  question_id         TEXT    NOT NULL REFERENCES question(id),
  chunk_id            TEXT    NOT NULL REFERENCES document_chunk(id),
  document_version_id TEXT    NOT NULL REFERENCES document_version(id),
  page_index          INTEGER NOT NULL,
  PRIMARY KEY (question_id, chunk_id)
);

CREATE TABLE rubric_item (
  id          TEXT PRIMARY KEY,
  question_id TEXT    NOT NULL REFERENCES question(id),
  ordinal     INTEGER NOT NULL,
  expected    TEXT    NOT NULL CHECK (length(trim(expected)) > 0),
  points      REAL    NOT NULL CHECK (points > 0),
  topic_id    TEXT    REFERENCES topic(id)
);
CREATE INDEX ix_rubric_question ON rubric_item(question_id, ordinal);

-- Per-question interaction cursor (draft, hint, reveal) so a round resumes exactly.
CREATE TABLE question_state (
  question_id     TEXT PRIMARY KEY REFERENCES question(id),
  state           TEXT    NOT NULL DEFAULT 'presenting' CHECK (state IN
                    ('not_started','presenting','draft_answer','submitted','evaluating','evaluated','follow_up','complete','skipped')),
  draft_answer    TEXT    NOT NULL DEFAULT '',
  draft_choice_ids_json TEXT,
  choice_order_json TEXT,
  hint_used       INTEGER NOT NULL DEFAULT 0,
  answer_revealed INTEGER NOT NULL DEFAULT 0,
  hint_text       TEXT,
  presented_at    INTEGER,
  updated_at      INTEGER NOT NULL
);

CREATE TABLE question_attempt (
  id                TEXT PRIMARY KEY,
  question_id       TEXT    NOT NULL REFERENCES question(id),
  course_id         TEXT    NOT NULL REFERENCES course(id),
  round_id          TEXT    REFERENCES study_round(id),
  parent_attempt_id TEXT    REFERENCES question_attempt(id),
  attempt_type      TEXT    NOT NULL CHECK (attempt_type IN
                      ('first_independent','independent_retest','delayed_independent_retest','mixed_independent_retest',
                       'hinted','immediate_correction','i_dont_know')),
  independent       INTEGER NOT NULL,
  answer_text       TEXT    NOT NULL DEFAULT '',
  choice_ids_json   TEXT,
  choice_order_json TEXT,
  assistance_json   TEXT    NOT NULL DEFAULT '[]',
  started_at        INTEGER,
  submitted_at      INTEGER NOT NULL,
  status            TEXT    NOT NULL CHECK (status IN ('submitted','evaluating','evaluated','failed','cancelled')),
  score             REAL,
  max_points        REAL    NOT NULL,
  request_id        TEXT    NOT NULL UNIQUE,
  error_code        TEXT,
  error_message     TEXT,
  CHECK (score IS NULL OR (score >= 0 AND score <= max_points))
);
CREATE INDEX ix_attempt_question ON question_attempt(question_id, submitted_at);
CREATE INDEX ix_attempt_course ON question_attempt(course_id, submitted_at);

CREATE TABLE evaluation (
  id                  TEXT PRIMARY KEY,
  attempt_id          TEXT    NOT NULL UNIQUE REFERENCES question_attempt(id),
  rubric_results_json TEXT    NOT NULL,
  missing_elements_json TEXT  NOT NULL DEFAULT '[]',
  feedback            TEXT    NOT NULL DEFAULT '',
  correct_answer      TEXT    NOT NULL DEFAULT '',
  simple_explanation  TEXT    NOT NULL DEFAULT '',
  example             TEXT    NOT NULL DEFAULT '',
  sources_json        TEXT    NOT NULL DEFAULT '[]',
  suggested_follow_up TEXT,
  confidence          TEXT    CHECK (confidence IS NULL OR confidence IN ('low','medium','high')),
  provider            TEXT    NOT NULL,
  model               TEXT,
  prompt_version      TEXT    NOT NULL,
  is_demo             INTEGER NOT NULL DEFAULT 0,
  created_at          INTEGER NOT NULL
);

CREATE TABLE grade_override (
  id                    TEXT PRIMARY KEY,
  attempt_id            TEXT    NOT NULL REFERENCES question_attempt(id),
  previous_score        REAL,
  new_score             REAL    NOT NULL CHECK (new_score >= 0),
  rubric_overrides_json TEXT    NOT NULL DEFAULT '[]',
  reason                TEXT    NOT NULL CHECK (length(trim(reason)) > 0),
  created_at            INTEGER NOT NULL
);

-- ---------------------------------------------------------------------------
-- Mastery and revision
-- ---------------------------------------------------------------------------
CREATE TABLE mastery_record (
  subject_kind             TEXT    NOT NULL CHECK (subject_kind IN ('topic','question')),
  subject_id               TEXT    NOT NULL,
  course_id                TEXT    NOT NULL REFERENCES course(id),
  status                   TEXT    NOT NULL DEFAULT 'not_tested' CHECK (status IN
                             ('not_tested','relearn','redo','mastered_revisit','mastered')),
  ambiguous                INTEGER NOT NULL DEFAULT 0,
  evidence_attempt_ids_json TEXT   NOT NULL DEFAULT '[]',
  first_independent_ratio  REAL,
  latest_independent_ratio REAL,
  latest_independent_at    INTEGER,
  manual_override          INTEGER NOT NULL DEFAULT 0,
  updated_at               INTEGER NOT NULL,
  PRIMARY KEY (subject_kind, subject_id)
);
CREATE INDEX ix_mastery_course ON mastery_record(course_id, subject_kind, status);

CREATE TABLE mastery_history (
  id           TEXT PRIMARY KEY,
  subject_kind TEXT    NOT NULL,
  subject_id   TEXT    NOT NULL,
  course_id    TEXT    NOT NULL,
  from_status  TEXT,
  to_status    TEXT    NOT NULL,
  reason       TEXT    NOT NULL,
  attempt_id   TEXT,
  manual       INTEGER NOT NULL DEFAULT 0,
  changed_at   INTEGER NOT NULL
);
CREATE INDEX ix_mastery_history_subject ON mastery_history(subject_kind, subject_id, changed_at);

CREATE TABLE revision_item (
  id            TEXT PRIMARY KEY,
  course_id     TEXT    NOT NULL REFERENCES course(id),
  question_id   TEXT    REFERENCES question(id),
  topic_id      TEXT    REFERENCES topic(id),
  origin        TEXT    NOT NULL CHECK (origin IN ('manual','automatic')),
  reason        TEXT    NOT NULL CHECK (reason IN
                  ('flagged','incorrect','partial','guided','scheduled_review','final_review')),
  priority      INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),  -- 1 high, 3 low
  due_at        INTEGER,
  state         TEXT    NOT NULL DEFAULT 'open' CHECK (state IN ('open','snoozed','resolved')),
  snoozed_until INTEGER,
  note          TEXT    NOT NULL DEFAULT '',
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  resolved_at   INTEGER,
  CHECK (question_id IS NOT NULL OR topic_id IS NOT NULL)
);
CREATE INDEX ix_revision_course_state ON revision_item(course_id, state, due_at);
-- Automatic queue deduplicates by topic + reason; manual question flags stay distinct.
CREATE UNIQUE INDEX ux_revision_auto_topic ON revision_item(topic_id, reason)
  WHERE origin = 'automatic' AND state <> 'resolved' AND topic_id IS NOT NULL AND question_id IS NULL;
CREATE UNIQUE INDEX ux_revision_manual_question ON revision_item(question_id)
  WHERE origin = 'manual' AND state <> 'resolved' AND question_id IS NOT NULL;

-- ---------------------------------------------------------------------------
-- Cheat sheets
-- ---------------------------------------------------------------------------
CREATE TABLE cheat_sheet (
  id          TEXT PRIMARY KEY,
  course_id   TEXT    NOT NULL REFERENCES course(id),
  chapter_id  TEXT    REFERENCES chapter(id),
  title       TEXT    NOT NULL CHECK (length(trim(title)) > 0),
  sort_order  INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  archived_at INTEGER
);
CREATE INDEX ix_cheat_sheet_course ON cheat_sheet(course_id);

CREATE TABLE cheat_entry (
  id                 TEXT PRIMARY KEY,
  sheet_id           TEXT    NOT NULL REFERENCES cheat_sheet(id),
  course_id          TEXT    NOT NULL REFERENCES course(id),
  chapter_id         TEXT    REFERENCES chapter(id),
  topic_id           TEXT    REFERENCES topic(id),
  category           TEXT    NOT NULL DEFAULT 'custom' CHECK (category IN
                       ('definition','comparison','list','procedure','formula','case','explanation','mnemonic','custom')),
  title              TEXT    NOT NULL CHECK (length(trim(title)) > 0),
  body_html          TEXT    NOT NULL DEFAULT '',   -- sanitized on write
  body_text          TEXT    NOT NULL DEFAULT '',   -- plain-text fallback / search
  normalized_key     TEXT    NOT NULL,
  pinned             INTEGER NOT NULL DEFAULT 0,
  sort_order         INTEGER NOT NULL DEFAULT 0,
  source_refs_json   TEXT    NOT NULL DEFAULT '[]',
  origin             TEXT    NOT NULL DEFAULT 'user' CHECK (origin IN
                       ('user','ai_feedback','chat','question','question_placeholder','correct_answer')),
  origin_question_id TEXT    REFERENCES question(id),
  origin_attempt_id  TEXT    REFERENCES question_attempt(id),
  origin_message_id  TEXT,
  is_demo            INTEGER NOT NULL DEFAULT 0,
  edited             INTEGER NOT NULL DEFAULT 0,
  edit_version       INTEGER NOT NULL DEFAULT 1,
  request_id         TEXT    UNIQUE,
  created_at         INTEGER NOT NULL,
  updated_at         INTEGER NOT NULL,
  archived_at        INTEGER
);
CREATE INDEX ix_cheat_entry_sheet ON cheat_entry(sheet_id, pinned DESC, sort_order);
CREATE INDEX ix_cheat_entry_key ON cheat_entry(course_id, normalized_key);

-- ---------------------------------------------------------------------------
-- Tutor conversations
-- ---------------------------------------------------------------------------
CREATE TABLE conversation (
  id          TEXT PRIMARY KEY,
  course_id   TEXT    NOT NULL REFERENCES course(id),
  chapter_id  TEXT    REFERENCES chapter(id),
  title       TEXT    NOT NULL,
  summary     TEXT    NOT NULL DEFAULT '',
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  archived_at INTEGER
);
CREATE INDEX ix_conversation_course ON conversation(course_id, updated_at);

CREATE TABLE message (
  id              TEXT PRIMARY KEY,
  conversation_id TEXT    NOT NULL REFERENCES conversation(id),
  course_id       TEXT    NOT NULL REFERENCES course(id),
  role            TEXT    NOT NULL CHECK (role IN ('user','assistant')),
  content         TEXT    NOT NULL,
  state           TEXT    NOT NULL DEFAULT 'complete' CHECK (state IN ('complete','streaming','interrupted','failed')),
  sources_json    TEXT    NOT NULL DEFAULT '[]',
  provider        TEXT,
  model           TEXT,
  is_demo         INTEGER NOT NULL DEFAULT 0,
  request_id      TEXT,
  error_code      TEXT,
  created_at      INTEGER NOT NULL
);
CREATE INDEX ix_message_conversation ON message(conversation_id, created_at);

-- ---------------------------------------------------------------------------
-- Availability and planning
-- ---------------------------------------------------------------------------
CREATE TABLE availability_rule (
  id           TEXT PRIMARY KEY,
  kind         TEXT    NOT NULL CHECK (kind IN ('study_window','sleep','commute','work','class','gym','break','other_busy')),
  label        TEXT    NOT NULL DEFAULT '',
  weekdays     INTEGER NOT NULL CHECK (weekdays BETWEEN 1 AND 127), -- bit 0 = Monday ... bit 6 = Sunday
  start_minute INTEGER NOT NULL CHECK (start_minute BETWEEN 0 AND 1439),
  end_minute   INTEGER NOT NULL CHECK (end_minute BETWEEN 1 AND 1440),   -- end < start => crosses midnight
  timezone     TEXT    NOT NULL,
  valid_from   TEXT,
  valid_until  TEXT,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL,
  archived_at  INTEGER,
  CHECK (start_minute <> end_minute)
);

CREATE TABLE availability_exception (
  id           TEXT PRIMARY KEY,
  date         TEXT    NOT NULL,
  kind         TEXT    NOT NULL CHECK (kind IN ('busy','available','day_off')),
  start_minute INTEGER,
  end_minute   INTEGER,
  label        TEXT    NOT NULL DEFAULT '',
  timezone     TEXT    NOT NULL,
  created_at   INTEGER NOT NULL
);

CREATE TABLE plan_version (
  id                 TEXT PRIMARY KEY,
  parent_id          TEXT    REFERENCES plan_version(id),
  input_revision     INTEGER NOT NULL,
  input_hash         TEXT    NOT NULL,
  generated_at       INTEGER NOT NULL,
  horizon_start      INTEGER NOT NULL,
  horizon_end        INTEGER NOT NULL,
  status             TEXT    NOT NULL CHECK (status IN ('preview','applied','discarded','superseded','undone')),
  trigger_reason     TEXT    NOT NULL DEFAULT 'manual',
  proposal_json      TEXT    NOT NULL,           -- proposed blocks
  diff_json          TEXT    NOT NULL,
  diagnostics_json   TEXT    NOT NULL,           -- shortfalls, unscheduled, assumptions
  prior_blocks_json  TEXT,                       -- future blocks replaced on apply (for undo)
  applied_at         INTEGER
);

CREATE TABLE schedule_block (
  id         TEXT PRIMARY KEY,
  plan_id    TEXT    REFERENCES plan_version(id),
  task_id    TEXT    REFERENCES study_task(id),
  course_id  TEXT    REFERENCES course(id),
  title      TEXT    NOT NULL,
  start_at   INTEGER NOT NULL,
  end_at     INTEGER NOT NULL,
  locked     INTEGER NOT NULL DEFAULT 0,
  state      TEXT    NOT NULL DEFAULT 'planned' CHECK (state IN
               ('planned','in_progress','completed','skipped','missed','superseded','cancelled')),
  origin     TEXT    NOT NULL DEFAULT 'scheduler' CHECK (origin IN ('scheduler','manual')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  CHECK (end_at > start_at)
);
CREATE INDEX ix_block_time ON schedule_block(start_at, end_at, state);
CREATE INDEX ix_block_task ON schedule_block(task_id);

-- ---------------------------------------------------------------------------
-- Time tracking
-- ---------------------------------------------------------------------------
CREATE TABLE study_session (
  id                 TEXT PRIMARY KEY,
  title              TEXT    NOT NULL DEFAULT '',
  course_id          TEXT    REFERENCES course(id),
  chapter_id         TEXT    REFERENCES chapter(id),
  topic_id           TEXT    REFERENCES topic(id),
  assignment_id      TEXT    REFERENCES assignment(id),
  task_id            TEXT    REFERENCES study_task(id),
  planned_block_id   TEXT    REFERENCES schedule_block(id),
  activity           TEXT    NOT NULL DEFAULT 'other' CHECK (activity IN
                       ('reading','refresh','active_recall','review','mock','research','writing','group_work','other')),
  notes              TEXT    NOT NULL DEFAULT '',
  focus_goal         TEXT    NOT NULL DEFAULT '',
  state              TEXT    NOT NULL CHECK (state IN ('running','paused','stopped_pending_save','saved','discarded')),
  active_slot        INTEGER CHECK (active_slot IS NULL OR active_slot = 1),  -- 1 while not saved/discarded
  origin             TEXT    NOT NULL DEFAULT 'timer' CHECK (origin IN ('timer','manual','retroactive')),
  timezone           TEXT    NOT NULL,
  started_at         INTEGER NOT NULL,
  ended_at           INTEGER,
  duration_s         INTEGER CHECK (duration_s IS NULL OR duration_s >= 0),
  last_checkpoint_at INTEGER,
  revision           INTEGER NOT NULL DEFAULT 1,
  created_at         INTEGER NOT NULL,
  updated_at         INTEGER NOT NULL,
  CHECK (ended_at IS NULL OR ended_at >= started_at),
  UNIQUE (active_slot)
);
CREATE INDEX ix_session_started ON study_session(started_at, state);
CREATE INDEX ix_session_course ON study_session(course_id, started_at);

CREATE TABLE pause_interval (
  id         TEXT PRIMARY KEY,
  session_id TEXT    NOT NULL REFERENCES study_session(id),
  start_at   INTEGER NOT NULL,
  end_at     INTEGER,
  CHECK (end_at IS NULL OR end_at >= start_at)
);
CREATE INDEX ix_pause_session ON pause_interval(session_id, start_at);

CREATE TABLE session_gap (
  id          TEXT PRIMARY KEY,
  session_id  TEXT    NOT NULL REFERENCES study_session(id),
  start_at    INTEGER NOT NULL,
  end_at      INTEGER NOT NULL,
  reason      TEXT    NOT NULL CHECK (reason IN ('app_not_running','suspended','clock_jump')),
  resolution  TEXT    NOT NULL DEFAULT 'pending' CHECK (resolution IN ('pending','included','excluded')),
  detected_at INTEGER NOT NULL,
  resolved_at INTEGER,
  CHECK (end_at >= start_at)
);
CREATE INDEX ix_gap_session ON session_gap(session_id);

CREATE TABLE session_segment (
  id            TEXT PRIMARY KEY,
  session_id    TEXT    NOT NULL REFERENCES study_session(id),
  ordinal       INTEGER NOT NULL,
  start_at      INTEGER,
  end_at        INTEGER,
  allocation_s  INTEGER NOT NULL CHECK (allocation_s >= 0),
  course_id     TEXT    REFERENCES course(id),
  chapter_id    TEXT    REFERENCES chapter(id),
  topic_id      TEXT    REFERENCES topic(id),
  assignment_id TEXT    REFERENCES assignment(id),
  activity      TEXT,
  CHECK ((start_at IS NULL AND end_at IS NULL) OR (start_at IS NOT NULL AND end_at IS NOT NULL AND end_at >= start_at))
);
CREATE INDEX ix_segment_session ON session_segment(session_id, ordinal);

CREATE TABLE session_audit (
  id          TEXT PRIMARY KEY,
  session_id  TEXT    NOT NULL REFERENCES study_session(id),
  revision    INTEGER NOT NULL,
  change_json TEXT    NOT NULL,
  reason      TEXT    NOT NULL DEFAULT '',
  changed_at  INTEGER NOT NULL
);

-- ---------------------------------------------------------------------------
-- External calendar (Google) — read-only cache
-- ---------------------------------------------------------------------------
CREATE TABLE calendar_account (
  id           TEXT PRIMARY KEY,
  provider     TEXT    NOT NULL CHECK (provider IN ('google')),
  subject      TEXT,
  email        TEXT,
  vault_ref    TEXT    NOT NULL,           -- key name in OS credential vault; never the secret itself
  scopes       TEXT    NOT NULL DEFAULT '',
  status       TEXT    NOT NULL DEFAULT 'connected' CHECK (status IN ('connected','needs_reauth','disconnected')),
  last_error   TEXT,
  connected_at INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
);

CREATE TABLE calendar (
  id               TEXT PRIMARY KEY,
  account_id       TEXT    NOT NULL REFERENCES calendar_account(id),
  remote_id        TEXT    NOT NULL,
  summary          TEXT    NOT NULL DEFAULT '',
  timezone         TEXT,
  access_role      TEXT,
  selected         INTEGER NOT NULL DEFAULT 0,
  tentative_busy   INTEGER NOT NULL DEFAULT 1,
  all_day_busy     INTEGER NOT NULL DEFAULT 0,
  privacy_generic  INTEGER NOT NULL DEFAULT 0,
  is_app_owned     INTEGER NOT NULL DEFAULT 0,
  updated_at       INTEGER NOT NULL,
  UNIQUE (account_id, remote_id)
);

CREATE TABLE calendar_event (
  account_id        TEXT    NOT NULL,
  calendar_id       TEXT    NOT NULL REFERENCES calendar(id),
  event_id          TEXT    NOT NULL,
  recurring_event_id TEXT,
  original_start    TEXT,
  status            TEXT    NOT NULL CHECK (status IN ('confirmed','tentative','cancelled')),
  transparency      TEXT    NOT NULL DEFAULT 'opaque' CHECK (transparency IN ('opaque','transparent')),
  self_response     TEXT,
  all_day           INTEGER NOT NULL DEFAULT 0,
  start_at          INTEGER,
  end_at            INTEGER,
  start_date        TEXT,
  end_date          TEXT,                  -- exclusive
  timezone          TEXT,
  summary           TEXT,
  etag              TEXT,
  remote_updated    TEXT,
  PRIMARY KEY (account_id, calendar_id, event_id)
);
CREATE INDEX ix_calendar_event_time ON calendar_event(start_at, end_at);

CREATE TABLE sync_state (
  calendar_id       TEXT PRIMARY KEY REFERENCES calendar(id),
  sync_token        TEXT,
  query_fingerprint TEXT,
  last_success_at   INTEGER,
  last_attempt_at   INTEGER,
  status            TEXT NOT NULL DEFAULT 'never' CHECK (status IN ('never','ok','error','resyncing')),
  error             TEXT
);

-- ---------------------------------------------------------------------------
-- AI connection metadata (tokens live in the OS credential vault only)
-- ---------------------------------------------------------------------------
CREATE TABLE ai_connection (
  id                 INTEGER PRIMARY KEY CHECK (id = 1),
  provider           TEXT    NOT NULL DEFAULT 'mock' CHECK (provider IN ('mock','chatgpt_plan')),
  account_subject    TEXT,
  email              TEXT,
  issued_client_id   TEXT,                   -- public client id issued by OpenAI dynamic registration
  host_id            TEXT,                   -- opaque per-install host id (urn:uuid)
  scopes             TEXT    NOT NULL DEFAULT '',
  plan_usage_enabled INTEGER NOT NULL DEFAULT 0,
  model              TEXT,
  status             TEXT    NOT NULL DEFAULT 'not_connected' CHECK (status IN
                       ('not_connected','connected','needs_reauth','not_eligible','usage_limited','error')),
  status_detail      TEXT,
  welcome_shown      INTEGER NOT NULL DEFAULT 0,
  connected_at       INTEGER,
  updated_at         INTEGER NOT NULL
);

-- ---------------------------------------------------------------------------
-- Idempotency journal for mutations that may be retried
-- ---------------------------------------------------------------------------
CREATE TABLE request_journal (
  request_id   TEXT PRIMARY KEY,
  operation    TEXT    NOT NULL,
  state        TEXT    NOT NULL CHECK (state IN ('pending','completed','failed')),
  result_ref   TEXT,
  created_at   INTEGER NOT NULL,
  completed_at INTEGER
);
