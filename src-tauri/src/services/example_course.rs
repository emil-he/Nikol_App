//! Optional, removable example course (spec §3.2). Entirely synthetic content,
//! marked `is_example = 1`, shown with an "Example" badge and excluded from the
//! global dashboard and analytics (it only appears in its own course views).
//! Removal reuses the audited permanent-delete path.

use crate::domain::clock::Clock;
use crate::domain::time::{parse_tz, resolve_date_only, local_date, MS_PER_DAY};
use crate::error::{AppError, AppResult};
use crate::persistence::db::Db;
use crate::services::courses::{self, ChapterPatch, CourseInput, TopicInput};
use crate::services::documents::{self, ImportOptions};
use crate::state::AppPaths;
use rusqlite::{params, OptionalExtension};

pub const EXAMPLE_CODE: &str = "EX 101";

const CHAPTERS: [(&str, &[(&str, &str)]); 3] = [
    (
        "How memory works",
        &[("Retrieval practice — definition", "definition"), ("Forgetting curve — what it shows", "definition"), ("Encoding vs retrieval", "comparison")],
    ),
    (
        "Spaced repetition",
        &[("Spacing effect — definition and example", "definition"), ("Interleaving vs blocking", "comparison"), ("Steps to schedule a review", "procedure")],
    ),
    ("Exam strategy", &[("Reading an exam question carefully", "procedure"), ("Allocating time across questions", "application")]),
];

const NOTES_MD: &str = "# Example course notes — Study Skills\n\n\
This is a synthetic example document created by StudySpace. It is not from any real course.\n\n\
## Chapter 1 — How memory works\n\n\
Retrieval practice means actively recalling information from memory, for example answering a question without looking at your notes. \
Each successful retrieval makes the memory easier to retrieve later.\n\n\
The forgetting curve describes how recall drops quickly after learning and more slowly over time. Reviewing at the right moment flattens the curve.\n\n\
Encoding is how information gets into memory; retrieval is how you get it back out. Re-reading mostly supports encoding, \
while self-testing trains retrieval, which is what exams require.\n\n\
## Chapter 2 — Spaced repetition\n\n\
The spacing effect: the same amount of study is remembered better when it is spread over several sessions than when it is crammed into one. \
Example: three 20-minute reviews on Monday, Wednesday and Saturday beat one 60-minute session on Saturday.\n\n\
Interleaving mixes different topics or problem types in one session; blocking practises one type at a time. \
Interleaving feels harder but improves your ability to choose the right method.\n\n\
To schedule a review: (1) note what you got wrong, (2) review it the next day, (3) if correct, wait two to three days, \
(4) then wait about a week before the final check.\n\n\
## Chapter 3 — Exam strategy\n\n\
Read every question twice: underline the command word (define, compare, apply) and the scope. Answer exactly what is asked.\n\n\
Allocate time in proportion to marks. A 10-mark question deserves roughly twice the time of a 5-mark question; \
leave a few minutes at the end to review your answers.\n";

/// The example course id, if one exists (archived or not).
pub fn find(db: &Db) -> AppResult<Option<String>> {
    db.with(|c| Ok(c.query_row("SELECT id FROM course WHERE is_example = 1 ORDER BY created_at LIMIT 1", [], |r| r.get(0)).optional()?))
}

