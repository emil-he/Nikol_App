//! Integration tests for rounds, generation, practice, grading, mastery and
//! revision against a real (migrated) SQLite database and the demo provider.

use crate::domain::clock::{Clock, FixedClock};
use crate::domain::mastery::DAY_MS;
use crate::error::ErrorCode;
use crate::persistence::db::Db;
use crate::providers::ai::mock::MockProvider;
use crate::providers::ai::{InjectedFailure, Provider};
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use crate::services::courses::{chapter_create, course_create, topic_create, CourseInput, TopicInput};
use crate::services::documents::{import_bytes, ImportOptions};
use crate::services::practice::{self, SubmitInput};
use crate::services::questions;
use crate::services::revision::{self, RevisionFilter};
use crate::services::rounds::{self, RoundConfig, RoundInput};
use crate::state::AppPaths;

const MATERIAL: &[u8] = b"The weighted average cost of capital blends the cost of debt and the cost of equity using market value weights.\n\n\
Net present value discounts every future cash flow at the hurdle rate and subtracts the initial investment.\n\n\
The internal rate of return is the discount rate that makes the net present value of a project exactly zero.\n\n\
Interest on debt is tax deductible, which creates a tax shield that lowers the after-tax cost of debt.";

struct Fx {
    _dir: tempfile::TempDir,
    db: Db,
    clock: FixedClock,
    course: String,
    chapter: String,
    topic: String,
}

fn fixture_at(path: Option<&std::path::Path>) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::new(dir.path().to_path_buf());
    paths.ensure().unwrap();
    let db = match path {
        Some(p) => Db::open(p, None).unwrap(),
        None => Db::open_in_memory().unwrap(),
    };
    let clock = FixedClock::new(400 * DAY_MS + 10 * 3_600_000);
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
    Fx { _dir: dir, db, clock, course, chapter, topic }
}

fn fixture() -> Fx {
    fixture_at(None)
}

fn mock() -> Provider {
    Provider::Mock(MockProvider::default())
}

fn round(fx: &Fx, types: &[&str]) -> String {
    let cfg = RoundConfig { question_count: 3, question_types: types.iter().map(|s| s.to_string()).collect(), ..Default::default() };
    rounds::create(&fx.db, &fx.clock, &fx.course, RoundInput { chapter_id: Some(fx.chapter.clone()), round_type: "definitions".into(), title: None, config: Some(cfg) }).unwrap()
}

async fn generate(fx: &Fx, round_id: &str, rid: &str) -> questions::GenerationOutcome {
    questions::generate_for_round(&fx.db, &fx.clock, mock(), round_id, None, rid, &CancelFlag::new()).await.unwrap()
}

