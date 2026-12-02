//! Calendar sync tests against a scripted fake Google server (no live network).

use super::*;
use crate::domain::clock::{Clock, FixedClock};
use crate::domain::time::{local_day_start_ms, parse_date, MS_PER_HOUR};
use crate::platform::keychain::MemoryStore;
use crate::providers::google::fake::{self, FakeServer, Req, Resp};
use crate::providers::google::oauth::fake_id_token;
use serde_json::json;
use std::sync::Mutex;

const H: i64 = MS_PER_HOUR;
const CLIENT_ID: &str = "123-test.apps.googleusercontent.com";

fn d0() -> i64 {
    local_day_start_ms(parse_date("2026-12-07").unwrap(), parse_tz("UTC").unwrap())
}

fn rfc(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms).unwrap().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn ev(id: &str, start: i64, end: i64) -> serde_json::Value {
    json!({ "id": id, "status": "confirmed", "summary": format!("Event {id}"), "start": { "dateTime": rfc(start) }, "end": { "dateTime": rfc(end) } })
}

fn cal_list() -> Resp {
    Resp::json(
        200,
        json!({ "items": [
            { "id": "me@example.com", "summary": "Me", "timeZone": "UTC", "accessRole": "owner", "primary": true },
            { "id": "team@group.calendar.google.com", "summary": "Team", "timeZone": "UTC", "accessRole": "reader" }
        ]}),
    )
}

type Script = Arc<Mutex<Box<dyn FnMut(&Req) -> Resp + Send>>>;

struct Env {
    fake: FakeServer,
    svc: CalendarService,
    clock: FixedClock,
    store: Arc<MemoryStore>,
    script: Script,
}

/// Fake server routing calendarList to a fixed list and everything else to `script`.
async fn env() -> Env {
    let script: Script = Arc::new(Mutex::new(Box::new(|_r: &Req| Resp::json(500, json!({})))));
    let s2 = script.clone();
    let fake = fake::start(Arc::new(move |r: &Req| {
        if r.path.ends_with("/users/me/calendarList") {
            return cal_list();
        }
        (s2.lock().unwrap())(r)
    }))
    .await;
    let db = Arc::new(Db::open_in_memory().unwrap());
    let clock = FixedClock::new(d0() + 8 * H);
    settings::ensure(&db, &clock, "UTC").unwrap();
    let store = Arc::new(MemoryStore::default());
    store.set(CLIENT_CONFIG_ACCOUNT, &json!({ "client_id": CLIENT_ID, "client_secret": null }).to_string()).unwrap();
    let mut svc = CalendarService::new(db, Arc::new(clock.clone()), store.clone(), GoogleEndpoints::with_base(&fake.base));
    svc.backoff_base_ms = 5;
    Env { fake, svc, clock, store, script }
}

impl Env {
    fn script(&self, f: impl FnMut(&Req) -> Resp + Send + 'static) {
        *self.script.lock().unwrap() = Box::new(f);
    }

    /// A connected account with a valid access token (as after OAuth).
    fn seed_account(&self, connected_at: i64, expires_at: i64) {
        self.svc
            .db
            .with(|c| {
                c.execute(
                    "INSERT INTO calendar_account(id, provider, subject, email, vault_ref, scopes, status, connected_at, updated_at)
                     VALUES ('acc', 'google', 'sub1', 'me@example.com', 'google:acc', '', 'connected', ?1, ?1)",
                    [connected_at],
                )?;
                Ok(())
            })
            .unwrap();
        let t = GoogleTokens { access_token: "AT1".into(), refresh_token: Some("RT1".into()), expires_at, scope: oauth::REQUIRED_SCOPES.join(" ") };
        self.store.set("google:acc", &serde_json::to_string(&t).unwrap()).unwrap();
    }

