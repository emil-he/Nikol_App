//! Deterministic demo provider. Used when no ChatGPT account is connected and in
//! tests. Every output is marked `is_demo` and the UI shows a **Demo** chip. It
//! never pretends to be a language model: it extracts and quotes the supplied
//! course material with simple, predictable rules.

use super::{
    CheatRequest, ChatRequest, EvaluationRequest, GenMeta, Generated, InjectedFailure, InventoryRequest, QuestionRequest, TaskRequest,
};
use crate::domain::ai_contracts::*;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::providers::ai::prompts;
use crate::providers::chatgpt::api::tokio_util_cancel::CancelFlag;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct MockProvider {
    failure: Arc<Mutex<Option<InjectedFailure>>>,
    /// Delay between streamed words (ms); 0 in tests.
    pub stream_delay_ms: u64,
}

fn meta(version: &str) -> GenMeta {
    GenMeta { provider: "mock".into(), model: None, prompt_version: version.into(), is_demo: true }
}

fn first_sentence(text: &str) -> String {
    let t = text.trim();
    let line = t.lines().find(|l| l.split_whitespace().count() >= 2).unwrap_or(t).trim();
    let end = line.char_indices().find(|(_, c)| matches!(c, '.' | '?' | '!')).map(|(i, _)| i + 1).unwrap_or(line.len());
    let s: String = line[..end].chars().take(220).collect();
    s.trim().trim_start_matches(['#', '-', '*', ' ']).to_string()
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        cur.push(c);
        if matches!(c, '.' | '?' | '!') {
            let s = cur.trim().to_string();
            if s.split_whitespace().count() >= 6 {
                out.push(s);
            }
            cur.clear();
        }
    }
    let s = cur.trim().to_string();
    if s.split_whitespace().count() >= 6 {
        out.push(s);
    }
    out
}

fn keywords(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    text.split(|c: char| !c.is_alphanumeric())
        .map(|w| w.to_lowercase())
        .filter(|w| w.chars().count() >= 5 && seen.insert(w.clone()))
        .collect()
}

fn src(e: &Evidence) -> SourceRef {
    SourceRef { document_version_id: e.document_version_id.clone(), chunk_id: e.chunk_id.clone(), page_index: e.page_index }
}

fn concept_type(title: &str) -> &'static str {
    let t = title.to_lowercase();
    if t.contains(" vs ") || t.contains("compare") || t.contains("difference") {
        "comparison"
    } else if t.contains(" is ") || t.contains(" are ") || t.contains("defin") || t.contains(" means ") {
        "definition"
    } else if t.contains('=') || t.contains("formula") {
        "formula"
    } else if t.contains("step") || t.contains("procedure") {
        "procedure"
    } else if t.contains("case") || t.contains(" v. ") {
        "case"
    } else {
        "other"
    }
}

impl MockProvider {
    pub fn with_failure(f: Option<InjectedFailure>) -> Self {
        Self { failure: Arc::new(Mutex::new(f)), stream_delay_ms: 0 }
    }

    pub fn set_failure(&self, f: Option<InjectedFailure>) {
        *self.failure.lock().unwrap_or_else(|p| p.into_inner()) = f;
    }

    fn check_failure(&self) -> AppResult<bool> {
        match *self.failure.lock().unwrap_or_else(|p| p.into_inner()) {
            Some(InjectedFailure::Quota) => Err(AppError::new(ErrorCode::QuotaExhausted, "Demo: simulated usage limit.").retryable(false)),
            Some(InjectedFailure::Offline) => Err(AppError::new(ErrorCode::Offline, "Demo: simulated network failure.")),
            Some(InjectedFailure::InvalidOutput) => Ok(true),
            None => Ok(false),
        }
    }