fn rubric_text(fx: &Fx, question_id: &str) -> String {
    fx.db
        .with(|c| {
            let mut st = c.prepare("SELECT expected FROM rubric_item WHERE question_id = ?1 ORDER BY ordinal")?;
            let v: Vec<String> = st.query_map([question_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            Ok(v.join(" "))
        })
        .unwrap()
}

async fn submit(fx: &Fx, round_id: &str, q: &str, answer: &str, rid: &str) -> practice::PresentedQuestion {
    let input = SubmitInput { answer: answer.into(), choice_ids: vec![], i_dont_know: false, request_id: rid.into() };
    let a = practice::begin_submit(&fx.db, &fx.clock, round_id, q, &input).unwrap();
    practice::evaluate(&fx.db, &fx.clock, mock(), &a, &CancelFlag::new()).await.unwrap();
    practice::presented(&fx.db, round_id, q).unwrap()
}

fn topic_status(fx: &Fx) -> String {
    fx.db
        .with(|c| Ok(c.query_row("SELECT COALESCE((SELECT status FROM mastery_record WHERE subject_kind='topic' AND subject_id=?1), 'not_tested')", [&fx.topic], |r| r.get(0))?))
        .unwrap()
}

#[test]
fn rounds_require_a_confirmed_inventory() {
    let fx = fixture();
    let ch2 = chapter_create(&fx.db, &fx.clock, &fx.course, "Empty chapter").unwrap();
    let err = rounds::create(&fx.db, &fx.clock, &fx.course, RoundInput { chapter_id: Some(ch2), round_type: "definitions".into(), title: None, config: None }).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidInput);
    let ids = rounds::create_default_plan(&fx.db, &fx.clock, &fx.course, &fx.chapter).unwrap();
    assert_eq!(ids.len(), 6);
    assert_eq!(rounds::create_default_plan(&fx.db, &fx.clock, &fx.course, &fx.chapter).unwrap().len(), 0, "existing types are not duplicated");
}

#[tokio::test]
async fn generation_is_scoped_validated_and_idempotent() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    let out = generate(&fx, &r, "gen-1").await;
    assert!(out.created >= 1 && out.is_demo);
    let again = generate(&fx, &r, "gen-1").await;
    assert_eq!(again, out, "a retried request returns the stored outcome");
    let n: i64 = fx.db.with(|c| Ok(c.query_row("SELECT count(*) FROM question WHERE round_id = ?1", [&r], |x| x.get(0))?)).unwrap();
    assert_eq!(n as usize, out.created, "no duplicate records");
    // Every question cites supplied evidence and maps to the round's topic.
    let unsourced: i64 = fx
        .db
        .with(|c| Ok(c.query_row("SELECT count(*) FROM question q WHERE q.round_id = ?1 AND NOT EXISTS (SELECT 1 FROM question_source s WHERE s.question_id = q.id)", [&r], |x| x.get(0))?))
        .unwrap();
    assert_eq!(unsourced, 0);
    // A new request avoids exact duplicates of existing questions.
    let more = questions::generate_for_round(&fx.db, &fx.clock, mock(), &r, None, "gen-2", &CancelFlag::new()).await;
    if let Ok(m) = more {
        assert_eq!(m.created, 0, "the demo provider repeats itself; exact duplicates are dropped");
    }
}

#[tokio::test]
async fn t05_fabricated_sources_and_invalid_scores_are_rejected() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    let bad = Provider::Mock(MockProvider::with_failure(Some(InjectedFailure::InvalidOutput)));
    let out = questions::generate_for_round(&fx.db, &fx.clock, bad.clone(), &r, None, "gen-bad", &CancelFlag::new()).await.unwrap();
    assert!(out.rejected >= 1, "the question citing a fabricated chunk is rejected");
    let fabricated: i64 = fx.db.with(|c| Ok(c.query_row("SELECT count(*) FROM question_source WHERE chunk_id = 'fabricated'", [], |x| x.get(0))?)).unwrap();
    assert_eq!(fabricated, 0);

    // Grading output with awards above the rubric maximum is rejected: no grade, retryable.
    let s = practice::open(&fx.db, &fx.clock, &r).unwrap();
    let q = s.current.unwrap().question_id;
    let input = SubmitInput { answer: "cost of debt and equity".into(), choice_ids: vec![], i_dont_know: false, request_id: "sub-1".into() };
    let a = practice::begin_submit(&fx.db, &fx.clock, &r, &q, &input).unwrap();
    let err = practice::evaluate(&fx.db, &fx.clock, bad, &a, &CancelFlag::new()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::ProviderError);
    assert!(err.retryable);
    let (status, score, evals): (String, Option<f64>, i64) = fx
        .db
        .with(|c| Ok(c.query_row("SELECT status, score, (SELECT count(*) FROM evaluation WHERE attempt_id = ?1) FROM question_attempt WHERE id = ?1", [&a], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?)))?))
        .unwrap();
    assert_eq!((status.as_str(), score, evals), ("failed", None, 0), "errors never become zero grades");
    assert_eq!(topic_status(&fx), "not_tested");
    // Retry with a healthy provider grades the same attempt exactly once.
    practice::evaluate(&fx.db, &fx.clock, mock(), &a, &CancelFlag::new()).await.unwrap();
    practice::evaluate(&fx.db, &fx.clock, mock(), &a, &CancelFlag::new()).await.unwrap();
    let evals: i64 = fx.db.with(|c| Ok(c.query_row("SELECT count(*) FROM evaluation WHERE attempt_id = ?1", [&a], |x| x.get(0))?)).unwrap();
    assert_eq!(evals, 1, "evaluation retry is idempotent");
    // Same submit request id → same attempt.
    assert_eq!(practice::begin_submit(&fx.db, &fx.clock, &r, &q, &input).unwrap(), a);
}