    fn events(&self) -> Vec<(String, Option<i64>)> {
        self.svc
            .db
            .with(|c| {
                let mut st = c.prepare("SELECT event_id, start_at FROM calendar_event ORDER BY event_id")?;
                let r = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
                Ok(r)
            })
            .unwrap()
    }

    fn token(&self) -> Option<String> {
        self.svc
            .db
            .with(|c| Ok(c.query_row("SELECT sync_token FROM sync_state s JOIN calendar c ON c.id = s.calendar_id WHERE c.is_primary = 1", [], |r| r.get(0)).optional()?))
            .unwrap()
            .flatten()
    }

    fn revision(&self) -> i64 {
        self.svc.db.with(planning_revision::current).unwrap()
    }

    fn busy(&self) -> Vec<(i64, i64)> {
        let now = self.clock.now_ms();
        self.svc
            .db
            .with(|c| Ok(busy_signature(&planner::load_events(c, now, now + 30 * MS_PER_DAY, parse_tz("UTC").unwrap())?, now, now + 30 * MS_PER_DAY)))
            .unwrap()
    }
}

fn is_events(r: &Req) -> bool {
    r.path.contains("/calendars/") && r.path.ends_with("/events")
}

#[tokio::test]
async fn full_sync_over_multiple_pages_stages_then_applies() {
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    e.script(|r| {
        assert!(is_events(r));
        assert!(r.path.contains("me@example.com"), "only the primary calendar is selected by default");
        assert_eq!(r.query.get("singleEvents").map(String::as_str), Some("true"));
        assert!(r.query.contains_key("timeMin") && r.query.contains_key("timeMax"));
        assert!(!r.query.contains_key("syncToken"));
        assert_eq!(r.auth.as_deref(), Some("Bearer AT1"));
        match r.query.get("pageToken").map(String::as_str) {
            None => Resp::json(200, json!({ "items": [ev("a", d0() + 10 * H, d0() + 11 * H), ev("b", d0() + 12 * H, d0() + 13 * H)], "nextPageToken": "p2", "timeZone": "UTC" })),
            Some("p2") => Resp::json(200, json!({ "items": [ev("c", d0() + 14 * H, d0() + 15 * H)], "nextSyncToken": "s1" })),
            _ => Resp::json(400, json!({})),
        }
    });
    let rev0 = e.revision();
    let r = e.svc.sync_all().await.unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!((r.full_syncs, r.calendars_synced), (1, 1));
    assert_eq!(e.events().len(), 3);
    assert_eq!(e.token().as_deref(), Some("s1"));
    assert!(r.availability_changed);
    assert_eq!(e.revision(), rev0 + 1);
    let st = e.svc.status(5, false).unwrap();
    assert_eq!(st.state, "connected");
    assert_eq!(st.accounts[0].calendars.len(), 2);
    assert!(!st.accounts[0].calendars.iter().find(|c| c.summary == "Team").unwrap().selected);
    assert!(!st.stale);
}

#[tokio::test]
async fn incremental_sync_applies_updates_and_deletes_and_unchanged_sync_does_not_replan() {
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    e.script(|r| {
        if r.query.contains_key("syncToken") {
            assert!(!r.query.contains_key("timeMin") && !r.query.contains_key("timeMax"), "time bounds are incompatible with syncToken");
            assert!(!r.query.contains_key("showDeleted"));
            return match r.query["syncToken"].as_str() {
                "s1" => Resp::json(200, json!({ "items": [ev("a", d0() + 16 * H, d0() + 17 * H), { "id": "b", "status": "cancelled" }], "nextSyncToken": "s2" })),
                "s2" => Resp::json(200, json!({ "items": [], "nextSyncToken": "s3" })),
                _ => Resp::json(410, json!({})),
            };
        }
        Resp::json(200, json!({ "items": [ev("a", d0() + 10 * H, d0() + 11 * H), ev("b", d0() + 12 * H, d0() + 13 * H)], "nextSyncToken": "s1" }))
    });
    e.svc.sync_all().await.unwrap();
    let r = e.svc.sync_all().await.unwrap();
    assert_eq!(r.incremental_syncs, 1);
    let evs = e.events();
    assert_eq!(evs, vec![("a".to_string(), Some(d0() + 16 * H))]);
    assert_eq!(e.token().as_deref(), Some("s2"));
    // No change in busy time → no planning revision bump.
    let rev = e.revision();
    let r3 = e.svc.sync_all().await.unwrap();
    assert!(!r3.availability_changed);
    assert_eq!(e.revision(), rev);
}

