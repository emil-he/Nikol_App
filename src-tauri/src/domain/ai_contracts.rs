//! Structured AI contracts (spec §6.3) and their deterministic validators.
//!
//! The model *proposes*; these validators decide. Anything that fails is
//! rejected before it can be persisted (T05). Scores are always computed by the
//! backend from bounded per-item awards — never taken from model output.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const SCHEMA_VERSION: u32 = 1;
pub const QUESTION_TYPES: [&str; 4] = ["written", "mcq", "case", "calculation"];
pub const CONCEPT_TYPES: [&str; 11] =
    ["definition", "comparison", "framework", "list", "case", "formula", "graph", "procedure", "exception", "application", "other"];
pub const CHEAT_CATEGORIES: [&str; 9] =
    ["definition", "comparison", "list", "procedure", "formula", "case", "explanation", "mnemonic", "custom"];
const EPS: f64 = 1e-6;

// ---------------------------------------------------------------------------
// Evidence supplied to the model (trusted, assembled by the backend)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    /// Short label used in prompts and citations, e.g. "S3".
    pub label: String,
    pub chunk_id: String,
    pub document_version_id: String,
    pub document_id: String,
    pub document_name: String,
    pub page_index: i64,
    pub page_label: String,
    pub examinable: bool,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceRef {
    pub document_version_id: String,
    pub chunk_id: String,
    pub page_index: i64,
}

// ---------------------------------------------------------------------------
// Validation issue reporting
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub field: String,
    pub problem: String,
}

fn issue(field: impl Into<String>, problem: impl Into<String>) -> Issue {
    Issue { field: field.into(), problem: problem.into() }
}

pub type Validation = Result<(), Vec<Issue>>;