#[tokio::test]
async fn answers_never_reach_the_renderer_before_submission() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-1").await;
    let s = practice::open(&fx.db, &fx.clock, &r).unwrap();
    let q = s.current.as_ref().unwrap();
    let json = serde_json::to_string(&s).unwrap();
    let expected = rubric_text(&fx, &q.question_id);
    assert!(!json.contains(&expected), "rubric text leaked before submission");
    assert!(q.result.is_none() && q.revealed.is_none());
    assert!(!json.contains("rubricResults") && !json.contains("correctChoiceIds") && !json.contains("rationale"));
    // MCQ: the correct option id is absent before submission.
    let r2 = round(&fx, &["mcq"]);
    generate(&fx, &r2, "gen-mcq").await;
    let s2 = practice::open(&fx.db, &fx.clock, &r2).unwrap();
    let json2 = serde_json::to_string(&s2.current.as_ref().unwrap()).unwrap();
    assert!(!json2.contains("correctChoiceIds"));
    // Explicit reveal exposes the answer and makes the attempt assisted.
    let q2 = s2.current.unwrap().question_id;
    let rev = practice::reveal(&fx.db, &fx.clock, &r2, &q2).unwrap();
    assert!(rev.revealed.as_ref().map(|r| !r.correct_choice_ids.is_empty()).unwrap_or(false));
}

#[tokio::test]
async fn t11_close_mid_round_resumes_exact_question_and_draft() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sqlite3");
    let (r, q2) = {
        let fx = fixture_at(Some(&path));
        let r = round(&fx, &["written"]);
        generate(&fx, &r, "gen-1").await;
        let s = practice::open(&fx.db, &fx.clock, &r).unwrap();
        let q1 = s.current.unwrap().question_id;
        let ans = rubric_text(&fx, &q1);
        submit(&fx, &r, &q1, &ans, "sub-1").await;
        let s = practice::next(&fx.db, &fx.clock, &r).unwrap();
        let q2 = s.current.expect("a second question").question_id;
        practice::save_draft(&fx.db, &fx.clock, &r, &q2, "half-written answer", &[]).unwrap();
        (r, q2)
    };
    // "Restart": reopen the database file.
    let db = Db::open(&path, None).unwrap();
    let clock = FixedClock::new(400 * DAY_MS + 12 * 3_600_000);
    let s = practice::open(&db, &clock, &r).unwrap();
    let cur = s.current.unwrap();
    assert_eq!(cur.question_id, q2);
    assert_eq!(cur.draft_answer, "half-written answer");
    assert_eq!(cur.state, "draft_answer");
    assert!(s.resumed);
    assert_eq!(s.round.attempted, 1);
}

#[tokio::test]
async fn t07_hint_followed_by_correct_answer_is_assisted() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-1").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    let h = practice::hint(&fx.db, &fx.clock, &r, &q).unwrap();
    assert!(h.hint_used && h.hint_text.is_some());
    let ans = rubric_text(&fx, &q);
    let p = submit(&fx, &r, &q, &ans, "sub-1").await;
    let res = p.result.unwrap();
    assert_eq!(res.attempt.attempt_type, "hinted");
    assert!(!res.attempt.independent);
    assert_eq!(topic_status(&fx), "not_tested", "assisted answers never promote");
    let items = revision::list(&fx.db, &RevisionFilter { course_id: Some(fx.course.clone()), ..Default::default() }).unwrap();
    assert!(items.iter().any(|i| i.reason == "guided"), "a guided attempt schedules a review");
}