#[tokio::test]
async fn recurring_exceptions_and_cancellations_are_reflected() {
    // T21
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    let inst = |id: &str, start: i64| {
        let mut v = ev(id, start, start + H);
        v["recurringEventId"] = json!("rec");
        v["originalStartTime"] = json!({ "dateTime": rfc(start) });
        v
    };
    e.script(move |r| match r.query.get("syncToken").map(String::as_str) {
        None => Resp::json(
            200,
            json!({ "items": [inst("rec_1", d0() + 24 * H + 9 * H), inst("rec_2", d0() + 48 * H + 15 * H) /* moved exception */, inst("rec_3", d0() + 72 * H + 9 * H)], "nextSyncToken": "s1" }),
        ),
        Some("s1") => Resp::json(200, json!({ "items": [{ "id": "rec_3", "status": "cancelled", "recurringEventId": "rec", "originalStartTime": { "dateTime": rfc(d0() + 72 * H + 9 * H) } }], "nextSyncToken": "s2" })),
        Some("s2") => Resp::json(200, json!({ "items": [{ "id": "rec", "status": "cancelled" }], "nextSyncToken": "s3" })),
        _ => Resp::json(410, json!({})),
    });
    e.svc.sync_all().await.unwrap();
    assert_eq!(e.events().len(), 3);
    assert!(e.events().contains(&("rec_2".to_string(), Some(d0() + 48 * H + 15 * H))), "moved exception keeps its own time");
    e.svc.sync_all().await.unwrap();
    assert_eq!(e.events().iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), vec!["rec_1", "rec_2"]);
    e.svc.sync_all().await.unwrap();
    assert!(e.events().is_empty(), "cancelling the series removes every stored instance");
}

#[tokio::test]
async fn busy_policy_transparent_declined_tentative_and_all_day() {
    // T21 (availability normalization)
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    e.script(move |_r| {
        let mut transparent = ev("free", d0() + 9 * H, d0() + 10 * H);
        transparent["transparency"] = json!("transparent");
        let mut declined = ev("declined", d0() + 10 * H, d0() + 11 * H);
        declined["attendees"] = json!([{ "self": true, "responseStatus": "declined" }, { "email": "x@example.com", "responseStatus": "accepted" }]);
        let mut tentative = ev("tent", d0() + 11 * H, d0() + 12 * H);
        tentative["attendees"] = json!([{ "self": true, "responseStatus": "tentative" }]);
        let allday = json!({ "id": "holiday", "status": "confirmed", "summary": "Holiday", "start": { "date": "2026-12-08" }, "end": { "date": "2026-12-09" } });
        let working = json!({ "id": "wl", "eventType": "workingLocation", "start": { "dateTime": rfc(d0() + 9 * H) }, "end": { "dateTime": rfc(d0() + 17 * H) } });
        let busy = ev("busy", d0() + 13 * H, d0() + 14 * H);
        Resp::json(200, json!({ "items": [transparent, declined, tentative, allday, working, busy], "nextSyncToken": "s1" }))
    });
    e.svc.sync_all().await.unwrap();
    // Default policy: tentative busy, all-day not busy.
    assert_eq!(e.busy(), vec![(d0() + 11 * H, d0() + 12 * H), (d0() + 13 * H, d0() + 14 * H)]);
    let cal: String = e.svc.db.with(|c| Ok(c.query_row("SELECT id FROM calendar WHERE is_primary = 1", [], |r| r.get(0))?)).unwrap();
    assert!(e.svc.set_policy(&cal, false, true, false).unwrap(), "policy change alters availability");
    assert_eq!(e.busy(), vec![(d0() + 13 * H, d0() + 14 * H), (d0() + 24 * H, d0() + 48 * H)]);
    // Privacy mode: titles are dropped from the cache, label is "Busy".
    e.svc.set_policy(&cal, false, true, true).unwrap();
    let titles: i64 = e.svc.db.with(|c| Ok(c.query_row("SELECT count(*) FROM calendar_event WHERE summary IS NOT NULL", [], |r| r.get(0))?)).unwrap();
    assert_eq!(titles, 0);
}

