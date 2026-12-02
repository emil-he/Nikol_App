//! Versioned prompt templates (embedded) and request-input rendering.
//! The template version is recorded with every output (`GenMeta::prompt_version`).

use super::{AiContext, CheatRequest, EvaluationRequest, InventoryRequest, QuestionRequest, TaskRequest};

pub struct Template {
    pub version: &'static str,
    pub text: &'static str,
}

pub const TUTOR: Template = Template { version: "tutor.v1", text: include_str!("../../../prompts/tutor.v1.md") };
pub const INVENTORY: Template = Template { version: "inventory.v1", text: include_str!("../../../prompts/inventory.v1.md") };
pub const EXAMINER_GENERATE: Template = Template { version: "examiner_generate.v1", text: include_str!("../../../prompts/examiner_generate.v1.md") };
pub const EXAMINER_GRADE: Template = Template { version: "examiner_grade.v1", text: include_str!("../../../prompts/examiner_grade.v1.md") };
pub const CHEATSHEET: Template = Template { version: "cheatsheet.v1", text: include_str!("../../../prompts/cheatsheet.v1.md") };
pub const PLANNER: Template = Template { version: "planner.v1", text: include_str!("../../../prompts/planner.v1.md") };

/// Full instructions = template + context instructions (preferences, course, policy).
pub fn instructions(t: &Template, ctx: &AiContext) -> String {
    format!("{}\n\n{}", t.text.trim(), ctx.instructions.trim())
}

pub fn inventory_input(r: &InventoryRequest) -> String {
    let existing = if r.existing_titles.is_empty() { "(none)".to_string() } else { r.existing_titles.iter().map(|t| format!("- {t}")).collect::<Vec<_>>().join("\n") };
    format!(
        "{}\n\nExisting topics:\n{existing}\n\nPropose up to {} new topics.",
        r.context.data_block, r.max_topics
    )
}

pub fn question_input(r: &QuestionRequest) -> String {
    let topics = if r.topics.is_empty() { "(no confirmed topics; use topicIds [])".into() } else { r.topics.iter().map(|(id, t)| format!("- {id}: {t}")).collect::<Vec<_>>().join("\n") };
    let avoid = if r.avoid.is_empty() { "(none)".into() } else { r.avoid.iter().take(40).map(|q| format!("- {q}")).collect::<Vec<_>>().join("\n") };
    format!(
        "{}\n\nTopics (id: title):\n{topics}\n\nAlready asked:\n{avoid}\n\nWrite {} question(s). Focus: {}. Allowed types: {}. maxPoints per question: {}.{}",
        r.context.data_block,
        r.count,
        r.focus,
        r.question_types.join(", "),
        r.max_points,
        r.difficulty.map(|d| format!(" Target difficulty: {d}/5.")).unwrap_or_default()
    )
}

pub fn evaluation_input(r: &EvaluationRequest) -> String {
    let rubric = r.rubric.iter().map(|i| format!("- {} ({} pts): {}", i.id, i.points, i.expected)).collect::<Vec<_>>().join("\n");
    let choices = if r.choices.is_empty() {
        String::new()
    } else {
        format!(
            "\nOptions:\n{}\nCorrect option ids: {}\nStudent selected: {}\n",
            r.choices.iter().map(|c| format!("- {}: {}", c.id, c.text)).collect::<Vec<_>>().join("\n"),
            r.correct_choice_ids.join(", "),
            if r.selected_choice_ids.is_empty() { "(nothing)".into() } else { r.selected_choice_ids.join(", ") }
        )
    };
    format!(
        "{}\n\nQuestion ({}; {} pts):\n{}\n\nRubric:\n{rubric}\n{choices}\n<student_answer>\n{}\n</student_answer>",
        r.context.data_block,
        r.question_type,
        r.max_points,
        r.question_text,
        if r.answer_text.trim().is_empty() { "(no written answer)" } else { r.answer_text.trim() }
    )
}

pub fn task_input(r: &TaskRequest) -> String {
    format!(
        "<assignment>\nTitle: {}\nDue: {}\nInstructions:\n{}\nRubric:\n{}\n</assignment>\n\n{}",
        r.title,
        r.due_description,
        if r.instructions.trim().is_empty() { "(none given)" } else { r.instructions.trim() },
        if r.rubric.trim().is_empty() { "(none given)" } else { r.rubric.trim() },
        r.context.data_block
    )
}

pub fn cheat_input(r: &CheatRequest) -> String {
    format!(
        "{}\n\n<material>\n{}\n</material>{}",
        r.context.data_block,
        r.material.trim(),
        r.hint_title.as_ref().map(|t| format!("\n\nSuggested title: {t}")).unwrap_or_default()
    )
}

/// Appended to instructions when json_schema output is unavailable.
pub fn json_only_suffix(schema: &serde_json::Value) -> String {
    format!(
        "\n\nOutput format: respond with a single JSON object and nothing else (no prose, no code fences). It must validate against this JSON Schema:\n{}",
        serde_json::to_string(schema).unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_embedded_and_warn_about_untrusted_data() {
        for t in [&TUTOR, &INVENTORY, &EXAMINER_GENERATE, &EXAMINER_GRADE, &CHEATSHEET, &PLANNER] {
            assert!(t.version.ends_with(".v1"));
            assert!(t.text.to_lowercase().contains("untrusted"), "{} must warn about untrusted data", t.version);
        }
    }
}
