//! Mastery, attempt classification and revision intervals (spec §7.2, §8).
//!
//! Pure and deterministic: callers pass thresholds, timestamps and local days.
//! These rules are documented defaults (ADR-0011), not a validated learning model.
//!
//! * Mastery is based on demonstrated understanding: only **independent** attempts
//!   count; assisted attempts (hint, revealed answer, immediate correction,
//!   follow-ups) never promote, and time spent never counts.
//! * `relearn` < `relearn_below` ≤ `redo` < `pass_at` ≤ `mastered_revisit`;
//!   `mastered` needs a second independent pass on a different local day at least
//!   `min_gap` later, with no failed independent attempt in between. A poor
//!   independent retest demotes.

use chrono::NaiveDate;
use serde::Serialize;

pub const DAY_MS: i64 = 86_400_000;
pub const HOUR_MS: i64 = 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    NotTested,
    Relearn,
    Redo,
    MasteredRevisit,
    Mastered,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::NotTested => "not_tested",
            Status::Relearn => "relearn",
            Status::Redo => "redo",
            Status::MasteredRevisit => "mastered_revisit",
            Status::Mastered => "mastered",
        }
    }
    pub fn parse(s: &str) -> Status {
        match s {
            "relearn" => Status::Relearn,
            "redo" => Status::Redo,
            "mastered_revisit" => Status::MasteredRevisit,
            "mastered" => Status::Mastered,
            _ => Status::NotTested,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Thresholds {
    pub relearn_below: f64,
    pub pass_at: f64,
    pub min_gap_ms: i64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self { relearn_below: 0.5, pass_at: 0.9, min_gap_ms: 24 * HOUR_MS }
    }
}

/// One graded attempt as evidence for a subject (question or topic).
#[derive(Debug, Clone)]
pub struct EvidencePoint {
    pub attempt_id: String,
    pub question_id: String,
    /// Score ratio 0..=1 for this subject.
    pub ratio: f64,
    pub independent: bool,
    pub at_ms: i64,
    pub local_day: NaiveDate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub status: Status,
    pub reason: String,
    pub evidence_attempt_ids: Vec<String>,
    pub first_independent_ratio: Option<f64>,
    pub latest_independent_ratio: Option<f64>,
    pub latest_independent_at: Option<i64>,
}

fn pct(r: f64) -> String {
    format!("{}%", (r * 100.0).round() as i64)
}

/// Compute a subject's status from its evidence (any order).
pub fn evaluate(points: &[EvidencePoint], t: &Thresholds) -> Outcome {
    let mut ind: Vec<&EvidencePoint> = points.iter().filter(|p| p.independent).collect();
    ind.sort_by(|a, b| a.at_ms.cmp(&b.at_ms).then(a.attempt_id.cmp(&b.attempt_id)));
    let Some(latest) = ind.last().copied() else {
        let reason = if points.is_empty() { "No graded attempts yet." } else { "Only assisted attempts so far; they do not count toward mastery." };
        return Outcome {
            status: Status::NotTested,
            reason: reason.into(),
            evidence_attempt_ids: vec![],
            first_independent_ratio: None,
            latest_independent_ratio: None,
            latest_independent_at: None,
        };
    };
    let first = ind[0];
    let base = |status: Status, reason: String, evidence: Vec<String>| Outcome {
        status,
        reason,
        evidence_attempt_ids: evidence,
        first_independent_ratio: Some(first.ratio),
        latest_independent_ratio: Some(latest.ratio),
        latest_independent_at: Some(latest.at_ms),
    };
    if latest.ratio < t.relearn_below {
        return base(Status::Relearn, format!("Latest independent score {} is below {}.", pct(latest.ratio), pct(t.relearn_below)), vec![latest.attempt_id.clone()]);
    }
    if latest.ratio < t.pass_at {
        return base(Status::Redo, format!("Latest independent score {} is below the pass mark {}.", pct(latest.ratio), pct(t.pass_at)), vec![latest.attempt_id.clone()]);
    }
    // Passing streak since the most recent independent failure.
    let start = ind.iter().rposition(|p| p.ratio < t.pass_at).map(|i| i + 1).unwrap_or(0);
    let streak = &ind[start..];
    let earlier = streak
        .iter()
        .filter(|p| latest.at_ms - p.at_ms >= t.min_gap_ms && p.local_day != latest.local_day)
        // Prefer a different question covering the same subject.
        .max_by_key(|p| (p.question_id != latest.question_id, p.at_ms));
    match earlier {
        Some(e) => {
            let note = if e.question_id != latest.question_id { " on a different question" } else { " on the same question" };
            base(
                Status::Mastered,
                format!("Two independent passes on different days{note} ({} and {}).", pct(e.ratio), pct(latest.ratio)),
                vec![e.attempt_id.clone(), latest.attempt_id.clone()],
            )
        }
        None => base(
            Status::MasteredRevisit,
            format!("Independent pass ({}); needs a second independent pass on another day to count as mastered.", pct(latest.ratio)),
            vec![latest.attempt_id.clone()],
        ),
    }
}

/// A graded rubric item for per-topic attribution.
#[derive(Debug, Clone)]
pub struct RubricOutcome {
    pub topic_id: Option<String>,
    pub points: f64,
    pub awarded: f64,
}

/// Per-topic ratios for one attempt (spec §8: multi-topic questions update a
/// topic only when rubric items map to it). Returns (topic ratios, ambiguous topics).
pub fn topic_ratios(question_topics: &[String], items: &[RubricOutcome]) -> (Vec<(String, f64)>, Vec<String>) {
    let mut topics: Vec<String> = question_topics.to_vec();
    for i in items {
        if let Some(t) = &i.topic_id {
            if !topics.contains(t) {
                topics.push(t.clone());
            }
        }
    }
    let mut out = Vec::new();
    let mut ambiguous = Vec::new();
    if topics.len() == 1 {
        let total: f64 = items.iter().map(|i| i.points).sum();
        if total > 0.0 {
            out.push((topics[0].clone(), (items.iter().map(|i| i.awarded.clamp(0.0, i.points)).sum::<f64>() / total).clamp(0.0, 1.0)));
        }
        return (out, ambiguous);
    }
    for t in topics {
        let mapped: Vec<&RubricOutcome> = items.iter().filter(|i| i.topic_id.as_deref() == Some(t.as_str())).collect();
        let total: f64 = mapped.iter().map(|i| i.points).sum();
        if total > 0.0 {
            out.push((t, (mapped.iter().map(|i| i.awarded.clamp(0.0, i.points)).sum::<f64>() / total).clamp(0.0, 1.0)));
        } else {
            ambiguous.push(t);
        }
    }
    (out, ambiguous)
}

// ---------------------------------------------------------------------------
// Attempt classification (spec §7.2): decided by interaction history, never by
// model output.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct AttemptContext {
    pub i_dont_know: bool,
    pub hint_used: bool,
    pub answer_revealed: bool,
    /// Re-answer right after feedback on the same question.
    pub correction: bool,
    /// Answering a follow-up generated from feedback.
    pub follow_up: bool,
    /// Last attempt on this exact question, if any.
    pub last_on_question_ms: Option<i64>,
    /// Last attempt on any question covering the same topics, if any.
    pub last_on_topics_ms: Option<i64>,
    /// "definitions" … "mixed_weak" | "review".
    pub round_type: String,
    pub now_ms: i64,
}