#[tokio::test]
async fn failed_page_two_keeps_old_cache() {
    // T22
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    let fail = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let f2 = fail.clone();
    e.script(move |r| {
        let failing = f2.load(std::sync::atomic::Ordering::SeqCst);
        match r.query.get("pageToken").map(String::as_str) {
            None => Resp::json(200, json!({ "items": [ev(if failing { "new1" } else { "old1" }, d0() + 10 * H, d0() + 11 * H)], "nextPageToken": "p2" })),
            Some(_) if failing => Resp::json(500, json!({ "error": { "code": 500 } })),
            Some(_) => Resp::json(200, json!({ "items": [ev("old2", d0() + 12 * H, d0() + 13 * H)], "nextSyncToken": "s1" })),
        }
    });
    e.svc.sync_all().await.unwrap();
    assert_eq!(e.events().len(), 2);
    // Force a full resync (e.g. weekly window roll) that fails on page 2.
    fail.store(true, std::sync::atomic::Ordering::SeqCst);
    e.clock.set(d0() + 8 * H + FULL_RESYNC_AFTER_MS);
    let r = e.svc.sync_all().await.unwrap();
    assert!(!r.errors.is_empty());
    assert_eq!(e.events().iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), vec!["old1", "old2"], "cache never emptied by a failed sync");
    assert_eq!(e.token().as_deref(), Some("s1"));
    let st = e.svc.status(5, false).unwrap();
    assert_eq!(st.state, "error");
}

#[tokio::test]
async fn gone_triggers_staged_full_resync() {
    // T22: 410 → full resync replaces the cache; a failing resync keeps the old one.
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    let round = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let rd = round.clone();
    e.script(move |r| {
        let n = rd.load(std::sync::atomic::Ordering::SeqCst);
        if r.query.contains_key("syncToken") {
            return Resp::json(410, json!({ "error": { "code": 410, "message": "Sync token is no longer valid" } }));
        }
        match n {
            0 => Resp::json(200, json!({ "items": [ev("old", d0() + 10 * H, d0() + 11 * H)], "nextSyncToken": "s1" })),
            1 => Resp::json(503, json!({})),
            _ => Resp::json(200, json!({ "items": [ev("fresh", d0() + 12 * H, d0() + 13 * H)], "nextSyncToken": "s9" })),
        }
    });
    e.svc.sync_all().await.unwrap();
    round.store(1, std::sync::atomic::Ordering::SeqCst);
    e.svc.sync_all().await.unwrap();
    assert_eq!(e.events()[0].0, "old", "failed resync after 410 keeps the previous cache");
    round.store(2, std::sync::atomic::Ordering::SeqCst);
    let r = e.svc.sync_all().await.unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.full_syncs, 1);
    assert_eq!(e.events()[0].0, "fresh");
    assert_eq!(e.token().as_deref(), Some("s9"));
}