#[tokio::test]
async fn t08_partial_then_independent_full_keeps_both_and_mastery_needs_another_day() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-1").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    let first_word = rubric_text(&fx, &q).split_whitespace().take(3).collect::<Vec<_>>().join(" ");
    let p1 = submit(&fx, &r, &q, &first_word, "sub-1").await;
    let s1 = p1.result.as_ref().unwrap().attempt.score.unwrap();
    assert!(s1 < p1.max_points);
    assert_eq!(p1.result.unwrap().attempt.attempt_type, "first_independent");
    // Try again right after feedback = immediate correction (not independent).
    practice::try_again(&fx.db, &fx.clock, &r, &q).unwrap();
    let ans = rubric_text(&fx, &q);
    let p2 = submit(&fx, &r, &q, &ans, "sub-2").await;
    assert_eq!(p2.result.as_ref().unwrap().attempt.attempt_type, "immediate_correction");
    // Later, an independent retest of the same question.
    fx.clock.advance_s(3 * 3600);
    practice::try_again(&fx.db, &fx.clock, &r, &q).unwrap();
    fx.db.with(|c| Ok(c.execute("UPDATE round_item SET correction = 0 WHERE question_id = ?1", [&q])?)).unwrap();
    let p3 = submit(&fx, &r, &q, &ans, "sub-3").await;
    let res = p3.result.unwrap();
    assert_eq!(res.attempt.attempt_type, "independent_retest");
    assert_eq!(res.attempt.score, Some(p3.max_points));
    let history = practice::history(&fx.db, &q).unwrap();
    assert_eq!(history.len(), 3, "original, corrected and retest attempts are all kept");
    assert_eq!(topic_status(&fx), "mastered_revisit", "same day: pass, but not yet mastered");
    // Another day, ≥24 h later: independent pass → mastered.
    fx.clock.advance_s(30 * 3600);
    practice::try_again(&fx.db, &fx.clock, &r, &q).unwrap();
    fx.db.with(|c| Ok(c.execute("UPDATE round_item SET correction = 0 WHERE question_id = ?1", [&q])?)).unwrap();
    let p4 = submit(&fx, &r, &q, &ans, "sub-4").await;
    assert_eq!(p4.result.unwrap().attempt.attempt_type, "delayed_independent_retest");
    assert_eq!(topic_status(&fx), "mastered");
}

#[tokio::test]
async fn t09_manual_flag_survives_mastery_and_i_dont_know_records_zero() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-1").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    assert!(revision::set_flag(&fx.db, &fx.clock, &q, true, None).unwrap());
    let ans = rubric_text(&fx, &q);
    submit(&fx, &r, &q, &ans, "sub-1").await;
    fx.clock.advance_s(30 * 3600);
    practice::try_again(&fx.db, &fx.clock, &r, &q).unwrap();
    fx.db.with(|c| Ok(c.execute("UPDATE round_item SET correction = 0 WHERE question_id = ?1", [&q])?)).unwrap();
    let p = submit(&fx, &r, &q, &ans, "sub-2").await;
    assert_eq!(topic_status(&fx), "mastered");
    assert!(p.flagged, "the manual flag stays until resolved");
    let manual = revision::list(&fx.db, &RevisionFilter { course_id: Some(fx.course.clone()), manual_only: true, ..Default::default() }).unwrap();
    assert_eq!(manual.len(), 1);

    // I don't know: an attempted zero (independent evidence) → relearn + incorrect item.
    let s = practice::next(&fx.db, &fx.clock, &r).unwrap();
    let q2 = s.current.unwrap().question_id;
    let input = SubmitInput { answer: String::new(), choice_ids: vec![], i_dont_know: true, request_id: "idk-1".into() };
    let a = practice::begin_submit(&fx.db, &fx.clock, &r, &q2, &input).unwrap();
    practice::evaluate(&fx.db, &fx.clock, mock(), &a, &CancelFlag::new()).await.unwrap();
    let p = practice::presented(&fx.db, &r, &q2).unwrap();
    let res = p.result.unwrap();
    assert_eq!((res.attempt.attempt_type.as_str(), res.attempt.score), ("i_dont_know", Some(0.0)));
    assert!(!res.evaluation.correct_answer.is_empty(), "the correct answer is shown after I don't know");
}

