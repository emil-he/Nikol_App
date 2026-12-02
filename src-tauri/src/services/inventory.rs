//! Topic-inventory proposer (spec §5.3). Proposals are inserted as `proposed`
//! topics linked to their evidence chunks; nothing counts toward coverage until
//! the student confirms them in the inventory UI.

use crate::domain::ai_contracts::screen_inventory;
use crate::domain::clock::{new_id, Clock};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::persistence::db::Db;
use crate::providers::ai::{InventoryRequest, Provider};
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use crate::services::ai_context::{self, ContextRequest, Purpose};
use crate::services::courses::{insert_topic, TopicInput};
use rusqlite::params;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalOutcome {
    pub created: usize,
    pub rejected: usize,
    pub is_demo: bool,
    pub provider: String,
}

pub async fn propose(
    db: &Db,
    clock: &dyn Clock,
    provider: Provider,
    course_id: &str,
    chapter_id: Option<&str>,
    request_id: &str,
    cancel: &CancelFlag,
) -> AppResult<ProposalOutcome> {
    let mut req = ContextRequest::new(course_id, Purpose::Inventory);
    req.chapter_id = chapter_id;
    req.max_evidence = 16;
    req.char_budget = 28_000;
    let (ctx, _) = ai_context::build(db, &req)?;
    if ctx.evidence.is_empty() {
        return Err(AppError::new(
            ErrorCode::SourceInsufficient,
            "There is no processed material to suggest topics from. Import slides or readings first (and wait until they show Ready).",
        )
        .retryable(false));
    }
    let existing: Vec<String> = db.with(|c| {
        let mut st = c.prepare("SELECT title FROM topic WHERE course_id = ?1 AND archived_at IS NULL")?;
        let rows = st.query_map([course_id], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })?;
    let out = provider
        .generate_inventory(&InventoryRequest { request_id: request_id.into(), context: ctx.clone(), max_topics: 15, existing_titles: existing.clone() }, cancel)
        .await?;
    let (accepted, rejected) = screen_inventory(&out.value, &ctx.evidence, &existing);
    let origin = if out.meta.is_demo { "demo" } else { "ai" };
    let created = accepted.len();
    db.tx(|tx| {
        for t in &accepted {
            let id = new_id();
            insert_topic(
                tx,
                clock,
                &id,
                course_id,
                t.title.trim(),
                &TopicInput {
                    chapter_id: chapter_id.map(String::from),
                    title: t.title.clone(),
                    concept_type: Some(t.concept_type.clone()),
                    scope: Some("in_scope".into()),
                    difficulty: t.difficulty,
                    expected_minutes: None,
                    notes: Some(format!("Suggested by {} ({})", if out.meta.is_demo { "the demo provider" } else { "ChatGPT" }, out.meta.prompt_version)),
                    inventory_status: Some("proposed".into()),
                },
                origin,
            )?;
            for chunk in &t.source_chunk_ids {
                tx.execute("INSERT OR IGNORE INTO topic_source(topic_id, chunk_id) VALUES (?1, ?2)", params![id, chunk])?;
            }
        }
        Ok(())
    })?;
    Ok(ProposalOutcome { created, rejected: rejected.len(), is_demo: out.meta.is_demo, provider: out.meta.provider })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::clock::FixedClock;
    use crate::providers::ai::mock::MockProvider;
    use crate::services::courses::{course_create, topic_list, CourseInput};
    use crate::services::documents::{import_bytes, ImportOptions};
    use crate::state::AppPaths;

    #[tokio::test]
    async fn proposals_are_proposed_linked_and_not_duplicated() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(dir.path().to_path_buf());
        paths.ensure().unwrap();
        let db = Db::open_in_memory().unwrap();
        let clock = FixedClock::new(0);
        crate::services::settings::ensure(&db, &clock, "UTC").unwrap();
        let c = course_create(
            &db,
            &clock,
            CourseInput { semester_id: None, code: "FIN301".into(), title: "F".into(), professor: None, color: None, instructions: None, target_grade: None, study_hour_target_s: None, exam_format: None, source_policy: None },
        )
        .unwrap()
        .id;
        let p = Provider::Mock(MockProvider::default());
        assert_eq!(propose(&db, &clock, p.clone(), &c, None, "r0", &CancelFlag::new()).await.unwrap_err().code, ErrorCode::SourceInsufficient);
        import_bytes(&db, &clock, &paths, &c, "slides.txt", b"Net present value is the sum of discounted cash flows.\n\nThe IRR rule compares the internal rate of return to the hurdle rate.", ImportOptions::default()).unwrap();
        let out = propose(&db, &clock, p.clone(), &c, None, "r1", &CancelFlag::new()).await.unwrap();
        assert!(out.is_demo && out.created >= 1);
        let topics = topic_list(&db, &c, None).unwrap();
        assert!(topics.iter().all(|t| t.inventory_status == "proposed" && t.origin == "demo" && !t.source_chunk_ids.is_empty()));
        // Coverage is unaffected until confirmed.
        let s = &crate::services::courses::course_list(&db, false, 0).unwrap()[0];
        assert_eq!(s.confirmed_topics, 0);
        let again = propose(&db, &clock, p, &c, None, "r2", &CancelFlag::new()).await.unwrap();
        assert_eq!(again.created, 0, "existing titles are not proposed twice");
    }
}
