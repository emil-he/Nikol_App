//! Performance check with a large synthetic dataset (spec §17).
//!
//! Not part of the normal suite. Run explicitly (release mode gives realistic numbers):
//!   cargo test --release --test perf -- --ignored --nocapture perf
//!
//! Seeds 10 courses, 100 chapters, 400 topics, 1,000 questions, 10,000 graded
//! attempts, 5,000 saved sessions, 5,000 document chunks (+FTS), 100 revision
//! items and 100 study tasks, then times the main read paths and a planner
//! preview. Prints measured milliseconds; asserts a generous ceiling so a
//! pathological regression fails loudly.

use rusqlite::params;
use std::time::Instant;
use studyspace_lib::domain::clock::FixedClock;
use studyspace_lib::persistence::db::Db;
use studyspace_lib::services::{courses, documents, learning_analytics, planner, revision, settings, time_analytics};

const DAY: i64 = 86_400_000;
const NOW: i64 = 1_796_256_000_000; // 2026-12-01T00:00:00Z (a Tuesday)

fn seed(db: &Db) {
    let clock = FixedClock::new(NOW);
    settings::ensure(db, &clock, "UTC").unwrap();
    db.tx(|tx| {
        tx.execute(
            "INSERT INTO semester(id, label, start_date, end_date, created_at, updated_at) VALUES ('sem', 'Fall 2026', '2026-08-01', '2026-12-31', 0, 0)",
            [],
        )?;
        tx.execute(
            "INSERT INTO availability_rule(id, kind, label, weekdays, start_minute, end_minute, timezone, created_at, updated_at)
             VALUES ('w', 'study_window', '', 127, 540, 1260, 'UTC', 0, 0)",
            [],
        )?;
        tx.execute(
            "INSERT INTO availability_rule(id, kind, label, weekdays, start_minute, end_minute, timezone, created_at, updated_at)
             VALUES ('s', 'sleep', '', 127, 1380, 420, 'UTC', 0, 0)",
            [],
        )?;
        let colors = ["ink", "sky", "lagoon", "pine", "moss", "ochre", "clay", "rose", "plum", "slate"];
        let words = ["capital", "budget", "present", "value", "risk", "return", "equity", "debt", "market", "option", "contract", "offer", "statistic", "variance", "regression"];
        let mut q = 0;
        for ci in 0..10 {
            let cid = format!("c{ci}");
            tx.execute(
                "INSERT INTO course(id, semester_id, code, title, color, created_at, updated_at) VALUES (?1, 'sem', ?2, ?3, ?4, 0, 0)",
                params![cid, format!("C{ci:03}"), format!("Course {ci}"), colors[ci]],
            )?;
            tx.execute("INSERT INTO cheat_sheet(id, course_id, title, created_at, updated_at) VALUES (?1, ?2, 'Sheet', 0, 0)", params![format!("sh{ci}"), cid])?;
            tx.execute(
                "INSERT INTO assessment(id, course_id, title, kind, due_at, timezone, weight, created_at, updated_at) VALUES (?1, ?2, 'Final', 'final', ?3, 'UTC', 40, 0, 0)",
                params![format!("as{ci}"), cid, NOW + (10 + ci as i64) * DAY],
            )?;
            // Documents: one version per course, 500 chunks each (5,000 total).
            let vid = format!("v{ci}");
            tx.execute(
                "INSERT INTO document(id, course_id, display_name, category, examinable, active_version_id, created_at, updated_at) VALUES (?1, ?2, 'Slides', 'lecture_slides', 1, ?3, 0, 0)",
                params![format!("d{ci}"), cid, vid],
            )?;
            tx.execute(
                "INSERT INTO document_version(id, document_id, course_id, version_no, content_hash, original_filename, media_type, size_bytes, managed_path, page_count, extraction_status, imported_at)
                 VALUES (?1, ?2, ?3, 1, ?4, 'slides.pdf', 'application/pdf', 1000, NULL, 500, 'ready', 0)",
                params![vid, format!("d{ci}"), cid, format!("hash{ci}")],
            )?;
            for k in 0..500 {
                let text = (0..120).map(|w| words[(k * 7 + w * 3 + ci) % words.len()]).collect::<Vec<_>>().join(" ");
                let chunk = format!("k{ci}-{k}");
                tx.execute(
                    "INSERT INTO document_chunk(id, version_id, course_id, page_index, display_label, ordinal, text, char_start, char_end, token_estimate)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, 0, ?7, 200)",
                    params![chunk, vid, cid, k as i64, (k + 1).to_string(), text, text.len() as i64],
                )?;
                tx.execute("INSERT INTO chunk_fts(text, chunk_id, course_id, version_id) VALUES (?1, ?2, ?3, ?4)", params![text, chunk, cid, vid])?;
            }
            for chi in 0..10 {
                let ch = format!("ch{ci}-{chi}");
                tx.execute(
                    "INSERT INTO chapter(id, course_id, name, sort_order, reading_state, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 0, 0)",
                    params![ch, cid, format!("Chapter {chi}"), chi as i64, if chi < 4 { "read" } else { "unread" }],
                )?;
                for ti in 0..4 {
                    let t = format!("t{ci}-{chi}-{ti}");
                    tx.execute(
                        "INSERT INTO topic(id, course_id, chapter_id, title, concept_type, inventory_status, sort_order, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, 'definition', 'confirmed', ?5, 0, 0)",
                        params![t, cid, ch, format!("Topic {chi}.{ti}"), ti as i64],
                    )?;
                    if (chi + ti) % 2 == 0 {
                        let st = ["relearn", "redo", "mastered_revisit", "mastered"][(chi + ti) % 4];
                        tx.execute(
                            "INSERT INTO mastery_record(subject_kind, subject_id, course_id, status, updated_at) VALUES ('topic', ?1, ?2, ?3, 0)",
                            params![t, cid, st],
                        )?;
                    }
                    if ti < 1 {
                        tx.execute(
                            "INSERT INTO revision_item(id, course_id, topic_id, origin, reason, due_at, created_at, updated_at) VALUES (?1, ?2, ?3, 'automatic', 'partial', ?4, 0, 0)",
                            params![format!("ri{ci}-{chi}"), cid, t, NOW + ((chi as i64) % 5) * DAY],
                        )?;
                    }
                }
                // 10 questions per chapter (1,000 total), each with 10 attempts (10,000 total).
                for qi in 0..10 {
                    let qid = format!("q{q}");
                    q += 1;
                    let topic = format!("t{ci}-{chi}-{}", qi % 4);
                    tx.execute(
                        "INSERT INTO question(id, course_id, text, normalized_text, qtype, max_points, origin, created_at) VALUES (?1, ?2, ?3, ?3, 'written', 4, 'manual', 0)",
                        params![qid, cid, format!("Question {qid}?")],
                    )?;
                    tx.execute("INSERT INTO question_topic(question_id, topic_id) VALUES (?1, ?2)", params![qid, topic])?;
                    tx.execute(
                        "INSERT INTO rubric_item(id, question_id, ordinal, expected, points, topic_id) VALUES (?1, ?2, 0, 'Expected', 4, ?3)",
                        params![format!("r{qid}"), qid, topic],
                    )?;
                    for ai in 0..10 {
                        let at = NOW - (90 - (ai as i64) * 8) * DAY;
                        tx.execute(
                            "INSERT INTO question_attempt(id, question_id, course_id, attempt_type, independent, answer_text, submitted_at, status, score, max_points, request_id)
                             VALUES (?1, ?2, ?3, ?4, ?5, 'answer', ?6, 'evaluated', ?7, 4, ?1)",
                            params![
                                format!("a{qid}-{ai}"),
                                qid,
                                cid,
                                if ai == 0 { "first_independent" } else if ai % 3 == 0 { "hinted" } else { "independent_retest" },
                                (ai % 3 != 0 || ai == 0) as i64,
                                at,
                                ((ai % 5) as f64).min(4.0)
                            ],
                        )?;
                    }
                }
            }
            // 10 study tasks per course due within two weeks (100 total).
            for ti in 0..10 {
                tx.execute(
                    "INSERT INTO study_task(id, course_id, title, task_type, estimate_s, remaining_s, deadline_at, status, created_at, updated_at)
                     VALUES (?1, ?2, ?3, 'active_recall', 5400, 5400, ?4, 'ready', 0, 0)",
                    params![format!("task{ci}-{ti}"), cid, format!("Course {ci} task {ti}"), NOW + (3 + ti as i64) * DAY],
                )?;
            }
        }
        // 5,000 saved sessions over the past ~150 days.
        for si in 0..5000 {
            let start = NOW - 150 * DAY + (si as i64) * (150 * DAY / 5000);
            let dur = 1800 + (si % 7) as i64 * 600;
            let cid = if si % 11 == 0 { None } else { Some(format!("c{}", si % 10)) };
            tx.execute(
                "INSERT INTO study_session(id, title, course_id, activity, state, origin, timezone, started_at, ended_at, duration_s, created_at, updated_at)
                 VALUES (?1, 'Study', ?2, 'reading', 'saved', 'timer', 'UTC', ?3, ?4, ?5, 0, 0)",
                params![format!("s{si}"), cid, start, start + dur * 1000, dur],
            )?;
        }
        Ok(())
    })
    .unwrap();
    // Two-week planning horizon.
    let mut s = settings::get(db).unwrap();
    s.preferences.schedule.horizon_days = 14;
    settings::update(
        db,
        &clock,
        settings::SettingsPatch { profile_name: None, timezone: None, theme: None, week_start: None, landing_page: None, preferences: Some(s.preferences) },
    )
    .unwrap();
}

