//! DEV TOOLING ONLY: live end-to-end check of the AI features against a scratch data
//! directory whose ChatGPT connection was made in the app (tokens are read from the OS
//! vault exactly as the app does). Exercises the same service functions the commands
//! call: tutor (streamed, cited), topic suggestions, question generation (validated),
//! and grading. Uses a small amount of the owner's ChatGPT plan usage.
//!
//!   cargo run --example live_ai_check -- <data_dir>             # run the checks
//!   cargo run --example live_ai_check -- <data_dir> --disconnect # revoke + remove tokens

use std::path::PathBuf;
use std::sync::Arc;
use studyspace_lib::domain::clock::{SharedClock, SystemClock};
use studyspace_lib::persistence::db::Db;
use studyspace_lib::providers::ai::{chatgpt::ChatGptProvider, token_store::KeyringStore, AiState, Provider};
use studyspace_lib::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use studyspace_lib::services::{ai_connection, courses, inventory, practice, questions, rounds, tutor};
use studyspace_lib::state::AppPaths;

fn rid(tag: &str) -> String {
    format!("live-{tag}-{}", uuid::Uuid::new_v4().simple())
}

#[tokio::main]
async fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("usage: live_ai_check <data_dir>"));
    let paths = AppPaths::new(dir);
    let db = Arc::new(Db::open(&paths.db_path, None).expect("open db"));
    let clock: SharedClock = Arc::new(SystemClock);
    let ai = AiState::new(Arc::new(ChatGptProvider::new(db.clone(), clock.clone(), Arc::new(KeyringStore::default()))));
    if std::env::args().nth(2).as_deref() == Some("--disconnect") {
        match ai_connection::disconnect(&db, clock.as_ref(), &ai.chatgpt).await {
            Ok(st) => println!("disconnected (revoked + removed from vault): {}", serde_json::to_string(&st).unwrap()),
            Err(e) => println!("disconnect FAILED {:?}: {}", e.code, e.message),
        }
        return;
    }
    let provider = ai.active(&db).expect("provider");
    match &provider {
        Provider::ChatGpt(_) => println!("provider: ChatGPT plan (live)"),
        Provider::Mock(_) => {
            println!("provider: MOCK — not connected; aborting live check");
            return;
        }
    }
    let course = courses::course_list(&db, false, 0).unwrap().into_iter().find(|c| c.code == "FIN 301").expect("seeded course");
    let chapter = courses::chapter_list(&db, &course.id, false).unwrap().remove(0);
    let cancel = CancelFlag::new();

    // 1. Tutor
    println!("\n[1/4] Tutor (streamed, source-grounded)");
    let conv = tutor::conversation_create(&db, clock.as_ref(), &course.id, None).unwrap();
    let mut chars = 0usize;
    let mut on_delta = |d: &str| chars += d.chars().count();
    match tutor::send(&db, clock.as_ref(), provider.clone(), &conv.id, "When should I prefer NPV over IRR? Answer briefly.", &rid("tutor"), &cancel, &mut on_delta).await {
        Ok(r) => {
            let m = &r.assistant_message;
            println!("  state={} demo={} streamed_chars={} sources={}", m.state, m.is_demo, chars, m.sources.len());
            println!("  answer: {}", m.content.chars().take(400).collect::<String>().replace('\n', " "));
        }
        Err(e) => println!("  FAILED {:?}: {}", e.code, e.message),
    }

    // 2. Topic suggestions
    println!("\n[2/4] Topic suggestions (inventory)");
    match inventory::propose(&db, clock.as_ref(), provider.clone(), &course.id, Some(&chapter.id), &rid("inv"), &cancel).await {
        Ok(o) => println!("  created={} rejected={} demo={} provider={}", o.created, o.rejected, o.is_demo, o.provider),
        Err(e) => println!("  FAILED {:?}: {}", e.code, e.message),
    }

    // 3. Question generation
    println!("\n[3/4] Question generation (validated against sources and rubric contract)");
    let round_id = rounds::create(
        &db,
        clock.as_ref(),
        &course.id,
        rounds::RoundInput { chapter_id: Some(chapter.id.clone()), round_type: "comparisons".into(), title: None, config: None },
    )
    .unwrap();
    let gen = questions::generate_for_round(&db, clock.as_ref(), provider.clone(), &round_id, Some(2), &rid("gen"), &cancel).await;
    match &gen {
        Ok(o) => {
            println!("  created={} rejected={} near_duplicates={} demo={} provider={}", o.created, o.rejected, o.near_duplicates, o.is_demo, o.provider);
            for r in &o.rejected_reasons {
                println!("  rejected reason: {r}");
            }
        }
        Err(e) => println!("  FAILED {:?}: {}", e.code, e.message),
    }

    // 4. Grading
    println!("\n[4/4] Grading an answer");
    let session = practice::open(&db, clock.as_ref(), &round_id).unwrap();
    if let Some(q) = session.current {
        println!("  question: {}", q.text.chars().take(200).collect::<String>().replace('\n', " "));
        let answer = "Use NPV when projects are mutually exclusive and differ in scale or cash-flow timing, because NPV measures value created in currency, while IRR is a percentage and can rank projects differently. IRR can also have multiple values when cash flows change sign more than once.";
        let input = practice::SubmitInput { answer: answer.into(), choice_ids: vec![], i_dont_know: false, request_id: rid("submit") };
        let attempt = practice::begin_submit(&db, clock.as_ref(), &round_id, &q.question_id, &input).unwrap();
        match practice::evaluate(&db, clock.as_ref(), provider.clone(), &attempt, &cancel).await {
            Ok(()) => {
                let h = practice::history(&db, &q.question_id).unwrap();
                let a = h.last().unwrap();
                println!("  attempt: {}", serde_json::to_string(a).unwrap().chars().take(600).collect::<String>());
            }
            Err(e) => println!("  FAILED {:?}: {}", e.code, e.message),
        }
    } else {
        println!("  no question to grade (generation produced none)");
    }

    let so: String = db.with(|c| Ok(c.query_row("SELECT structured_output FROM ai_connection WHERE id = 1", [], |r| r.get(0))?)).unwrap();
    println!("\nstructured output mode recorded for this account: {so}");
}
