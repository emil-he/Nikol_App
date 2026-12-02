//! DEV TOOLING ONLY: seed a scratch StudySpace data directory with a SYNTHETIC course
//! through the real services (course, chapters, confirmed topics, imported Markdown
//! lecture → chunks + FTS). Used for live/manual verification without touching real data.
//!
//! Run (after the app has started once on that dir so settings exist):
//!   cargo run --example dev_seed_course -- <data_dir>

use std::path::PathBuf;
use studyspace_lib::domain::clock::SystemClock;
use studyspace_lib::persistence::db::Db;
use studyspace_lib::services::{courses, documents};
use studyspace_lib::state::AppPaths;

const LECTURE: &str = r#"# Lecture 5 — Capital budgeting (synthetic course material)

## Net present value (NPV)
The net present value of a project is the present value of its expected future cash flows,
discounted at the project's cost of capital, minus the initial investment. The NPV rule says:
accept a project if its NPV is positive, because it increases shareholder value.

## Internal rate of return (IRR)
The internal rate of return is the discount rate at which a project's NPV equals zero.
The IRR rule says: accept a project if its IRR exceeds the cost of capital.

## When NPV and IRR conflict
For mutually exclusive projects, NPV and IRR can rank projects differently when the projects
differ in scale or in the timing of their cash flows. In that case, the NPV rule should be
used, because it measures the value created in currency units rather than as a percentage.
IRR can also be misleading when cash flows change sign more than once, because a project may
then have multiple IRRs.

## Payback period
The payback period is the time needed for cumulative cash flows to recover the initial
investment. It ignores the time value of money and all cash flows after the payback date.
"#;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("usage: dev_seed_course <data_dir>"));
    let paths = AppPaths::new(dir);
    paths.ensure().unwrap();
    let db = Db::open(&paths.db_path, Some(&paths.backups_dir)).unwrap();
    let clock = SystemClock;
    let course = courses::course_create(
        &db,
        &clock,
        courses::CourseInput {
            semester_id: None,
            code: "FIN 301".into(),
            title: "Corporate Finance (synthetic test course)".into(),
            professor: None,
            color: Some("ink".into()),
            instructions: Some("Use the lecture's terminology.".into()),
            target_grade: None,
            study_hour_target_s: None,
            exam_format: Some("Written answers, closed book".into()),
            source_policy: Some("strict".into()),
        },
    )
    .unwrap();
    let ch = courses::chapter_create(&db, &clock, &course.id, "Lecture 5 — Capital budgeting").unwrap();
    for (title, kind) in [
        ("Net present value — definition and rule", "definition"),
        ("Internal rate of return — definition and rule", "definition"),
        ("NPV vs IRR for mutually exclusive projects", "comparison"),
        ("Payback period and its limitations", "definition"),
    ] {
        courses::topic_create(
            &db,
            &clock,
            &course.id,
            courses::TopicInput {
                chapter_id: Some(ch.clone()),
                title: title.into(),
                concept_type: Some(kind.into()),
                scope: None,
                difficulty: None,
                expected_minutes: None,
                notes: None,
                inventory_status: None,
            },
            "manual",
        )
        .unwrap();
    }
    let out = documents::import_bytes(
        &db,
        &clock,
        &paths,
        &course.id,
        "lecture-05-capital-budgeting.md",
        LECTURE.as_bytes(),
        documents::ImportOptions {
            category: Some("lecture_slides".into()),
            examinable: Some(true),
            chapter_id: Some(ch.clone()),
            replaces_document_id: None,
        },
    )
    .unwrap();
    println!("seeded course {} ({}), document {} [{}]", course.code, course.id, out.display_name, out.outcome);
}