#[tokio::test]
async fn mcq_is_graded_locally_with_a_recorded_shuffle() {
    let fx = fixture();
    let r = round(&fx, &["mcq"]);
    generate(&fx, &r, "gen-1").await;
    let s = practice::open(&fx.db, &fx.clock, &r).unwrap();
    let q = s.current.unwrap();
    assert_eq!(q.qtype, "mcq");
    let order: Option<String> = fx.db.with(|c| Ok(c.query_row("SELECT choice_order_json FROM round_item WHERE question_id = ?1", [&q.question_id], |x| x.get(0))?)).unwrap();
    assert!(order.is_some(), "the shuffle order is recorded");
    // Re-opening keeps the same order (deterministic per presentation).
    let again = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap();
    assert_eq!(q.choices.iter().map(|c| c.id.clone()).collect::<Vec<_>>(), again.choices.iter().map(|c| c.id.clone()).collect::<Vec<_>>());
    let correct: String = fx.db.with(|c| Ok(c.query_row("SELECT correct_choice_ids_json FROM question WHERE id = ?1", [&q.question_id], |x| x.get(0))?)).unwrap();
    let correct: Vec<String> = serde_json::from_str(&correct).unwrap();
    let input = SubmitInput { answer: String::new(), choice_ids: correct.clone(), i_dont_know: false, request_id: "m-1".into() };
    let a = practice::begin_submit(&fx.db, &fx.clock, &r, &q.question_id, &input).unwrap();
    practice::evaluate(&fx.db, &fx.clock, mock(), &a, &CancelFlag::new()).await.unwrap();
    let p = practice::presented(&fx.db, &r, &q.question_id).unwrap();
    let res = p.result.unwrap();
    assert_eq!(res.attempt.score, Some(p.max_points));
    assert_eq!(res.evaluation.provider, "local");
    assert_eq!(res.evaluation.correct_choice_ids, correct);
}

#[tokio::test]
async fn dispute_appends_correction_and_follow_up_is_assisted() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-1").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    let p = submit(&fx, &r, &q, "something unrelated entirely", "sub-1").await;
    let res = p.result.unwrap();
    assert_eq!(res.attempt.score, Some(0.0));
    assert_eq!(topic_status(&fx), "relearn");
    let overrides = res
        .evaluation
        .rubric_results
        .iter()
        .map(|r| crate::services::mastery::RubricOverride { rubric_item_id: r.rubric_item_id.clone(), points: r.points })
        .collect();
    practice::dispute(&fx.db, &fx.clock, &res.attempt.id, practice::DisputeInput { reason: "Paraphrased correctly".into(), rubric_overrides: overrides }).unwrap();
    let p = practice::presented(&fx.db, &r, &q).unwrap();
    let res2 = p.result.unwrap();
    assert_eq!(res2.attempt.score, Some(0.0), "the original grade stays visible");
    assert_eq!(res2.attempt.corrected_score, Some(p.max_points));
    assert_eq!(topic_status(&fx), "mastered_revisit", "mastery uses the corrected score");
    // Bad corrections are rejected.
    let bad = practice::dispute(
        &fx.db,
        &fx.clock,
        &res.attempt.id,
        practice::DisputeInput { reason: "x".into(), rubric_overrides: vec![crate::services::mastery::RubricOverride { rubric_item_id: res.evaluation.rubric_results[0].rubric_item_id.clone(), points: 99.0 }] },
    );
    assert!(bad.is_err());

    // Follow-up on a partially answered question becomes an assisted item answered next.
    let s = practice::next(&fx.db, &fx.clock, &r).unwrap();
    let q2 = s.current.unwrap().question_id;
    let part = rubric_text(&fx, &q2).split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    let p2 = submit(&fx, &r, &q2, &part, "sub-2").await;
    if p2.result.as_ref().unwrap().evaluation.rubric_results.iter().any(|x| x.verdict != "awarded") {
        let s = practice::follow_up(&fx.db, &fx.clock, &r, &q2).unwrap();
        let f = s.current.unwrap();
        assert_eq!(f.follow_up_of.as_deref(), Some(q2.as_str()));
        let ans = rubric_text(&fx, &f.question_id);
        let pf = submit(&fx, &r, &f.question_id, &ans, "sub-f").await;
        assert_eq!(pf.result.unwrap().attempt.attempt_type, "immediate_correction");
        let rs = rounds::get(&fx.db, &r).unwrap();
        assert!(rs.total >= 2, "follow-ups are not counted as primary questions");
    }
}