fn finish(issues: Vec<Issue>) -> Validation {
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

fn check_sources(sources: &[SourceRef], evidence: &[Evidence], field: &str, issues: &mut Vec<Issue>) {
    for (i, s) in sources.iter().enumerate() {
        match evidence.iter().find(|e| e.chunk_id == s.chunk_id) {
            None => issues.push(issue(format!("{field}[{i}]"), "cites a chunk that was not supplied as evidence")),
            Some(e) if e.document_version_id != s.document_version_id || e.page_index != s.page_index => {
                issues.push(issue(format!("{field}[{i}]"), "document version or page does not match the cited chunk"))
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Text normalization and duplicate detection
// ---------------------------------------------------------------------------

/// Lowercase, strip punctuation, collapse whitespace. Used for exact-duplicate keys.
pub fn normalize_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            for l in c.to_lowercase() {
                out.push(l);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim_end().to_string()
}

/// Jaccard similarity of word sets (0..=1) for near-duplicate warnings.
pub fn similarity(a: &str, b: &str) -> f64 {
    let na = normalize_text(a);
    let nb = normalize_text(b);
    let sa: HashSet<&str> = na.split(' ').filter(|w| !w.is_empty()).collect();
    let sb: HashSet<&str> = nb.split(' ').filter(|w| !w.is_empty()).collect();
    if sa.is_empty() && sb.is_empty() {
        return 1.0;
    }
    let inter = sa.intersection(&sb).count() as f64;
    let union = sa.union(&sb).count() as f64;
    inter / union
}

pub const NEAR_DUPLICATE_THRESHOLD: f64 = 0.8;

// ---------------------------------------------------------------------------
// Question generation contract
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RubricItemDraft {
    pub id: String,
    pub expected: String,
    pub points: f64,
    #[serde(default)]
    pub topic_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceDraft {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedQuestion {
    pub schema_version: u32,
    pub question_text: String,
    #[serde(rename = "type")]
    pub qtype: String,
    #[serde(default)]
    pub topic_ids: Vec<String>,
    pub difficulty: i64,
    pub max_points: f64,
    pub rubric_items: Vec<RubricItemDraft>,
    #[serde(default)]
    pub choices: Option<Vec<ChoiceDraft>>,
    #[serde(default)]
    pub correct_choice_ids: Option<Vec<String>>,
    pub sources: Vec<SourceRef>,
    #[serde(default)]
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuestionBatch {
    pub schema_version: u32,
    pub questions: Vec<GeneratedQuestion>,
}

pub struct QuestionRules<'a> {
    pub evidence: &'a [Evidence],
    pub allowed_topic_ids: &'a [String],
    /// When examinable sources exist (strict / exam-only scope), every question
    /// must cite at least one examinable chunk (spec §5.2, T04).
    pub require_examinable_source: bool,
    pub max_points_limit: f64,
}

pub fn validate_question(q: &GeneratedQuestion, rules: &QuestionRules) -> Validation {
    let mut issues = Vec::new();
    if q.schema_version != SCHEMA_VERSION {
        issues.push(issue("schemaVersion", format!("expected {SCHEMA_VERSION}")));
    }
    let text_len = q.question_text.trim().chars().count();
    if text_len == 0 {
        issues.push(issue("questionText", "is empty"));
    } else if text_len > 4000 {
        issues.push(issue("questionText", "is longer than 4000 characters"));
    }
    if !QUESTION_TYPES.contains(&q.qtype.as_str()) {
        issues.push(issue("type", format!("'{}' is not one of {:?}", q.qtype, QUESTION_TYPES)));
    }
    if !(1..=5).contains(&q.difficulty) {
        issues.push(issue("difficulty", "must be 1–5"));
    }
    if !(q.max_points > 0.0 && q.max_points <= rules.max_points_limit) || !q.max_points.is_finite() {
        issues.push(issue("maxPoints", format!("must be > 0 and ≤ {}", rules.max_points_limit)));
    }
    for (i, t) in q.topic_ids.iter().enumerate() {
        if !rules.allowed_topic_ids.contains(t) {
            issues.push(issue(format!("topicIds[{i}]"), "is not a topic of this course"));
        }
    }
    // Rubric
    if q.rubric_items.is_empty() {
        issues.push(issue("rubricItems", "must contain at least one item"));
    }
    if q.rubric_items.len() > 12 {
        issues.push(issue("rubricItems", "has more than 12 items"));
    }
    let mut ids = HashSet::new();
    let mut sum = 0.0;
    for (i, r) in q.rubric_items.iter().enumerate() {
        if r.id.trim().is_empty() || !ids.insert(r.id.clone()) {
            issues.push(issue(format!("rubricItems[{i}].id"), "is empty or duplicated"));
        }
        if r.expected.trim().is_empty() {
            issues.push(issue(format!("rubricItems[{i}].expected"), "is empty"));
        }
        if !(r.points > 0.0) || !r.points.is_finite() {
            issues.push(issue(format!("rubricItems[{i}].points"), "must be positive"));
        }
        if let Some(t) = &r.topic_id {
            if !rules.allowed_topic_ids.contains(t) {
                issues.push(issue(format!("rubricItems[{i}].topicId"), "is not a topic of this course"));
            }
        }
        sum += r.points;
    }
    if !q.rubric_items.is_empty() && (sum - q.max_points).abs() > EPS {
        issues.push(issue("rubricItems", format!("points sum to {sum} but maxPoints is {}", q.max_points)));
    }
    // Choices
    let choices = q.choices.as_deref().unwrap_or(&[]);
    let correct = q.correct_choice_ids.as_deref().unwrap_or(&[]);
    if q.qtype == "mcq" {
        if !(2..=6).contains(&choices.len()) {
            issues.push(issue("choices", "multiple choice needs 2–6 options"));
        }
        let mut cids = HashSet::new();
        let mut ctexts = HashSet::new();
        for (i, c) in choices.iter().enumerate() {
            if c.id.trim().is_empty() || !cids.insert(c.id.clone()) {
                issues.push(issue(format!("choices[{i}].id"), "is empty or duplicated"));
            }
            let n = normalize_text(&c.text);
            if n.is_empty() || !ctexts.insert(n) {
                issues.push(issue(format!("choices[{i}].text"), "is empty or duplicates another option"));
            }
        }
        if correct.is_empty() {
            issues.push(issue("correctChoiceIds", "must name at least one correct option"));
        }
        for (i, c) in correct.iter().enumerate() {
            if !cids.contains(c) {
                issues.push(issue(format!("correctChoiceIds[{i}]"), "is not one of the choices"));
            }
        }
    } else if !choices.is_empty() || !correct.is_empty() {
        issues.push(issue("choices", "only multiple-choice questions may have options"));
    }
    // Sources
    if q.sources.is_empty() {
        issues.push(issue("sources", "a source-grounded question must cite at least one supplied chunk"));
    }
    check_sources(&q.sources, rules.evidence, "sources", &mut issues);
    if rules.require_examinable_source
        && !q.sources.iter().any(|s| rules.evidence.iter().any(|e| e.chunk_id == s.chunk_id && e.examinable))
    {
        issues.push(issue("sources", "must cite examinable material; supporting documents may explain but not set scope"));
    }
    finish(issues)
}

/// Outcome of screening a generated batch against each other and existing questions.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenedQuestion {
    pub question: GeneratedQuestion,
    pub normalized_text: String,
    /// Highest similarity to an existing question (for a near-duplicate warning).
    pub near_duplicate_of: Option<(String, f64)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectedQuestion {
    pub index: usize,
    pub issues: Vec<Issue>,
}

/// Validate a batch, drop exact duplicates (within the batch and against
/// `existing`: (id, text)) and annotate near-duplicates.
pub fn screen_questions(
    batch: &[GeneratedQuestion],
    rules: &QuestionRules,
    existing: &[(String, String)],
) -> (Vec<ScreenedQuestion>, Vec<RejectedQuestion>) {
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    let mut seen: HashSet<String> = existing.iter().map(|(_, t)| normalize_text(t)).collect();
    for (index, q) in batch.iter().enumerate() {
        if let Err(issues) = validate_question(q, rules) {
            rejected.push(RejectedQuestion { index, issues });
            continue;
        }
        let normalized_text = normalize_text(&q.question_text);
        if !seen.insert(normalized_text.clone()) {
            rejected.push(RejectedQuestion { index, issues: vec![issue("questionText", "exact duplicate of an existing question")] });
            continue;
        }
        let near = existing
            .iter()
            .map(|(id, t)| (id.clone(), similarity(t, &q.question_text)))
            .filter(|(_, s)| *s >= NEAR_DUPLICATE_THRESHOLD)
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        accepted.push(ScreenedQuestion { question: q.clone(), normalized_text, near_duplicate_of: near });
    }
    (accepted, rejected)
}

// ---------------------------------------------------------------------------
// Evaluation contract
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RubricResult {
    pub rubric_item_id: String,
    pub awarded_points: f64,
    #[serde(default)]
    pub evidence_from_answer: String,
    #[serde(default)]
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationDraft {
    pub schema_version: u32,
    pub rubric_results: Vec<RubricResult>,
    #[serde(default)]
    pub missing_elements: Vec<String>,
    #[serde(default)]
    pub feedback: String,
    #[serde(default)]
    pub correct_answer: String,
    #[serde(default)]
    pub simple_explanation: String,
    #[serde(default)]
    pub example: String,
    #[serde(default)]
    pub sources: Vec<SourceRef>,
    #[serde(default)]
    pub suggested_follow_up: Option<String>,
    pub confidence: String,
}

/// Rubric item as stored (id, points) for validating an evaluation.
#[derive(Debug, Clone)]
pub struct RubricSpec {
    pub id: String,
    pub points: f64,
}

pub fn validate_evaluation(e: &EvaluationDraft, rubric: &[RubricSpec], evidence: &[Evidence]) -> Validation {
    let mut issues = Vec::new();
    if e.schema_version != SCHEMA_VERSION {
        issues.push(issue("schemaVersion", format!("expected {SCHEMA_VERSION}")));
    }
    if !matches!(e.confidence.as_str(), "low" | "medium" | "high") {
        issues.push(issue("confidence", "must be low, medium or high"));
    }
    let mut seen = HashSet::new();
    for (i, r) in e.rubric_results.iter().enumerate() {
        match rubric.iter().find(|s| s.id == r.rubric_item_id) {
            None => issues.push(issue(format!("rubricResults[{i}].rubricItemId"), "is not a rubric item of this question")),
            Some(spec) => {
                if !r.awarded_points.is_finite() || r.awarded_points < -EPS || r.awarded_points > spec.points + EPS {
                    issues.push(issue(format!("rubricResults[{i}].awardedPoints"), format!("must be between 0 and {}", spec.points)));
                }
            }
        }
        if !seen.insert(r.rubric_item_id.clone()) {
            issues.push(issue(format!("rubricResults[{i}]"), "duplicates a rubric item"));
        }
    }
    for spec in rubric {
        if !seen.contains(&spec.id) {
            issues.push(issue("rubricResults", format!("missing a result for rubric item {}", spec.id)));
        }
    }
    check_sources(&e.sources, evidence, "sources", &mut issues);
    finish(issues)
}

/// Backend-computed score: sum of (validated, bounded) awards.
pub fn score(e: &EvaluationDraft) -> f64 {
    let s: f64 = e.rubric_results.iter().map(|r| r.awarded_points.max(0.0)).sum();
    (s * 1000.0).round() / 1000.0
}

// ---------------------------------------------------------------------------
// Topic inventory contract
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InventoryTopic {
    pub title: String,
    pub concept_type: String,
    #[serde(default)]
    pub difficulty: Option<i64>,
    /// Evidence labels or chunk ids the topic is grounded in.
    pub source_chunk_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InventoryProposal {
    pub schema_version: u32,
    pub topics: Vec<InventoryTopic>,
}

/// Validate inventory proposals: returns accepted topics (deduplicated against
/// `existing_titles`) and per-topic issues for the rest.
pub fn screen_inventory(p: &InventoryProposal, evidence: &[Evidence], existing_titles: &[String]) -> (Vec<InventoryTopic>, Vec<(usize, Vec<Issue>)>) {
    let mut ok = Vec::new();
    let mut bad = Vec::new();
    let mut seen: HashSet<String> = existing_titles.iter().map(|t| normalize_text(t)).collect();
    for (i, t) in p.topics.iter().enumerate() {
        let mut issues = Vec::new();
        let n = t.title.trim().chars().count();
        if n == 0 || n > 300 {
            issues.push(issue("title", "must be 1–300 characters"));
        }
        if !CONCEPT_TYPES.contains(&t.concept_type.as_str()) {
            issues.push(issue("conceptType", "unknown concept type"));
        }
        if let Some(d) = t.difficulty {
            if !(1..=5).contains(&d) {
                issues.push(issue("difficulty", "must be 1–5"));
            }
        }
        if t.source_chunk_ids.is_empty() {
            issues.push(issue("sourceChunkIds", "a topic must be linked to evidence"));
        }
        for c in &t.source_chunk_ids {
            if !evidence.iter().any(|e| &e.chunk_id == c) {
                issues.push(issue("sourceChunkIds", "cites a chunk that was not supplied"));
            }
        }
        if issues.is_empty() && !seen.insert(normalize_text(&t.title)) {
            issues.push(issue("title", "duplicates an existing topic"));
        }
        if issues.is_empty() {
            ok.push(t.clone());
        } else {
            bad.push((i, issues));
        }
    }
    (ok, bad)
}

// ---------------------------------------------------------------------------
// Task proposals and cheat-sheet entry proposals
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskProposal {
    pub title: String,
    pub completion_criteria: String,
    pub task_type: String,
    pub estimate_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskProposalBatch {
    pub schema_version: u32,
    pub tasks: Vec<TaskProposal>,
}

pub fn validate_tasks(b: &TaskProposalBatch) -> Validation {
    const TYPES: [&str; 9] = ["reading", "active_recall", "review", "practice", "writing", "research", "mock", "final_review", "other"];
    let mut issues = Vec::new();
    if b.tasks.is_empty() || b.tasks.len() > 20 {
        issues.push(issue("tasks", "must contain 1–20 tasks"));
    }
    for (i, t) in b.tasks.iter().enumerate() {
        if t.title.trim().is_empty() || t.title.chars().count() > 200 {
            issues.push(issue(format!("tasks[{i}].title"), "must be 1–200 characters"));
        }
        if !TYPES.contains(&t.task_type.as_str()) {
            issues.push(issue(format!("tasks[{i}].taskType"), "unknown task type"));
        }
        if !(5..=24 * 60).contains(&t.estimate_minutes) {
            issues.push(issue(format!("tasks[{i}].estimateMinutes"), "must be 5–1440"));
        }
    }
    finish(issues)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CheatEntryProposal {
    pub schema_version: u32,
    pub title: String,
    pub category: String,
    /// Plain text / light Markdown body; the cheat-sheet service sanitizes before storing.
    pub body: String,
    #[serde(default)]
    pub sources: Vec<SourceRef>,
}

pub fn validate_cheat_entry(c: &CheatEntryProposal, evidence: &[Evidence]) -> Validation {
    let mut issues = Vec::new();
    if c.title.trim().is_empty() || c.title.chars().count() > 200 {
        issues.push(issue("title", "must be 1–200 characters"));
    }
    if !CHEAT_CATEGORIES.contains(&c.category.as_str()) {
        issues.push(issue("category", "unknown category"));
    }
    if c.body.trim().is_empty() || c.body.chars().count() > 8000 {
        issues.push(issue("body", "must be 1–8000 characters"));
    }
    check_sources(&c.sources, evidence, "sources", &mut issues);
    finish(issues)
}

// ---------------------------------------------------------------------------
// JSON extraction from model text (fallback when json_schema output is unavailable)
// ---------------------------------------------------------------------------

/// Extract the first top-level JSON object from model text, tolerating code fences
/// and leading/trailing prose. Returns `None` when no balanced object exists.
pub fn extract_json_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: &str, examinable: bool) -> Evidence {
        Evidence {
            label: format!("S-{id}"),
            chunk_id: id.into(),
            document_version_id: format!("v-{id}"),
            document_id: format!("d-{id}"),
            document_name: "Lecture 1".into(),
            page_index: 2,
            page_label: "3".into(),
            examinable,
            text: "WACC is the weighted average cost of capital.".into(),
        }
    }

    fn src(id: &str) -> SourceRef {
        SourceRef { document_version_id: format!("v-{id}"), chunk_id: id.into(), page_index: 2 }
    }

    fn good_q() -> GeneratedQuestion {
        GeneratedQuestion {
            schema_version: 1,
            question_text: "Define WACC and name its components.".into(),
            qtype: "written".into(),
            topic_ids: vec!["t1".into()],
            difficulty: 2,
            max_points: 3.0,
            rubric_items: vec![
                RubricItemDraft { id: "r1".into(), expected: "Weighted average of costs".into(), points: 2.0, topic_id: Some("t1".into()) },
                RubricItemDraft { id: "r2".into(), expected: "Debt and equity".into(), points: 1.0, topic_id: None },
            ],
            choices: None,
            correct_choice_ids: None,
            sources: vec![src("c1")],
            rationale: String::new(),
        }
    }

    fn rules<'a>(evidence: &'a [Evidence], topics: &'a [String], exam: bool) -> QuestionRules<'a> {
        QuestionRules { evidence, allowed_topic_ids: topics, require_examinable_source: exam, max_points_limit: 20.0 }
    }

    #[test]
    fn valid_question_passes() {
        let e = vec![ev("c1", true)];
        let t = vec!["t1".to_string()];
        assert!(validate_question(&good_q(), &rules(&e, &t, true)).is_ok());
    }

    #[test]
    fn fabricated_chunk_and_bad_points_are_rejected() {
        let e = vec![ev("c1", true)];
        let t = vec!["t1".to_string()];
        let mut q = good_q();
        q.sources = vec![src("invented")];
        q.max_points = 5.0;
        q.topic_ids = vec!["other-course-topic".into()];
        let issues = validate_question(&q, &rules(&e, &t, false)).unwrap_err();
        let fields: Vec<_> = issues.iter().map(|i| i.field.as_str()).collect();
        assert!(fields.contains(&"sources[0]"));
        assert!(fields.contains(&"rubricItems"));
        assert!(fields.contains(&"topicIds[0]"));
    }

    #[test]
    fn mcq_choices_are_checked() {
        let e = vec![ev("c1", true)];
        let t: Vec<String> = vec!["t1".into()];
        let mut q = good_q();
        q.qtype = "mcq".into();
        q.choices = Some(vec![ChoiceDraft { id: "a".into(), text: "Debt".into() }, ChoiceDraft { id: "b".into(), text: "debt!".into() }]);
        q.correct_choice_ids = Some(vec!["z".into()]);
        let issues = validate_question(&q, &rules(&e, &t, false)).unwrap_err();
        assert!(issues.iter().any(|i| i.field == "choices[1].text"));
        assert!(issues.iter().any(|i| i.field == "correctChoiceIds[0]"));
        // non-mcq with choices
        let mut w = good_q();
        w.choices = Some(vec![ChoiceDraft { id: "a".into(), text: "x".into() }]);
        assert!(validate_question(&w, &rules(&e, &t, false)).is_err());
    }

    #[test]
    fn supporting_notes_cannot_set_exam_scope() {
        // T04: only a non-examinable (supporting) chunk is cited.
        let e = vec![ev("slide", true), ev("notes", false)];
        let t = vec!["t1".to_string()];
        let mut q = good_q();
        q.sources = vec![src("notes")];
        let issues = validate_question(&q, &rules(&e, &t, true)).unwrap_err();
        assert!(issues.iter().any(|i| i.problem.contains("examinable")));
        q.sources = vec![src("notes"), src("slide")];
        assert!(validate_question(&q, &rules(&e, &t, true)).is_ok());
    }

    #[test]
    fn duplicates_rejected_and_near_duplicates_flagged() {
        let e = vec![ev("c1", true)];
        let t = vec!["t1".to_string()];
        let mut q2 = good_q();
        q2.question_text = "DEFINE wacc, and name its components!".into(); // exact after normalization
        let mut q3 = good_q();
        q3.question_text = "Define WACC and name all its components.".into(); // near
        let existing = vec![("q-old".to_string(), "Define WACC and name its components".to_string())];
        let (ok, bad) = screen_questions(&[good_q(), q2, q3], &rules(&e, &t, false), &existing);
        assert_eq!(bad.len(), 2, "both exact duplicates rejected");
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].near_duplicate_of.as_ref().unwrap().0, "q-old");
    }

    #[test]
    fn evaluation_awards_are_bounded_and_score_is_backend_computed() {
        let e = vec![ev("c1", true)];
        let rubric = vec![RubricSpec { id: "r1".into(), points: 2.0 }, RubricSpec { id: "r2".into(), points: 1.0 }];
        let mut ev_draft = EvaluationDraft {
            schema_version: 1,
            rubric_results: vec![
                RubricResult { rubric_item_id: "r1".into(), awarded_points: 2.0, evidence_from_answer: "".into(), explanation: "".into() },
                RubricResult { rubric_item_id: "r2".into(), awarded_points: 0.5, evidence_from_answer: "".into(), explanation: "".into() },
            ],
            missing_elements: vec![],
            feedback: "".into(),
            correct_answer: "".into(),
            simple_explanation: "".into(),
            example: "".into(),
            sources: vec![src("c1")],
            suggested_follow_up: None,
            confidence: "medium".into(),
        };
        assert!(validate_evaluation(&ev_draft, &rubric, &e).is_ok());
        assert_eq!(score(&ev_draft), 2.5);
        ev_draft.rubric_results[1].awarded_points = 7.0; // T05: invalid score
        assert!(validate_evaluation(&ev_draft, &rubric, &e).is_err());
        ev_draft.rubric_results[1].awarded_points = 1.0;
        ev_draft.rubric_results.pop(); // missing r2
        assert!(validate_evaluation(&ev_draft, &rubric, &e).is_err());
    }

    #[test]
    fn inventory_requires_evidence_and_dedupes() {
        let e = vec![ev("c1", true)];
        let p = InventoryProposal {
            schema_version: 1,
            topics: vec![
                InventoryTopic { title: "WACC".into(), concept_type: "definition".into(), difficulty: None, source_chunk_ids: vec!["c1".into()] },
                InventoryTopic { title: "wacc".into(), concept_type: "definition".into(), difficulty: None, source_chunk_ids: vec!["c1".into()] },
                InventoryTopic { title: "Ghost".into(), concept_type: "definition".into(), difficulty: None, source_chunk_ids: vec!["zz".into()] },
                InventoryTopic { title: "Odd".into(), concept_type: "vibes".into(), difficulty: None, source_chunk_ids: vec!["c1".into()] },
            ],
        };
        let (ok, bad) = screen_inventory(&p, &e, &[]);
        assert_eq!(ok.len(), 1);
        assert_eq!(bad.len(), 3);
    }

    #[test]
    fn json_extraction_handles_fences_and_braces_in_strings() {
        let t = "Here you go:\n```json\n{\"a\": \"x } y\", \"b\": {\"c\": 1}}\n```\nThanks";
        assert_eq!(extract_json_object(t), Some("{\"a\": \"x } y\", \"b\": {\"c\": 1}}"));
        assert_eq!(extract_json_object("no json"), None);
        assert_eq!(extract_json_object("{\"unterminated\": 1"), None);
    }

    #[test]
    fn similarity_bounds() {
        assert_eq!(similarity("a b c", "a b c"), 1.0);
        assert!(similarity("NPV rule", "IRR rule") < 0.5);
    }
}
