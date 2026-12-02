-- StudySpace schema v4 — practice rounds (Phase 6).
--
-- A question can be presented in more than one round (its origin round, later a
-- review or mixed round). `round_item` therefore holds round membership AND the
-- per-presentation interaction state (draft, hint, reveal, cursor) that lets a
-- round resume exactly where it stopped (spec §7.2, T11). It supersedes the
-- per-question `question_state` table from v1, which is left unused.

CREATE TABLE round_item (
  round_id              TEXT    NOT NULL REFERENCES study_round(id),
  question_id           TEXT    NOT NULL REFERENCES question(id),
  ordinal               INTEGER NOT NULL,
  -- A follow-up item answers the feedback of another question in this round.
  follow_up_of          TEXT    REFERENCES question(id),
  state                 TEXT    NOT NULL DEFAULT 'not_started' CHECK (state IN
                          ('not_started','presenting','draft_answer','submitted','evaluating','evaluated','complete','skipped')),
  draft_answer          TEXT    NOT NULL DEFAULT '',
  draft_choice_ids_json TEXT,
  choice_order_json     TEXT,
  hint_used             INTEGER NOT NULL DEFAULT 0,
  hint_text             TEXT,
  answer_revealed       INTEGER NOT NULL DEFAULT 0,
  -- 1 while the student re-answers right after seeing feedback (immediate correction).
  correction            INTEGER NOT NULL DEFAULT 0,
  current_attempt_id    TEXT    REFERENCES question_attempt(id),
  presented_at          INTEGER,
  draft_saved_at        INTEGER,
  updated_at            INTEGER NOT NULL,
  PRIMARY KEY (round_id, question_id)
);
CREATE INDEX ix_round_item_order ON round_item(round_id, ordinal);
CREATE INDEX ix_round_item_question ON round_item(question_id);

CREATE INDEX ix_attempt_round ON question_attempt(round_id, question_id);
CREATE INDEX ix_revision_question ON revision_item(question_id, state);
CREATE INDEX ix_revision_topic ON revision_item(topic_id, state);