#[tokio::test]
async fn review_round_re_presents_flagged_questions_and_mixed_round_targets_weak_topics() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-1").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    submit(&fx, &r, &q, "nothing relevant", "sub-1").await;
    revision::set_flag(&fx.db, &fx.clock, &q, true, None).unwrap();
    let items = revision::list(&fx.db, &RevisionFilter { course_id: Some(fx.course.clone()), ..Default::default() }).unwrap();
    let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    let review = rounds::create_review(&fx.db, &fx.clock, &fx.course, &ids).unwrap();
    let s = practice::open(&fx.db, &fx.clock, &review).unwrap();
    assert_eq!(s.current.unwrap().question_id, q);
    // Retest in the review round, an hour later: an independent retest of the same question.
    fx.clock.advance_s(3600);
    let ans = rubric_text(&fx, &q);
    let p = submit(&fx, &review, &q, &ans, "sub-2").await;
    assert_eq!(p.result.unwrap().attempt.attempt_type, "independent_retest");
    // The earlier relearn result had already put the topic in the weak set; now it's passing.
    let weak = rounds::create_mixed_weak(&fx.db, &fx.clock, &fx.course);
    assert!(weak.is_err(), "no weak topics remain after the passing retest");
    let w = revision::workload(&fx.db, Some(&fx.course), fx.clock.now_ms() + 10 * DAY_MS).unwrap();
    assert!(w.open_items >= 1);
}

#[tokio::test]
async fn permanent_course_delete_removes_practice_records() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-1").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    submit(&fx, &r, &q, "an answer", "sub-1").await;
    revision::set_flag(&fx.db, &fx.clock, &q, true, None).unwrap();
    crate::services::courses::course_delete_permanently(&fx.db, &fx.course, "FIN301").unwrap();
    let left: i64 = fx
        .db
        .with(|c| Ok(c.query_row("SELECT (SELECT count(*) FROM round_item) + (SELECT count(*) FROM question_attempt) + (SELECT count(*) FROM revision_item) + (SELECT count(*) FROM mastery_record)", [], |x| x.get(0))?))
        .unwrap();
    assert_eq!(left, 0);
}

/// Review M1: an attempt the user cancelled must never be graded into mastery — neither
/// by an explicit retry nor by a provider response that lands after the cancel — and
/// the newer attempt B must be unaffected.
#[tokio::test]
async fn cancelled_attempt_is_never_graded_and_does_not_touch_the_new_attempt() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-m1").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    let input_a = SubmitInput { answer: "cost of debt and equity weighted at market value".into(), choice_ids: vec![], i_dont_know: false, request_id: "m1-a".into() };
    let a = practice::begin_submit(&fx.db, &fx.clock, &r, &q, &input_a).unwrap();
    // The grader starts on A (captured here), then the user cancels and resubmits.
    let late = practice::prepare_late_grade_for_test(&fx.db, &a).unwrap();
    practice::cancel_pending(&fx.db, &fx.clock, &a).unwrap();
    let input_b = SubmitInput { answer: "something different".into(), choice_ids: vec![], i_dont_know: false, request_id: "m1-b".into() };
    let b = practice::begin_submit(&fx.db, &fx.clock, &r, &q, &input_b).unwrap();
    assert_ne!(a, b);

    // 1. Explicit retry of the withdrawn attempt is refused.
    let err = practice::evaluate(&fx.db, &fx.clock, mock(), &a, &CancelFlag::new()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    // 2. A provider response for A landing late is refused too.
    let err = practice::commit_late_grade_for_test(&fx.db, &fx.clock, &a, late).unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);

    let (status_a, evals_a): (String, i64) = fx
        .db
        .with(|c| Ok(c.query_row("SELECT status, (SELECT count(*) FROM evaluation WHERE attempt_id = ?1) FROM question_attempt WHERE id = ?1", [&a], |x| Ok((x.get(0)?, x.get(1)?)))?))
        .unwrap();
    assert_eq!((status_a.as_str(), evals_a), ("cancelled", 0));
    let (item_state, current): (String, Option<String>) = fx
        .db
        .with(|c| Ok(c.query_row("SELECT state, current_attempt_id FROM round_item WHERE round_id = ?1 AND question_id = ?2", [&r, &q], |x| Ok((x.get(0)?, x.get(1)?)))?))
        .unwrap();
    assert_eq!(item_state, "evaluating", "B is still being graded");
    assert_eq!(current.as_deref(), Some(b.as_str()));
    assert_eq!(topic_status(&fx), "not_tested", "a withdrawn answer is not mastery evidence");

    // B grades normally.
    practice::evaluate(&fx.db, &fx.clock, mock(), &b, &CancelFlag::new()).await.unwrap();
    let st: String = fx.db.with(|c| Ok(c.query_row("SELECT status FROM question_attempt WHERE id = ?1", [&b], |x| x.get(0))?)).unwrap();
    assert_eq!(st, "evaluated");
}