/// Create the example course (idempotent: returns the existing one).
pub fn create(db: &Db, clock: &dyn Clock, paths: &AppPaths) -> AppResult<String> {
    if let Some(id) = find(db)? {
        return Ok(id);
    }
    let course = courses::course_create(
        db,
        clock,
        CourseInput {
            semester_id: None,
            code: EXAMPLE_CODE.into(),
            title: "Example: Study Skills".into(),
            professor: None,
            color: Some("slate".into()),
            instructions: Some("This is an example course with synthetic content. Explore it, then remove it from Course › Settings.".into()),
            target_grade: None,
            study_hour_target_s: None,
            exam_format: Some("Short written answers (example)".into()),
            source_policy: Some("strict".into()),
        },
    )?;
    db.with(|c| Ok(c.execute("UPDATE course SET is_example = 1 WHERE id = ?1", [&course.id])?))?;
    for (i, (name, topics)) in CHAPTERS.iter().enumerate() {
        let ch = courses::chapter_create(db, clock, &course.id, name)?;
        if i == 0 {
            courses::chapter_update(db, clock, &ch, ChapterPatch { name: None, reading_state: Some("read".into()), notes: None })?;
        }
        for (title, kind) in topics.iter() {
            courses::topic_create(
                db,
                clock,
                &course.id,
                TopicInput {
                    chapter_id: Some(ch.clone()),
                    title: (*title).into(),
                    concept_type: Some((*kind).into()),
                    scope: None,
                    difficulty: None,
                    expected_minutes: None,
                    notes: None,
                    inventory_status: Some("confirmed".into()),
                },
                "demo",
            )?;
        }
    }
    documents::import_bytes(
        db,
        clock,
        paths,
        &course.id,
        "example-study-skills-notes.md",
        NOTES_MD.as_bytes(),
        ImportOptions { category: Some("notes".into()), examinable: Some(true), chapter_id: None, replaces_document_id: None },
    )?;
    // A date-only assessment two weeks out, resolved with the user's explicit cutoff.
    let (tz_name, json): (String, String) = db.with(|c| Ok(c.query_row("SELECT timezone, preferences_json FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?))?;
    let prefs: crate::services::settings::Preferences = serde_json::from_str(&json).unwrap_or_default();
    let tz = parse_tz(&tz_name).unwrap_or(chrono_tz::UTC);
    let date = local_date(clock.now_ms() + 14 * MS_PER_DAY, tz);
    let cutoff = prefs.schedule.date_only_cutoff_minute;
    let due_at = resolve_date_only(date, cutoff, tz);
    db.tx(|tx| {
        tx.execute(
            "INSERT INTO assessment(id, course_id, title, kind, due_at, date_only, due_date, cutoff_minute, timezone, weight, scope_all,
                                    final_review_minutes, notes, created_at, updated_at)
             VALUES (?1, ?2, 'Example quiz', 'quiz', ?3, 1, ?4, ?5, ?6, 10, 1, 30, 'Synthetic example assessment.', ?7, ?7)",
            params![crate::domain::clock::new_id(), course.id, due_at, date.format("%Y-%m-%d").to_string(), cutoff, tz_name, clock.now_ms()],
        )?;
        crate::services::planning_revision::bump(tx, "example course added")?;
        Ok(())
    })?;
    Ok(course.id)
}

/// Remove the example course and everything in it (permanent; it is synthetic).
pub fn remove(db: &Db) -> AppResult<Vec<String>> {
    let id = find(db)?.ok_or_else(|| AppError::not_found("Example course"))?;
    let code = courses::course_get(db, &id)?.code;
    courses::course_delete_permanently(db, &id, &code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;

    #[test]
    fn example_course_is_complete_idempotent_and_removable() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(dir.path().to_path_buf());
        paths.ensure().unwrap();
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(1_796_000_000_000);
        crate::services::settings::ensure(&db, &clock, "Europe/Amsterdam").unwrap();
        let id = create(&db, &clock, &paths).unwrap();
        assert_eq!(create(&db, &clock, &paths).unwrap(), id, "idempotent");
        let list = courses::course_list(&db, false, clock.now_ms()).unwrap();
        let ex = list.iter().find(|c| c.id == id).unwrap();
        assert!(ex.is_example);
        assert_eq!(ex.chapter_count, 3);
        assert_eq!(ex.confirmed_topics, 8);
        assert!(ex.next_assessment.as_ref().unwrap().date_only);
        let chunks: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM document_chunk WHERE course_id = ?1", [&id], |r| r.get(0))?)).unwrap();
        assert!(chunks > 0, "synthetic notes are indexed for the demo tutor");
        let files = remove(&db).unwrap();
        for f in files {
            let _ = std::fs::remove_file(paths.files_dir.join(f));
        }
        assert!(find(&db).unwrap().is_none());
    }
}