#[tokio::test]
async fn disconnect_stops_polling_revokes_and_purges_by_choice() {
    // T23
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    e.script(|r| {
        if r.path.ends_with("/revoke") {
            return Resp::json(200, json!({}));
        }
        Resp::json(200, json!({ "items": [ev("a", d0() + 10 * H, d0() + 11 * H)], "nextSyncToken": "s1" }))
    });
    e.svc.sync_all().await.unwrap();
    assert!(!e.busy().is_empty());
    let changed = e.svc.disconnect("acc", false).await.unwrap();
    assert!(changed, "disconnected account no longer counts as busy");
    assert_eq!(e.fake.count("/revoke"), 1);
    assert!(e.store.get("google:acc").unwrap().is_none(), "token removed from the vault");
    assert!(e.busy().is_empty());
    assert_eq!(e.events().len(), 1, "cache kept when the user chose not to purge");
    let before = e.fake.requests.lock().unwrap().len();
    let r = e.svc.sync_all().await.unwrap();
    assert_eq!(r.accounts, 0);
    assert_eq!(e.fake.requests.lock().unwrap().len(), before, "no network after disconnect");
    // Reconnect-free purge of the remaining cache.
    e.svc.disconnect("acc", true).await.unwrap();
    assert!(e.events().is_empty());
    assert_eq!(e.svc.status(5, false).unwrap().state, "not_connected");
}