fn draft_answer(fx: &Fx, q: &str) -> Result<crate::services::cheatsheets::CheatDraft, crate::error::AppError> {
    crate::services::cheatsheets::draft_from_source(
        &fx.db,
        &crate::services::cheatsheets::DraftSource::Question { course_id: fx.course.clone(), question_id: q.into(), attempt_id: None, mode: "with_answer".into() },
    )
}

/// Review M2: "Reveal the answer and save it now" must work — reveal sets the round
/// item's flag (the single source of truth) and the attempt then counts as assisted.
#[tokio::test]
async fn reveal_then_add_to_cheat_sheet_returns_the_answer() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-m2").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    assert_eq!(draft_answer(&fx, &q).unwrap_err().code, ErrorCode::PermissionDenied, "no answer before submit or reveal");
    practice::reveal(&fx.db, &fx.clock, &r, &q).unwrap();
    let d = draft_answer(&fx, &q).expect("revealed answer is available for the cheat sheet");
    assert!(!d.body_html.is_empty());
    // The attempt after a reveal is assisted.
    let input = SubmitInput { answer: "cost of debt and equity".into(), choice_ids: vec![], i_dont_know: false, request_id: "m2-sub".into() };
    let a = practice::begin_submit(&fx.db, &fx.clock, &r, &q, &input).unwrap();
    let independent: i64 = fx.db.with(|c| Ok(c.query_row("SELECT independent FROM question_attempt WHERE id = ?1", [&a], |x| x.get(0))?)).unwrap();
    assert_eq!(independent, 0);
}

/// Review M3: while a retest of a previously answered question is open and unanswered,
/// the cheat-sheet paths must not show the answer (it would make the retest assisted
/// without recording it). After an explicit reveal it is allowed and assisted.
#[tokio::test]
async fn open_retest_hides_the_answer_until_explicitly_revealed() {
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-m3").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    submit(&fx, &r, &q, "cost of debt and equity at market value", "m3-first").await;
    let first: String = fx.db.with(|c| Ok(c.query_row("SELECT id FROM question_attempt WHERE request_id = 'm3-first'", [], |x| x.get(0))?)).unwrap();
    assert!(draft_answer(&fx, &q).is_ok(), "after an answered round with nothing open, the answer is fine to save");

    // A week later the question is re-presented in a review round.
    fx.clock.advance_s(7 * 86_400);
    let item: String = crate::domain::clock::new_id();
    fx.db
        .with(|c| {
            c.execute(
                "INSERT INTO revision_item(id, course_id, question_id, origin, reason, created_at, updated_at) VALUES (?1, ?2, ?3, 'manual', 'flagged', 0, 0)",
                rusqlite::params![item, fx.course, q],
            )?;
            Ok(())
        })
        .unwrap();
    let review = rounds::create_review(&fx.db, &fx.clock, &fx.course, &[item]).unwrap();
    practice::open(&fx.db, &fx.clock, &review).unwrap();

    assert_eq!(draft_answer(&fx, &q).unwrap_err().code, ErrorCode::PermissionDenied, "open retest: no answer via the question path");
    let fb = crate::services::cheatsheets::draft_from_source(&fx.db, &crate::services::cheatsheets::DraftSource::Feedback { course_id: fx.course.clone(), attempt_id: first.clone() });
    assert_eq!(fb.unwrap_err().code, ErrorCode::PermissionDenied, "open retest: no answer via the old attempt's feedback");

    practice::reveal(&fx.db, &fx.clock, &review, &q).unwrap();
    assert!(draft_answer(&fx, &q).is_ok());
    let input = SubmitInput { answer: "cost of debt and equity".into(), choice_ids: vec![], i_dont_know: false, request_id: "m3-retest".into() };
    let a = practice::begin_submit(&fx.db, &fx.clock, &review, &q, &input).unwrap();
    let independent: i64 = fx.db.with(|c| Ok(c.query_row("SELECT independent FROM question_attempt WHERE id = ?1", [&a], |x| x.get(0))?)).unwrap();
    assert_eq!(independent, 0, "a revealed retest is assisted");
}