pub fn classify(c: &AttemptContext) -> (&'static str, bool) {
    if c.i_dont_know {
        return ("i_dont_know", true);
    }
    if c.correction || c.follow_up {
        return ("immediate_correction", false);
    }
    if c.hint_used || c.answer_revealed {
        return ("hinted", false);
    }
    let prev = c.last_on_question_ms.or(if c.round_type == "mixed_weak" || c.round_type == "review" { c.last_on_topics_ms } else { None });
    match prev {
        None => ("first_independent", true),
        Some(p) if c.now_ms - p >= DAY_MS => ("delayed_independent_retest", true),
        Some(_) if c.round_type == "mixed_weak" => ("mixed_independent_retest", true),
        Some(_) => ("independent_retest", true),
    }
}

// ---------------------------------------------------------------------------
// Revision intervals (spec §8 defaults)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewReason {
    Incorrect,
    Partial,
    Guided,
    ScheduledReview,
}

impl ReviewReason {
    pub fn as_str(self) -> &'static str {
        match self {
            ReviewReason::Incorrect => "incorrect",
            ReviewReason::Partial => "partial",
            ReviewReason::Guided => "guided",
            ReviewReason::ScheduledReview => "scheduled_review",
        }
    }
}

/// Next automatic review after a graded attempt:
/// incorrect / partial / guided → next day; first independent pass → 2 days;
/// second (delayed) pass → 6 days. Clamped to before the next assessment when
/// possible, never in the past.
pub fn next_review(status: Status, assisted: bool, now_ms: i64, next_assessment_ms: Option<i64>) -> Option<(ReviewReason, i64)> {
    let (reason, offset) = if assisted {
        (ReviewReason::Guided, DAY_MS)
    } else {
        match status {
            Status::Relearn => (ReviewReason::Incorrect, DAY_MS),
            Status::Redo => (ReviewReason::Partial, DAY_MS),
            Status::MasteredRevisit => (ReviewReason::ScheduledReview, 2 * DAY_MS),
            Status::Mastered => (ReviewReason::ScheduledReview, 6 * DAY_MS),
            Status::NotTested => return None,
        }
    };
    Some((reason, clamp_due(now_ms + offset, now_ms, next_assessment_ms)))
}