#[tokio::test]
async fn new_meeting_bumps_revision_and_preview_moves_conflicting_block() {
    // Spec §18 Phase 4 exit: a new meeting triggers a correct plan preview.
    use crate::services::availability::{create_rule, AvailabilityRuleInput};
    use crate::services::courses::{course_create, CourseInput};
    use crate::services::tasks::{self, TaskInput};
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    let db = e.svc.db.clone();
    create_rule(
        &db,
        &e.clock,
        AvailabilityRuleInput { kind: "study_window".into(), label: None, weekdays: 127, start_minute: 9 * 60, end_minute: 17 * 60, timezone: "UTC".into(), valid_from: None, valid_until: None },
    )
    .unwrap();
    let course = course_create(
        &db,
        &e.clock,
        CourseInput { semester_id: None, code: "FIN301".into(), title: "Finance".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
    )
    .unwrap();
    tasks::save(
        &db,
        &e.clock,
        None,
        &course.id,
        TaskInput {
            chapter_id: None,
            topic_id: None,
            assignment_id: None,
            assessment_id: None,
            title: "Essay outline".into(),
            completion_criteria: None,
            task_type: None,
            estimate_s: 90 * 60,
            remaining_s: None,
            earliest_start_at: None,
            deadline_at: None,
            importance: None,
            splittable: Some(false),
            min_block_s: None,
            status: None,
            prerequisite_ids: vec![],
        },
    )
    .unwrap();
    let p = planner::preview(&db, &e.clock, "manual").unwrap();
    planner::apply(&db, &e.clock, &p.plan_id).unwrap();
    let block = p.proposal[0].clone();
    // A meeting appears over the planned block.
    let (bs, be) = (block.start, block.end);
    e.script(move |_| Resp::json(200, json!({ "items": [ev("meeting", bs, be)], "nextSyncToken": "s1" })));
    let rev = e.revision();
    let r = e.svc.sync_all().await.unwrap();
    assert!(r.availability_changed);
    assert!(e.revision() > rev);
    let status = planner::status(&db, e.clock.now_ms()).unwrap();
    assert!(status.out_of_date);
    let p2 = planner::preview(&db, &e.clock, "calendar").unwrap();
    assert_eq!(p2.diff.moved, 1);
    assert!(p2.proposal.iter().all(|b| b.end <= bs || b.start >= be), "moved block avoids the meeting");
}

#[tokio::test]
async fn expired_token_refreshes_then_terminal_failure_needs_reauth() {
    let e = env().await;
    // Access token already expired; connected ~7 days ago (testing-mode expiry window).
    e.seed_account(d0() + 8 * H - 7 * MS_PER_DAY, d0());
    let refresh_ok = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let ro = refresh_ok.clone();
    e.script(move |r| {
        if r.path.ends_with("/token") {
            let f = r.form();
            assert_eq!(f["grant_type"], "refresh_token");
            assert_eq!(f["refresh_token"], "RT1");
            assert_eq!(f["client_id"], CLIENT_ID);
            return if ro.load(std::sync::atomic::Ordering::SeqCst) {
                Resp::json(200, json!({ "access_token": "AT2", "expires_in": 3600, "scope": oauth::REQUIRED_SCOPES.join(" "), "token_type": "Bearer" }))
            } else {
                Resp::json(400, json!({ "error": "invalid_grant", "error_description": "Token has been expired or revoked." }))
            };
        }
        assert_eq!(r.auth.as_deref(), Some("Bearer AT2"));
        Resp::json(200, json!({ "items": [], "nextSyncToken": "s1" }))
    });
    let r = e.svc.sync_all().await.unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let stored: GoogleTokens = serde_json::from_str(&e.store.get("google:acc").unwrap().unwrap()).unwrap();
    assert_eq!(stored.access_token, "AT2");
    assert_eq!(stored.refresh_token.as_deref(), Some("RT1"), "refresh token kept when Google doesn't rotate it");
    // Now the refresh token stops working.
    refresh_ok.store(false, std::sync::atomic::Ordering::SeqCst);
    e.clock.advance_s(2 * 3600);
    let r = e.svc.sync_all().await.unwrap();
    assert!(!r.errors.is_empty());
    let st = e.svc.status(5, false).unwrap();
    assert_eq!(st.state, "needs_reauth");
    assert!(st.accounts[0].last_error.as_deref().unwrap().contains("7 days"), "testing-mode expiry is explained");
    // needs_reauth accounts are not polled.
    let before = e.fake.requests.lock().unwrap().len();
    e.svc.sync_all().await.unwrap();
    assert_eq!(e.fake.requests.lock().unwrap().len(), before);
}

#[tokio::test]
async fn unauthorized_refreshes_once_and_rate_limit_backs_off() {
    let e = env().await;
    e.seed_account(d0(), d0() + 100 * H);
    let calls = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let c2 = calls.clone();
    e.script(move |r| {
        if r.path.ends_with("/token") {
            return Resp::json(200, json!({ "access_token": "AT2", "expires_in": 3600 }));
        }
        let n = c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match (n, r.auth.as_deref()) {
            (0, Some("Bearer AT1")) => Resp::json(401, json!({})),
            (1, _) => Resp::json(429, json!({})),
            (2, _) => Resp::json(403, json!({ "error": { "errors": [{ "reason": "userRateLimitExceeded" }] } })),
            (_, Some("Bearer AT2")) => Resp::json(200, json!({ "items": [ev("a", d0() + 10 * H, d0() + 11 * H)], "nextSyncToken": "s1" })),
            _ => Resp::json(500, json!({})),
        }
    });
    let r = e.svc.sync_all().await.unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(e.events().len(), 1);
    assert_eq!(e.fake.count("/token"), 1);
}

#[tokio::test]
async fn connect_uses_loopback_pkce_and_requires_both_scopes() {
    let e = env().await;
    let verifier_ok = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let vok = verifier_ok.clone();
    let challenge = Arc::new(Mutex::new(String::new()));
    let ch2 = challenge.clone();
    let scope_full = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let sf = scope_full.clone();
    e.script(move |r| {
        if r.path.ends_with("/token") {
            let f = r.form();
            assert_eq!(f["grant_type"], "authorization_code");
            assert!(f["redirect_uri"].starts_with("http://127.0.0.1:"));
            let computed = base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, sha2::Sha256::digest(f["code_verifier"].as_bytes()));
            vok.store(computed == *ch2.lock().unwrap(), std::sync::atomic::Ordering::SeqCst);
            let scope = if sf.load(std::sync::atomic::Ordering::SeqCst) { format!("openid email {}", oauth::REQUIRED_SCOPES.join(" ")) } else { format!("openid email {}", oauth::SCOPE_EVENTS) };
            return Resp::json(200, json!({ "access_token": "AT1", "refresh_token": "RT1", "expires_in": 3600, "scope": scope, "id_token": fake_id_token("sub-9", "me@example.com", CLIENT_ID) }));
        }
        if r.path.ends_with("/revoke") {
            return Resp::json(200, json!({}));
        }
        Resp::json(404, json!({}))
    });
    use sha2::Digest;
    let browser = |ch: Arc<Mutex<String>>| {
        move |url: &str| -> AppResult<()> {
            let u = url::Url::parse(url).unwrap();
            let q: std::collections::HashMap<String, String> = u.query_pairs().into_owned().collect();
            assert_eq!(q["code_challenge_method"], "S256");
            assert_eq!(q["client_id"], CLIENT_ID);
            assert!(q["redirect_uri"].starts_with("http://127.0.0.1:") && q["redirect_uri"].ends_with("/oauth2/callback"));
            *ch.lock().unwrap() = q["code_challenge"].clone();
            let cb = format!("{}?code=CODE1&state={}", q["redirect_uri"], q["state"]);
            tokio::spawn(async move {
                let _ = reqwest::get(cb).await;
            });
            Ok(())
        }
    };
    let id = e.svc.connect(browser(challenge.clone()), Arc::new(Notify::new())).await.unwrap();
    assert!(verifier_ok.load(std::sync::atomic::Ordering::SeqCst), "token request carries the PKCE verifier for the S256 challenge");
    let st = e.svc.status(5, false).unwrap();
    assert_eq!(st.accounts[0].email.as_deref(), Some("me@example.com"));
    assert!(e.store.get(&format!("google:{id}")).unwrap().is_some());
    // Reconnecting the same Google account reuses the row.
    let id2 = e.svc.connect(browser(challenge.clone()), Arc::new(Notify::new())).await.unwrap();
    assert_eq!(id, id2);
    // A grant missing the calendar-list scope is rejected (and revoked).
    scope_full.store(false, std::sync::atomic::Ordering::SeqCst);
    let err = e.svc.connect(browser(challenge.clone()), Arc::new(Notify::new())).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::PermissionDenied);
    assert!(e.fake.count("/revoke") >= 1);
}

