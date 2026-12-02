-- StudySpace schema v3 (Phase 5): document extraction quality detail and
-- ChatGPT plan provider capability cache. Additive only.

ALTER TABLE document_version ADD COLUMN low_text_pages INTEGER NOT NULL DEFAULT 0;
ALTER TABLE document_version ADD COLUMN garbled_pages INTEGER NOT NULL DEFAULT 0;
-- Per-page quality as a JSON array of "ok" | "low_text" | "garbled" | "manual" (index = page_index).
ALTER TABLE document_version ADD COLUMN page_quality_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE document_version ADD COLUMN manual_text INTEGER NOT NULL DEFAULT 0;

-- Whether the plan provider accepts `text.format` json_schema (probed at runtime).
ALTER TABLE ai_connection ADD COLUMN structured_output TEXT NOT NULL DEFAULT 'unknown'
  CHECK (structured_output IN ('unknown', 'supported', 'unsupported'));
-- Cached model list from /v1/models: [{slug, displayName}].
ALTER TABLE ai_connection ADD COLUMN models_json TEXT NOT NULL DEFAULT '[]';
