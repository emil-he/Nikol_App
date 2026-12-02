//! Phase 8 integration test of the adaptive loop (spec §1, §18 Phase 8) against a
//! migrated SQLite database, the demo provider and the real planner:
//! weak answer → mastery relearn → automatic revision item → review task →
//! appears in the plan preview → completing it frees the time → history untouched.

use crate::domain::clock::{Clock, FixedClock};
use crate::domain::mastery::DAY_MS;
use crate::persistence::db::Db;
use crate::providers::ai::mock::MockProvider;
use crate::providers::ai::Provider;
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use crate::services::availability::{self, AvailabilityRuleInput};
use crate::services::courses::{chapter_create, course_create, topic_create, CourseInput, TopicInput};
use crate::services::documents::{import_bytes, ImportOptions};
use crate::services::practice::{self, SubmitInput};
use crate::services::{planner, questions, rounds};
use crate::state::AppPaths;
use rusqlite::params;

const MATERIAL: &[u8] = b"The weighted average cost of capital blends the cost of debt and the cost of equity using market value weights.\n\n\
Interest on debt is tax deductible, which creates a tax shield that lowers the after-tax cost of debt.";

fn proposal_task_ids(db: &Db, plan_id: &str) -> Vec<String> {
    let json: String = db.with(|c| Ok(c.query_row("SELECT proposal_json FROM plan_version WHERE id = ?1", [plan_id], |r| r.get(0))?)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_array().unwrap().iter().map(|b| b["taskId"].as_str().unwrap().to_string()).collect()
}

fn latest_preview_id(db: &Db) -> String {
    db.with(|c| Ok(c.query_row("SELECT id FROM plan_version WHERE status = 'preview' ORDER BY generated_at DESC, rowid DESC LIMIT 1", [], |r| r.get(0))?)).unwrap()
}

#[tokio::test]
async fn weak_topic_creates_review_work_that_is_planned_and_freed_on_completion() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::new(dir.path().to_path_buf());
    paths.ensure().unwrap();
    let db = Db::open_in_memory().unwrap();
    let clock = FixedClock::new(400 * DAY_MS + 9 * 3_600_000); // 09:00 UTC
    crate::services::settings::ensure(&db, &clock, "UTC").unwrap();
    let course = course_create(
        &db,
        &clock,
        CourseInput { semester_id: None, code: "FIN301".into(), title: "Finance".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
    )
    .unwrap()
    .id;
    let chapter = chapter_create(&db, &clock, &course, "Ch 12 Cost of capital").unwrap();
    let topic = topic_create(
        &db,
        &clock,
        &course,
        TopicInput { chapter_id: Some(chapter.clone()), title: "WACC".into(), concept_type: None, scope: None, difficulty: None, expected_minutes: None, notes: None, inventory_status: None },
        "manual",
    )
    .unwrap();
    import_bytes(&db, &clock, &paths, &course, "lecture12.txt", MATERIAL, ImportOptions::default()).unwrap();
    availability::create_rule(
        &db,
        &clock,
        AvailabilityRuleInput { kind: "study_window".into(), label: None, weekdays: 127, start_minute: 8 * 60, end_minute: 20 * 60, timezone: "UTC".into(), valid_from: None, valid_until: None },
    )
    .unwrap();

    // 1. A weak independent answer → relearn → automatic revision item.
    let round = rounds::create(&db, &clock, &course, rounds::RoundInput { chapter_id: Some(chapter.clone()), round_type: "definitions".into(), title: None, config: None }).unwrap();
    let mock = Provider::Mock(MockProvider::default());
    questions::generate_for_round(&db, &clock, mock.clone(), &round, None, "gen-1", &CancelFlag::new()).await.unwrap();
    let session = practice::open(&db, &clock, &round).unwrap();
    let q = session.current.as_ref().expect("a question is presented").question_id.clone();
    let a = practice::begin_submit(&db, &clock, &round, &q, &SubmitInput { answer: "no idea really".into(), choice_ids: vec![], i_dont_know: false, request_id: "sub-1".into() }).unwrap();
    practice::evaluate(&db, &clock, mock, &a, &CancelFlag::new()).await.unwrap();
    let (status, items): (String, i64) = db
        .with(|c| {
            Ok((
                c.query_row("SELECT status FROM mastery_record WHERE subject_kind='topic' AND subject_id=?1", [&topic], |r| r.get(0))?,
                c.query_row("SELECT count(*) FROM revision_item WHERE topic_id = ?1 AND origin='automatic' AND state='open'", [&topic], |r| r.get(0))?,
            ))
        })
        .unwrap();
    assert_eq!(status, "relearn");
    assert!(items >= 1, "a weak topic creates revision workload");
    let status_before = planner::status(&db, clock.now_ms()).unwrap();
    assert!(status_before.pending_revision_items >= 1);

    // 2. The next plan preview turns it into a review task and schedules it.
    planner::preview(&db, &clock, "test").unwrap();
    let plan1 = latest_preview_id(&db);
    let review_task: String = db.with(|c| Ok(c.query_row("SELECT id FROM study_task WHERE origin = 'revision' AND course_id = ?1", [&course], |r| r.get(0))?)).unwrap();
    assert!(proposal_task_ids(&db, &plan1).contains(&review_task), "review work appears in the preview");
    planner::apply(&db, &clock, &plan1).unwrap();

    // 3. Do the work: move to the end of the review block and mark it done.
    let (block_id, start, end): (String, i64, i64) = db
        .with(|c| Ok(c.query_row("SELECT id, start_at, end_at FROM schedule_block WHERE task_id = ?1 AND state = 'planned'", [&review_task], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?))
        .unwrap();
    clock.set(end + 60_000);
    planner::block_complete(&db, &clock, &block_id).unwrap();

    // 4. Completion frees the time: the next preview neither re-creates nor schedules it.
    planner::preview(&db, &clock, "test").unwrap();
    let plan2 = latest_preview_id(&db);
    assert!(!proposal_task_ids(&db, &plan2).contains(&review_task));
    let review_tasks: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM study_task WHERE origin = 'revision'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(review_tasks, 1, "the covered occurrence is not re-tasked");
    planner::apply(&db, &clock, &plan2).unwrap();

    // 5. History is untouched: the completed block keeps its state and times, and
    //    every plan version is retained.
    let (state, s2, e2): (String, i64, i64) =
        db.with(|c| Ok(c.query_row("SELECT state, start_at, end_at FROM schedule_block WHERE id = ?1", [&block_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)).unwrap();
    assert_eq!((state.as_str(), s2, e2), ("completed", start, end));
    let versions: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM plan_version WHERE id IN (?1, ?2)", params![plan1, plan2], |r| r.get(0))?)).unwrap();
    assert_eq!(versions, 2, "plan history preserved");
    // Mastery never changed from doing the planned work (it only comes from answers).
    let status_after: String =
        db.with(|c| Ok(c.query_row("SELECT status FROM mastery_record WHERE subject_kind='topic' AND subject_id=?1", [&topic], |r| r.get(0))?)).unwrap();
    assert_eq!(status_after, "relearn");
}