    pub async fn stream_chat(&self, req: &ChatRequest, cancel: &CancelFlag, on_delta: &mut (dyn FnMut(&str) + Send)) -> AppResult<Generated<String>> {
        self.check_failure()?;
        let terms = keywords(&req.message);
        let mut text = String::from("Demo response — not written by an AI model. ");
        if req.context.evidence.is_empty() {
            text.push_str("I couldn't find material in this course that matches your question. Import or enable the relevant documents in Chapters & Materials, then ask again.");
        } else {
            text.push_str("These passages from your course materials look most relevant:\n\n");
            let mut shown = 0;
            for e in &req.context.evidence {
                let ss = sentences(&e.text);
                let best = ss
                    .iter()
                    .max_by_key(|s| terms.iter().filter(|t| s.to_lowercase().contains(t.as_str())).count())
                    .cloned()
                    .unwrap_or_else(|| first_sentence(&e.text));
                let quote = best.split_whitespace().collect::<Vec<_>>().join(" ");
                text.push_str(&format!("- “{}” [{}]\n", quote, e.label));
                shown += 1;
                if shown == 3 {
                    break;
                }
            }
            text.push_str("\nConnect ChatGPT in Settings › Connections for real explanations.");
        }
        for word in text.split_inclusive(' ') {
            if cancel.is_cancelled() {
                return Err(AppError::new(ErrorCode::Cancelled, "Cancelled."));
            }
            on_delta(word);
            if self.stream_delay_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(self.stream_delay_ms)).await;
            }
        }
        Ok(Generated { value: text, meta: meta(prompts::TUTOR.version) })
    }

    pub fn generate_inventory(&self, req: &InventoryRequest) -> AppResult<Generated<InventoryProposal>> {
        let invalid = self.check_failure()?;
        let mut seen: HashSet<String> = req.existing_titles.iter().map(|t| normalize_text(t)).collect();
        let mut topics = Vec::new();
        for e in &req.context.evidence {
            let title = first_sentence(&e.text);
            let title: String = title.trim_end_matches('.').chars().take(120).collect();
            if title.split_whitespace().count() < 2 || !seen.insert(normalize_text(&title)) {
                continue;
            }
            topics.push(InventoryTopic {
                concept_type: concept_type(&title).into(),
                title,
                difficulty: None,
                source_chunk_ids: vec![if invalid { "not-a-real-chunk".into() } else { e.chunk_id.clone() }],
            });
            if topics.len() >= req.max_topics {
                break;
            }
        }
        Ok(Generated { value: InventoryProposal { schema_version: SCHEMA_VERSION, topics }, meta: meta(prompts::INVENTORY.version) })
    }

    pub fn generate_questions(&self, req: &QuestionRequest) -> AppResult<Generated<QuestionBatch>> {
        let invalid = self.check_failure()?;
        let want_mcq = req.question_types.iter().any(|t| t == "mcq") && !req.question_types.iter().any(|t| t == "written");
        let mut questions = Vec::new();
        let pool: Vec<(&Evidence, String)> = req.context.evidence.iter().flat_map(|e| sentences(&e.text).into_iter().map(move |s| (e, s))).collect();
        let examinable_first: Vec<&(&Evidence, String)> = pool.iter().filter(|(e, _)| e.examinable).chain(pool.iter().filter(|(e, _)| !e.examinable)).collect();
        for (i, (e, s)) in examinable_first.iter().enumerate() {
            if questions.len() >= req.count {
                break;
            }
            let words: Vec<&str> = s.split_whitespace().collect();
            let lead = words.iter().take(6).copied().collect::<Vec<_>>().join(" ");
            let topic_ids: Vec<String> = req.topics.first().map(|(id, _)| vec![id.clone()]).unwrap_or_default();
            let half = (req.max_points / 2.0 * 2.0).round() / 2.0;
            let r1 = (half * 2.0).floor() / 2.0;
            let r1 = if r1 <= 0.0 || r1 >= req.max_points { req.max_points } else { r1 };
            let mut rubric = vec![RubricItemDraft { id: "r1".into(), expected: s.trim().to_string(), points: r1, topic_id: topic_ids.first().cloned() }];
            if req.max_points - r1 > 0.0 {
                rubric.push(RubricItemDraft {
                    id: "r2".into(),
                    expected: format!("Uses the course's own terms ({})", keywords(s).into_iter().take(3).collect::<Vec<_>>().join(", ")),
                    points: req.max_points - r1,
                    topic_id: None,
                });
            }
            let mut q = GeneratedQuestion {
                schema_version: SCHEMA_VERSION,
                question_text: format!("In your own words, explain the idea that begins “{lead} …”."),
                qtype: "written".into(),
                topic_ids,
                difficulty: 2,
                max_points: req.max_points,
                rubric_items: rubric,
                choices: None,
                correct_choice_ids: None,
                sources: vec![src(e)],
                rationale: "Demo question generated from a sentence in your materials.".into(),
            };
            if want_mcq {
                let distractors: Vec<String> = pool.iter().filter(|(_, o)| o != s).map(|(_, o)| o.clone()).take(2).collect();
                if distractors.len() == 2 {
                    q.qtype = "mcq".into();
                    q.question_text = format!("Which statement appears in {}?", e.document_name);
                    let mut choices = vec![ChoiceDraft { id: "a".into(), text: s.clone() }];
                    for (k, d) in distractors.into_iter().enumerate() {
                        choices.push(ChoiceDraft { id: ["b", "c"][k].into(), text: d });
                    }
                    q.choices = Some(choices);
                    q.correct_choice_ids = Some(vec!["a".into()]);
                    q.rubric_items = vec![RubricItemDraft { id: "r1".into(), expected: "Selects the correct statement".into(), points: req.max_points, topic_id: None }];
                }
            }
            if invalid && i == 0 {
                q.sources = vec![SourceRef { document_version_id: "fabricated".into(), chunk_id: "fabricated".into(), page_index: 99 }];
                q.max_points += 5.0;
            }
            questions.push(q);
        }
        Ok(Generated { value: QuestionBatch { schema_version: SCHEMA_VERSION, questions }, meta: meta(prompts::EXAMINER_GENERATE.version) })
    }

    pub fn evaluate_answer(&self, req: &EvaluationRequest) -> AppResult<Generated<EvaluationDraft>> {
        let invalid = self.check_failure()?;
        let answer_l = req.answer_text.to_lowercase();
        let answer_words: HashSet<String> = keywords(&req.answer_text).into_iter().collect();
        let mut results = Vec::new();
        let mut missing = Vec::new();
        for item in &req.rubric {
            let awarded = if req.question_type == "mcq" {
                let mut a = req.selected_choice_ids.clone();
                let mut b = req.correct_choice_ids.clone();
                a.sort();
                b.sort();
                if !a.is_empty() && a == b { item.points } else { 0.0 }
            } else {
                let kws = keywords(&item.expected);
                let hit: Vec<&String> = kws.iter().filter(|k| answer_words.contains(*k) || answer_l.contains(k.as_str())).collect();
                let ratio = if kws.is_empty() { 0.0 } else { hit.len() as f64 / kws.len() as f64 };
                if ratio >= 0.6 {
                    item.points
                } else if ratio >= 0.3 {
                    (item.points / 2.0 * 2.0).floor() / 2.0
                } else {
                    0.0
                }
            };
            if awarded < item.points {
                missing.push(item.expected.clone());
            }
            let evidence: Vec<String> = keywords(&item.expected).into_iter().filter(|k| answer_l.contains(k.as_str())).take(4).collect();
            results.push(RubricResult {
                rubric_item_id: item.id.clone(),
                awarded_points: if invalid { item.points + 10.0 } else { awarded },
                evidence_from_answer: evidence.join(", "),
                explanation: "Demo grading: compares key words in your answer with the rubric. It is not a real assessment.".into(),
            });
        }
        // The second demo rubric item ("Uses the course's own terms …") is a marking criterion, not part of the answer.
        let correct = req.rubric.iter().filter(|r| !r.expected.starts_with("Uses the course's own terms")).map(|r| r.expected.clone()).collect::<Vec<_>>().join(" ");
        let draft = EvaluationDraft {
            schema_version: SCHEMA_VERSION,
            rubric_results: results,
            missing_elements: vec![],
            feedback: if missing.is_empty() { "Demo: your answer mentions the key terms of every rubric item.".into() } else { format!("Demo: {} rubric {} not clearly covered.", missing.len(), if missing.len() == 1 { "item was" } else { "items were" }) },
            correct_answer: correct,
            simple_explanation: String::new(),
            example: String::new(),
            sources: req.context.evidence.iter().take(2).map(src).collect(),
            suggested_follow_up: missing.first().map(|m| format!("Explain: {m}")),
            confidence: "low".into(),
        };
        Ok(Generated { value: draft, meta: meta(prompts::EXAMINER_GRADE.version) })
    }

    pub fn propose_tasks(&self, req: &TaskRequest) -> AppResult<Generated<TaskProposalBatch>> {
        self.check_failure()?;
        let t = req.title.trim();
        let tasks = vec![
            TaskProposal { title: format!("{t} — read the brief and rubric"), completion_criteria: "Requirements listed in your own words".into(), task_type: "reading".into(), estimate_minutes: 30 },
            TaskProposal { title: format!("{t} — research and outline"), completion_criteria: "Outline with sources for each section".into(), task_type: "research".into(), estimate_minutes: 120 },
            TaskProposal { title: format!("{t} — first draft"), completion_criteria: "Complete draft of every section".into(), task_type: "writing".into(), estimate_minutes: 180 },
            TaskProposal { title: format!("{t} — revise against the rubric"), completion_criteria: "Each rubric criterion checked".into(), task_type: "review".into(), estimate_minutes: 60 },
        ];
        Ok(Generated { value: TaskProposalBatch { schema_version: SCHEMA_VERSION, tasks }, meta: meta(prompts::PLANNER.version) })
    }

    pub fn propose_cheat_entry(&self, req: &CheatRequest) -> AppResult<Generated<CheatEntryProposal>> {
        self.check_failure()?;
        let material = req.material.trim();
        let title = req.hint_title.clone().unwrap_or_else(|| first_sentence(material).chars().take(80).collect());
        let body = sentences(material).into_iter().take(4).map(|s| format!("- {s}")).collect::<Vec<_>>().join("\n");
        let p = CheatEntryProposal {
            schema_version: SCHEMA_VERSION,
            title: if title.trim().is_empty() { "Untitled entry".into() } else { title },
            category: concept_type(material).replace("other", "explanation"),
            body: if body.is_empty() { material.chars().take(1000).collect() } else { body },
            sources: req.context.evidence.iter().take(1).map(src).collect(),
        };
        Ok(Generated { value: p, meta: meta(prompts::CHEATSHEET.version) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ai::AiContext;

    fn ev(id: &str, text: &str, examinable: bool) -> Evidence {
        Evidence {
            label: format!("S{id}"),
            chunk_id: id.into(),
            document_version_id: format!("v{id}"),
            document_id: "d".into(),
            document_name: "Lecture 5 slides".into(),
            page_index: 8,
            page_label: "9".into(),
            examinable,
            text: text.into(),
        }
    }

    fn ctx() -> AiContext {
        AiContext {
            evidence: vec![
                ev("1", "The NPV rule accepts projects with positive net present value. It discounts all future cash flows at the cost of capital.", true),
                ev("2", "The IRR rule accepts projects whose internal rate of return exceeds the hurdle rate. Conflicts arise for mutually exclusive projects.", true),
            ],
            policy: "strict".into(),
            ..Default::default()
        }
    }

    #[test]
    fn demo_questions_validate_and_cite_real_chunks() {
        let m = MockProvider::default();
        let r = QuestionRequest {
            request_id: "q".into(),
            context: ctx(),
            count: 3,
            question_types: vec!["written".into()],
            topics: vec![],
            focus: "definitions".into(),
            max_points: 4.0,
            difficulty: None,
            avoid: vec![],
        };
        let out = m.generate_questions(&r).unwrap();
        assert!(out.meta.is_demo);
        assert!(!out.value.questions.is_empty());
        let rules = QuestionRules { evidence: &r.context.evidence, allowed_topic_ids: &[], require_examinable_source: true, max_points_limit: 20.0 };
        for q in &out.value.questions {
            validate_question(q, &rules).unwrap();
        }
    }

    #[test]
    fn injected_invalid_output_is_caught_by_validators() {
        let m = MockProvider::with_failure(Some(InjectedFailure::InvalidOutput));
        let r = QuestionRequest { request_id: "q".into(), context: ctx(), count: 1, question_types: vec!["written".into()], topics: vec![], focus: "x".into(), max_points: 4.0, difficulty: None, avoid: vec![] };
        let out = m.generate_questions(&r).unwrap();
        let rules = QuestionRules { evidence: &r.context.evidence, allowed_topic_ids: &[], require_examinable_source: false, max_points_limit: 20.0 };
        assert!(validate_question(&out.value.questions[0], &rules).is_err());
    }

    #[test]
    fn demo_grading_is_bounded_and_partial() {
        let m = MockProvider::default();
        let r = EvaluationRequest {
            request_id: "e".into(),
            context: ctx(),
            question_text: "Explain NPV".into(),
            question_type: "written".into(),
            rubric: vec![
                RubricItemDraft { id: "r1".into(), expected: "Discounts future cash flows at the cost of capital".into(), points: 2.0, topic_id: None },
                RubricItemDraft { id: "r2".into(), expected: "Accept positive net present value projects".into(), points: 2.0, topic_id: None },
            ],
            choices: vec![],
            correct_choice_ids: vec![],
            answer_text: "NPV discounts future cash flows using the cost of capital.".into(),
            selected_choice_ids: vec![],
            max_points: 4.0,
        };
        let out = m.evaluate_answer(&r).unwrap();
        let spec: Vec<RubricSpec> = r.rubric.iter().map(|i| RubricSpec { id: i.id.clone(), points: i.points }).collect();
        validate_evaluation(&out.value, &spec, &r.context.evidence).unwrap();
        let s = score(&out.value);
        assert!(s > 0.0 && s < 4.0, "partial credit expected, got {s}");
    }

    #[tokio::test]
    async fn quota_failure_is_surfaced_not_hidden() {
        let m = MockProvider::with_failure(Some(InjectedFailure::Quota));
        let req = ChatRequest { request_id: "c".into(), context: ctx(), history: vec![], message: "npv".into() };
        let err = m.stream_chat(&req, &CancelFlag::new(), &mut |_| {}).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::QuotaExhausted);
    }
}