fn time<T>(label: &str, results: &mut Vec<(String, f64)>, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let out = f();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("PERF {label:<40} {ms:>9.1} ms");
    results.push((label.to_string(), ms));
    out
}

#[test]
#[ignore = "performance check; run with --ignored perf"]
fn perf_large_dataset() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("perf.sqlite3"), None).unwrap();
    let seed_t = Instant::now();
    seed(&db);
    println!("PERF {:<40} {:>9.1} ms", "seed (not a target)", seed_t.elapsed().as_secs_f64() * 1000.0);
    let clock = FixedClock::new(NOW);
    let mut r = Vec::new();

    let list = time("course_list", &mut r, || courses::course_list(&db, true, NOW).unwrap());
    assert_eq!(list.len(), 10);
    time("chapter_list (1 course)", &mut r, || courses::chapter_list(&db, "c3", false).unwrap());
    time("topic_list (1 course)", &mut r, || courses::topic_list(&db, "c3", None).unwrap());
    let spec = |kind: &str| time_analytics::RangeSpec {
        kind: kind.into(),
        anchor: Some("2026-11-15".into()),
        start: None,
        end: None,
        semester_id: Some("sem".into()),
        include_archived: true,
        course_id: None,
    };
    time("time_analytics month", &mut r, || time_analytics::time_analytics(&db, &clock, spec("month")).unwrap());
    time("time_analytics semester", &mut r, || time_analytics::time_analytics(&db, &clock, spec("semester")).unwrap());
    time("time history month", &mut r, || time_analytics::history(&db, &clock, spec("month")).unwrap());
    time("learning analytics (global)", &mut r, || learning_analytics::learning(&db, None, NOW).unwrap());
    time("learning analytics (1 course)", &mut r, || learning_analytics::learning(&db, Some("c3"), NOW).unwrap());
    time("revision list (all)", &mut r, || {
        revision::list(
            &db,
            &revision::RevisionFilter { course_id: None, chapter_id: None, topic_id: None, round_id: None, status: None, due_before: None, manual_only: false, include_resolved: false },
        )
        .unwrap()
    });
    time("FTS search (1 course)", &mut r, || {
        documents::search(&db, "c3", "present value risk", &documents::SearchOptions { limit: 12, examinable_only: false, chapter_id: None }).unwrap()
    });
    let preview = time("planner preview (14 days, 100 tasks)", &mut r, || planner::preview(&db, &clock, "perf").unwrap());
    println!("PERF planner proposed blocks: {}", preview.proposal.len());

    for (label, ms) in &r {
        assert!(*ms < 5_000.0, "{label} took {ms:.0} ms — pathological regression");
    }
}
