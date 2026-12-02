//! Phase 9 safety checks (spec §14, §16, T28):
//! * status DTOs that reach the renderer never carry tokens or secrets;
//! * a write that fails part-way leaves no partial records, across services;
//! * a process killed in the middle of a migration or write leaves a database
//!   that reopens cleanly at a consistent version.

use rusqlite::Connection;
use std::sync::Arc;
use studyspace_lib::domain::clock::{FixedClock, SharedClock};
use studyspace_lib::error::{AppError, AppResult};
use studyspace_lib::persistence::db::{latest_schema_version, Db, MIGRATIONS};
use studyspace_lib::platform::keychain::{MemoryStore, SecretStore};
use studyspace_lib::providers::google::GoogleEndpoints;
use studyspace_lib::services::{ai_connection, calendar_sync::CalendarService, courses, planning_revision, settings};

/// Keys that must never appear in anything serialized for the renderer.
const FORBIDDEN: &[&str] = &["token", "refresh", "access", "password", "verifier", "secret", "clientid", "hostid", "vaultref", "authorization", "bearer"];
/// Explicitly allowed boolean/derived fields whose names contain a forbidden fragment.
const ALLOWED: &[&str] = &["hasclientsecret", "clientidhint"];

fn assert_no_secret_keys(v: &serde_json::Value, path: &str) {
    match v {
        serde_json::Value::Object(map) => {
            for (k, val) in map {
                let lk = k.to_ascii_lowercase();
                if !ALLOWED.contains(&lk.as_str()) {
                    for f in FORBIDDEN {
                        assert!(!lk.contains(f), "{path}.{k} looks secret-bearing");
                    }
                }
                assert_no_secret_keys(val, &format!("{path}.{k}"));
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|i| assert_no_secret_keys(i, path)),
        serde_json::Value::String(s) => {
            for needle in ["SECRET_", "ya29.", "eyJ"] {
                assert!(!s.contains(needle), "{path} contains a token-like value");
            }
        }
        _ => {}
    }
}

fn db_with_settings() -> (Db, FixedClock) {
    let db = Db::open_in_memory().unwrap();
    let clock = FixedClock::new(1_700_000_000_000);
    settings::ensure(&db, &clock, "UTC").unwrap();
    (db, clock)
}

#[test]
fn ai_status_dto_never_exposes_tokens_or_registration_ids() {
    let (db, _) = db_with_settings();
    db.with(|c| {
        c.execute(
            "UPDATE ai_connection SET status = 'connected', plan_usage_enabled = 1, email = 'student@example.com',
                    issued_client_id = 'oaiapp_SECRET_client', host_id = 'urn:uuid:SECRET_host',
                    scopes = 'openid chatgpt.tokens.use.direct', model = 'gpt-test', connected_at = 1 WHERE id = 1",
            [],
        )?;
        Ok(())
    })
    .unwrap();
    let s = ai_connection::status(&db).unwrap();
    let json = serde_json::to_value(&s).unwrap();
    assert_no_secret_keys(&json, "aiStatus");
    let text = json.to_string();
    assert!(!text.contains("oaiapp_SECRET_client"), "issued client id must stay in the backend");
    assert!(!text.contains("SECRET_host"), "host id must stay in the backend");
}

#[test]
fn calendar_status_dto_never_exposes_tokens_and_masks_the_client_id() {
    let (db, clock) = db_with_settings();
    let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let svc = CalendarService::new(Arc::new(db), Arc::new(clock) as SharedClock, store.clone(), GoogleEndpoints::production());
    svc.set_client_config("1234567890-abcdefSECRETpart.apps.googleusercontent.com", Some("GOCSPX-SECRET_value".into())).unwrap();
    store.set("google:acct", r#"{"access_token":"ya29.SECRET_A","refresh_token":"SECRET_R"}"#).unwrap();
    let st = svc.status(5, false).unwrap();
    let json = serde_json::to_value(&st).unwrap();
    assert_no_secret_keys(&json, "calendarStatus");
    let text = json.to_string();
    assert!(!text.contains("GOCSPX"), "client secret must never be returned");
    assert!(!text.contains("SECRETpart"), "client id is shown only as a short hint");
    assert_eq!(json["clientIdHint"], "1234567890-a…");
    assert_eq!(json["hasClientSecret"], true);
}

#[test]
fn a_write_failing_part_way_leaves_no_partial_records_across_services() {
    let (db, clock) = db_with_settings();
    let course = courses::course_create(
        &db,
        &clock,
        courses::CourseInput {
            semester_id: None,
            code: "FIN 301".into(),
            title: "Finance".into(),
            professor: None,
            color: None,
            instructions: None,
            target_grade: None,
            study_hour_target_s: None,
            exam_format: None,
            source_policy: None,
        },
    )
    .unwrap();
    let rev_before = db.with(|c| planning_revision::current(c)).unwrap();
    let topics_before: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM topic", [], |r| r.get(0))?)).unwrap();

    // One transaction touching the topic inventory (courses service) and the planning
    // revision (planning service), then failing — as a crash/validation error would.
    let r: AppResult<()> = db.tx(|tx| {
        let input = courses::TopicInput {
            chapter_id: None,
            title: "Half-written topic".into(),
            concept_type: None,
            scope: None,
            difficulty: None,
            expected_minutes: None,
            notes: None,
            inventory_status: None,
        };
        courses::insert_topic(tx, &clock, "t-partial", &course.id, "Half-written topic", &input, "manual")?;
        planning_revision::bump(tx, "topic inventory changed")?;
        tx.execute(
            "INSERT INTO study_task(id, course_id, title, estimate_s, remaining_s, created_at, updated_at) VALUES ('task-partial', ?1, 'Task', 60, 60, 0, 0)",
            [&course.id],
        )?;
        Err(AppError::internal("simulated failure after partial work"))
    });
    assert!(r.is_err());

    let topics_after: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM topic", [], |r| r.get(0))?)).unwrap();
    let tasks: i64 = db.with(|c| Ok(c.query_row("SELECT count(*) FROM study_task", [], |r| r.get(0))?)).unwrap();
    assert_eq!(topics_after, topics_before);
    assert_eq!(tasks, 0);
    assert_eq!(db.with(|c| planning_revision::current(c)).unwrap(), rev_before);
}

/// Runs one of the `child_*` helpers below in a separate process that dies with
/// `abort()` mid-transaction, so the OS (not Rust) releases its file locks — the
/// same state a crash, force-quit or power loss leaves behind.
fn run_child_that_aborts(name: &str, db_path: &std::path::Path) {
    let exe = std::env::current_exe().unwrap();
    let status = std::process::Command::new(exe)
        .args([name, "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env("STUDYSPACE_CHILD_DB", db_path)
        .status()
        .unwrap();
    assert!(!status.success(), "the child must die mid-transaction");
}

#[test]
#[ignore = "child process for a_process_killed_mid_write_loses_only_the_uncommitted_transaction"]
fn child_abort_mid_write() {
    let Some(path) = std::env::var_os("STUDYSPACE_CHILD_DB") else { return };
    let c = Connection::open(path).unwrap();
    c.execute_batch("BEGIN IMMEDIATE; INSERT INTO app_meta(key, value) VALUES ('uncommitted', '1');").unwrap();
    std::process::abort();
}

#[test]
#[ignore = "child process for a_process_killed_mid_migration_reopens_and_completes_the_upgrade"]
fn child_abort_mid_migration() {
    let Some(path) = std::env::var_os("STUDYSPACE_CHILD_DB") else { return };
    // Exactly what Db::migrate does for version 2, minus the COMMIT.
    let c = Connection::open(path).unwrap();
    c.execute_batch("BEGIN EXCLUSIVE;").unwrap();
    c.execute_batch(MIGRATIONS[1].1).unwrap();
    c.pragma_update(None, "user_version", 2).unwrap();
    std::process::abort();
}

#[test]
fn a_process_killed_mid_write_loses_only_the_uncommitted_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sqlite3");
    {
        let db = Db::open(&path, None).unwrap();
        db.with(|c| {
            c.execute("INSERT INTO app_meta(key, value) VALUES ('committed', '1')", [])?;
            Ok(())
        })
        .unwrap();
    }
    run_child_that_aborts("child_abort_mid_write", &path);
    let db = Db::open(&path, None).unwrap();
    let keys: Vec<String> = db
        .with(|c| {
            let mut st = c.prepare("SELECT key FROM app_meta ORDER BY key")?;
            let v = st.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
            Ok(v)
        })
        .unwrap();
    assert!(keys.contains(&"committed".to_string()));
    assert!(!keys.contains(&"uncommitted".to_string()));
    let ok: String = db.with(|c| Ok(c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?)).unwrap();
    assert_eq!(ok, "ok");
}

#[test]
fn a_process_killed_mid_migration_reopens_and_completes_the_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sqlite3");
    {
        let c = Connection::open(&path).unwrap();
        c.pragma_update(None, "journal_mode", "WAL").unwrap();
        c.execute_batch(MIGRATIONS[0].1).unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
        c.execute("INSERT INTO course(id, code, title, color, created_at, updated_at) VALUES ('c1', 'FIN 301', 'Finance', 'ink', 0, 0)", []).unwrap();
    }
    run_child_that_aborts("child_abort_mid_migration", &path);
    {
        // Before reopening: the half-applied migration is invisible (still version 1).
        let c = Connection::open(&path).unwrap();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
    }
    let backups = dir.path().join("backups");
    let db = Db::open(&path, Some(&backups)).unwrap();
    assert_eq!(db.schema_version().unwrap(), latest_schema_version());
    let code: String = db.with(|c| Ok(c.query_row("SELECT code FROM course WHERE id = 'c1'", [], |r| r.get(0))?)).unwrap();
    assert_eq!(code, "FIN 301");
    // The interrupted migration's table exists exactly once (re-applied, not doubled).
    let n: i64 = db
        .with(|c| Ok(c.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'assignment_milestone'", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(n, 1);
    let ok: String = db.with(|c| Ok(c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?)).unwrap();
    assert_eq!(ok, "ok");
}
