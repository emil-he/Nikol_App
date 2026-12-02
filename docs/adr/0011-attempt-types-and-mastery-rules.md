# ADR-0011: Attempt types, mastery rules and revision intervals

**Status:** Accepted (Phase 6, 2026-12-02)

## Context
Spec §7.2 and §8 require mastery based on demonstrated understanding, separate tracking of original, guided and independent attempts, and revision intervals. The rules must be deterministic and testable, and must never depend on model output or time spent.

## Decision
Implemented in `src-tauri/src/domain/mastery.rs` (pure). It is used by `services/{practice,mastery,revision}.rs`.

**Attempt type comes from interaction history only.**

| Situation | Type | Independent |
|---|---|---|
| Explicit "I don't know" | `i_dont_know` (graded 0) | yes |
| Re-answer right after feedback ("Try again") or answering a follow-up | `immediate_correction` | no |
| Hint used or answer revealed before submitting | `hinted` | no |
| No earlier graded attempt on the question | `first_independent` | yes |
| Earlier attempt ≥ 24 h ago | `delayed_independent_retest` | yes |
| Earlier attempt < 24 h ago, in a mixed weak-topic round | `mixed_independent_retest` | yes |
| Earlier attempt < 24 h ago, otherwise | `independent_retest` | yes |

In review and mixed rounds, an earlier attempt on another question covering the same topic also counts as "earlier".

**Status** is computed from independent evidence only. Thresholds come from Settings › Mastery; the defaults are 50% / 90% / 24 h.
- With no independent attempt, the status is `not_tested`. Assisted-only practice stays `not_tested`.
- The latest independent ratio sets the level: below 50% is `relearn`, below 90% is `redo`, and otherwise `mastered_revisit`.
- `mastered` needs two independent passes on different local days at least 24 h apart, with no failed independent attempt between them. A different question on the same topic is preferred and recorded in the reason.
- A poor independent retest demotes. Any failure breaks the passing streak.
- For topics with multiple questions, the rubric-item topic mapping decides which topics an attempt counts toward. A topic with no mapped items is marked *ambiguous* and not updated. A single-topic question counts entirely toward that topic.
- Disputed grades are applied before computing.
- A manual override stands, with its reason in `mastery_history`, until newer independent evidence arrives.

**Automatic revision items**
- Incorrect, partial or guided results are due the next day.
- A first independent pass is due in 2 days; `mastered` is due in 6 days.
- Due dates are clamped to about 18 h before the next upcoming assessment and are never in the past.
- Items are deduplicated by (topic, reason), or by (question, reason) for questions without topics.
- A newer result supersedes, i.e. resolves rather than deletes, an open item with a different reason.
- Manual flags are separate and are never auto-resolved.

**Grading**
- Multiple-choice and "I don't know" answers are graded locally and deterministically.
- Written answers go to the provider. The result is validated against the stored rubric ids and point bounds and the supplied evidence (`ai_contracts::validate_evaluation`), and the backend recomputes the score from bounded awards.
- An invalid result or a provider error leaves the attempt `failed` with no score.

## Consequences
- These are documented defaults, **not a validated learning model**. Thresholds are user-configurable.
- Re-answering the same question later in the same round always counts as a correction. Independent retests happen in review rounds, mixed rounds, or new rounds.
- Exam simulation (§7.3, P1) is not implemented. It would freeze questions and rubrics at start and add a timer; this is future work.