/// Keep a review before the assessment (leaving ~18 h), but never in the past.
pub fn clamp_due(due: i64, now_ms: i64, next_assessment_ms: Option<i64>) -> i64 {
    let mut d = due.max(now_ms);
    if let Some(a) = next_assessment_ms {
        if a > now_ms {
            let latest_ok = a - 18 * HOUR_MS;
            if d > latest_ok {
                d = latest_ok.max(now_ms);
            }
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, n).unwrap()
    }
    fn p(id: &str, q: &str, ratio: f64, ind: bool, at_h: i64, d: u32) -> EvidencePoint {
        EvidencePoint { attempt_id: id.into(), question_id: q.into(), ratio, independent: ind, at_ms: at_h * HOUR_MS, local_day: day(d) }
    }
    const T: Thresholds = Thresholds { relearn_below: 0.5, pass_at: 0.9, min_gap_ms: 24 * HOUR_MS };

    #[test]
    fn untested_and_assisted_only_stay_not_tested() {
        assert_eq!(evaluate(&[], &T).status, Status::NotTested);
        let o = evaluate(&[p("a", "q", 1.0, false, 0, 1)], &T);
        assert_eq!(o.status, Status::NotTested);
        assert!(o.reason.contains("assisted"));
    }

    #[test]
    fn thresholds_map_to_relearn_redo_revisit() {
        assert_eq!(evaluate(&[p("a", "q", 0.4, true, 0, 1)], &T).status, Status::Relearn);
        assert_eq!(evaluate(&[p("a", "q", 0.5, true, 0, 1)], &T).status, Status::Redo);
        assert_eq!(evaluate(&[p("a", "q", 0.89, true, 0, 1)], &T).status, Status::Redo);
        assert_eq!(evaluate(&[p("a", "q", 0.9, true, 0, 1)], &T).status, Status::MasteredRevisit);
    }

    #[test]
    fn t08_three_of_five_then_five_of_five_keeps_both() {
        let o = evaluate(&[p("a1", "q", 0.6, true, 0, 1), p("a2", "q", 1.0, true, 2, 1)], &T);
        assert_eq!(o.status, Status::MasteredRevisit, "same day: not yet mastered");
        assert_eq!(o.first_independent_ratio, Some(0.6));
        assert_eq!(o.latest_independent_ratio, Some(1.0));
    }

    #[test]
    fn mastered_needs_second_pass_on_a_different_day_at_least_24h_later() {
        // 20 h later on the next calendar day: not enough time.
        let o = evaluate(&[p("a1", "q1", 0.95, true, 0, 1), p("a2", "q2", 0.95, true, 20, 2)], &T);
        assert_eq!(o.status, Status::MasteredRevisit);
        // 30 h later on another day: mastered, prefers a different question.
        let o = evaluate(&[p("a1", "q1", 0.95, true, 0, 1), p("a2", "q2", 1.0, true, 30, 2)], &T);
        assert_eq!(o.status, Status::Mastered);
        assert!(o.reason.contains("different question"));
        assert_eq!(o.evidence_attempt_ids, vec!["a1".to_string(), "a2".to_string()]);
    }

    #[test]
    fn t07_assisted_pass_never_promotes() {
        let o = evaluate(&[p("a1", "q", 0.95, true, 0, 1), p("a2", "q", 1.0, false, 48, 3)], &T);
        assert_eq!(o.status, Status::MasteredRevisit, "the hinted second pass does not count");
    }

    #[test]
    fn poor_independent_retest_demotes_and_breaks_the_streak() {
        let o = evaluate(&[p("a1", "q", 1.0, true, 0, 1), p("a2", "q", 1.0, true, 30, 2), p("a3", "q", 0.3, true, 60, 3)], &T);
        assert_eq!(o.status, Status::Relearn);
        // A failure between two passes breaks the streak.
        let o = evaluate(&[p("a1", "q", 1.0, true, 0, 1), p("a2", "q", 0.6, true, 30, 2), p("a3", "q", 1.0, true, 60, 3)], &T);
        assert_eq!(o.status, Status::MasteredRevisit);
    }

    #[test]
    fn multi_topic_questions_only_update_mapped_topics() {
        let items = vec![
            RubricOutcome { topic_id: Some("t1".into()), points: 2.0, awarded: 2.0 },
            RubricOutcome { topic_id: None, points: 2.0, awarded: 0.0 },
        ];
        let (r, amb) = topic_ratios(&["t1".into(), "t2".into()], &items);
        assert_eq!(r, vec![("t1".to_string(), 1.0)]);
        assert_eq!(amb, vec!["t2".to_string()]);
        // Single-topic question: all items count for the topic.
        let (r, amb) = topic_ratios(&["t1".into()], &items);
        assert_eq!(r, vec![("t1".to_string(), 0.5)]);
        assert!(amb.is_empty());
    }

    #[test]
    fn classification_follows_interaction_history() {
        let base = AttemptContext { round_type: "definitions".into(), now_ms: 100 * DAY_MS, ..Default::default() };
        assert_eq!(classify(&base), ("first_independent", true));
        assert_eq!(classify(&AttemptContext { hint_used: true, ..base.clone() }), ("hinted", false));
        assert_eq!(classify(&AttemptContext { answer_revealed: true, ..base.clone() }), ("hinted", false));
        assert_eq!(classify(&AttemptContext { correction: true, ..base.clone() }), ("immediate_correction", false));
        assert_eq!(classify(&AttemptContext { follow_up: true, ..base.clone() }), ("immediate_correction", false));
        assert_eq!(classify(&AttemptContext { i_dont_know: true, hint_used: true, ..base.clone() }), ("i_dont_know", true));
        let prev = Some(base.now_ms - 2 * HOUR_MS);
        assert_eq!(classify(&AttemptContext { last_on_question_ms: prev, ..base.clone() }), ("independent_retest", true));
        assert_eq!(classify(&AttemptContext { last_on_question_ms: Some(base.now_ms - 30 * HOUR_MS), ..base.clone() }).0, "delayed_independent_retest");
        let mixed = AttemptContext { round_type: "mixed_weak".into(), last_on_topics_ms: prev, ..base.clone() };
        assert_eq!(classify(&mixed), ("mixed_independent_retest", true));
        // Topic history only matters in review / mixed rounds.
        assert_eq!(classify(&AttemptContext { last_on_topics_ms: prev, ..base.clone() }).0, "first_independent");
    }

    #[test]
    fn review_intervals_and_clamping() {
        let now = 10 * DAY_MS;
        assert_eq!(next_review(Status::Relearn, false, now, None), Some((ReviewReason::Incorrect, now + DAY_MS)));
        assert_eq!(next_review(Status::Redo, false, now, None), Some((ReviewReason::Partial, now + DAY_MS)));
        assert_eq!(next_review(Status::MasteredRevisit, true, now, None), Some((ReviewReason::Guided, now + DAY_MS)));
        assert_eq!(next_review(Status::MasteredRevisit, false, now, None), Some((ReviewReason::ScheduledReview, now + 2 * DAY_MS)));
        assert_eq!(next_review(Status::Mastered, false, now, None), Some((ReviewReason::ScheduledReview, now + 6 * DAY_MS)));
        assert_eq!(next_review(Status::NotTested, false, now, None), None);
        // Exam in 3 days: a 6-day review is pulled in before it.
        let exam = now + 3 * DAY_MS;
        assert_eq!(next_review(Status::Mastered, false, now, Some(exam)).unwrap().1, exam - 18 * HOUR_MS);
        // Exam in 6 hours: due now, never in the past.
        assert_eq!(clamp_due(now + DAY_MS, now, Some(now + 6 * HOUR_MS)), now);
        // Past assessments are ignored.
        assert_eq!(clamp_due(now + DAY_MS, now, Some(now - DAY_MS)), now + DAY_MS);
    }
}