/// Review L1: a second dispute that sends only some rubric items keeps earlier
/// corrections for the items it omits (it never silently reverts to the AI's awards).
#[tokio::test]
async fn partial_second_dispute_keeps_earlier_corrections() {
    use crate::services::mastery::RubricOverride;
    let fx = fixture();
    let r = round(&fx, &["written"]);
    generate(&fx, &r, "gen-l1").await;
    let q = practice::open(&fx.db, &fx.clock, &r).unwrap().current.unwrap().question_id;
    let all_rubric = rubric_text(&fx, &q);
    submit(&fx, &r, &q, &all_rubric, "l1-sub").await;
    let a: String = fx.db.with(|c| Ok(c.query_row("SELECT id FROM question_attempt WHERE request_id = 'l1-sub'", [], |x| x.get(0))?)).unwrap();
    let items: Vec<(String, f64)> = fx
        .db
        .with(|c| {
            let mut st = c.prepare("SELECT id, points FROM rubric_item WHERE question_id = ?1 ORDER BY ordinal")?;
            let v = st.query_map([&q], |x| Ok((x.get(0)?, x.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
            Ok(v)
        })
        .unwrap();
    assert!(items.len() >= 2, "need two rubric items");
    let (i0, i1) = (items[0].0.clone(), items[1].0.clone());
    practice::dispute(&fx.db, &fx.clock, &a, practice::DisputeInput { reason: "item 1 was not covered".into(), rubric_overrides: vec![RubricOverride { rubric_item_id: i0.clone(), points: 0.0 }] }).unwrap();
    fx.clock.advance_s(60);
    practice::dispute(&fx.db, &fx.clock, &a, practice::DisputeInput { reason: "item 2 neither".into(), rubric_overrides: vec![RubricOverride { rubric_item_id: i1.clone(), points: 0.0 }] }).unwrap();
    let latest: String = fx
        .db
        .with(|c| Ok(c.query_row("SELECT rubric_overrides_json FROM grade_override WHERE attempt_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 1", [&a], |x| x.get(0))?))
        .unwrap();
    let ov: Vec<RubricOverride> = serde_json::from_str(&latest).unwrap();
    let pts = |id: &str| ov.iter().find(|o| o.rubric_item_id == id).map(|o| o.points);
    assert_eq!(pts(&i0), Some(0.0), "the first correction survives the second dispute");
    assert_eq!(pts(&i1), Some(0.0));
    let new_score: f64 = fx
        .db
        .with(|c| Ok(c.query_row("SELECT new_score FROM grade_override WHERE attempt_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 1", [&a], |x| x.get(0))?))
        .unwrap();
    let max_rest: f64 = items.iter().skip(2).map(|x| x.1).sum();
    assert!(new_score <= max_rest + 1e-9, "score excludes both corrected items: {new_score} > {max_rest}");
}