#[test]
fn map_event_minimal_fields_and_timezones() {
    let g: GEvent = serde_json::from_value(json!({
        "id": "x", "summary": "Secret", "description": "never stored", "location": "nowhere",
        "start": { "dateTime": "2026-12-07T09:00:00", "timeZone": "Europe/Amsterdam" },
        "end": { "dateTime": "2026-12-07T10:00:00", "timeZone": "Europe/Amsterdam" }
    }))
    .unwrap();
    let Mapped::Upsert(e) = map_event(&g, Some("UTC"), true) else { panic!() };
    assert_eq!(e.summary, None, "privacy mode stores no title");
    assert_eq!(e.start_at, Some(d0() + 8 * H), "09:00 Amsterdam = 08:00 UTC");
    assert_eq!(e.timezone.as_deref(), Some("Europe/Amsterdam"));
    let c: GEvent = serde_json::from_value(json!({ "id": "y", "status": "cancelled", "recurringEventId": "s" })).unwrap();
    assert_eq!(map_event(&c, None, false), Mapped::Delete { event_id: "y".into(), series: false });
}

#[test]
fn client_config_round_trip_and_validation() {
    let db = Arc::new(Db::open_in_memory().unwrap());
    let store = Arc::new(MemoryStore::default());
    let svc = CalendarService::new(db, Arc::new(FixedClock::new(0)), store, GoogleEndpoints::production());
    assert!(svc.set_client_config("not-a-client", None).is_err());
    svc.set_client_config(&format!("  {CLIENT_ID} "), Some("  ".into())).unwrap();
    let cfg = svc.client_config().unwrap().unwrap();
    assert_eq!(cfg.client_id, CLIENT_ID);
    assert!(cfg.client_secret.is_none());
}
