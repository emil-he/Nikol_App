//! JSON Schemas for structured outputs (`text.format` json_schema, strict mode:
//! every property required, nullable via type unions, no additional properties).
//! When json_schema isn't supported with plan tokens, the same schema text is
//! embedded in the instructions and the reply is parsed and validated strictly.

use serde_json::{json, Value};

fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "additionalProperties": false, "properties": props, "required": required })
}

fn source_ref() -> Value {
    obj(
        json!({
            "documentVersionId": { "type": "string" },
            "chunkId": { "type": "string" },
            "pageIndex": { "type": "integer" }
        }),
        &["documentVersionId", "chunkId", "pageIndex"],
    )
}

pub fn question_batch() -> Value {
    let rubric = obj(
        json!({
            "id": { "type": "string" },
            "expected": { "type": "string" },
            "points": { "type": "number" },
            "topicId": { "type": ["string", "null"] }
        }),
        &["id", "expected", "points", "topicId"],
    );
    let choice = obj(json!({ "id": { "type": "string" }, "text": { "type": "string" } }), &["id", "text"]);
    let question = obj(
        json!({
            "schemaVersion": { "type": "integer", "enum": [1] },
            "questionText": { "type": "string" },
            "type": { "type": "string", "enum": ["written", "mcq", "case", "calculation"] },
            "topicIds": { "type": "array", "items": { "type": "string" } },
            "difficulty": { "type": "integer" },
            "maxPoints": { "type": "number" },
            "rubricItems": { "type": "array", "items": rubric },
            "choices": { "type": ["array", "null"], "items": choice },
            "correctChoiceIds": { "type": ["array", "null"], "items": { "type": "string" } },
            "sources": { "type": "array", "items": source_ref() },
            "rationale": { "type": "string" }
        }),
        &["schemaVersion", "questionText", "type", "topicIds", "difficulty", "maxPoints", "rubricItems", "choices", "correctChoiceIds", "sources", "rationale"],
    );
    obj(json!({ "schemaVersion": { "type": "integer", "enum": [1] }, "questions": { "type": "array", "items": question } }), &["schemaVersion", "questions"])
}

pub fn evaluation() -> Value {
    let result = obj(
        json!({
            "rubricItemId": { "type": "string" },
            "awardedPoints": { "type": "number" },
            "evidenceFromAnswer": { "type": "string" },
            "explanation": { "type": "string" }
        }),
        &["rubricItemId", "awardedPoints", "evidenceFromAnswer", "explanation"],
    );
    obj(
        json!({
            "schemaVersion": { "type": "integer", "enum": [1] },
            "rubricResults": { "type": "array", "items": result },
            "missingElements": { "type": "array", "items": { "type": "string" } },
            "feedback": { "type": "string" },
            "correctAnswer": { "type": "string" },
            "simpleExplanation": { "type": "string" },
            "example": { "type": "string" },
            "sources": { "type": "array", "items": source_ref() },
            "suggestedFollowUp": { "type": ["string", "null"] },
            "confidence": { "type": "string", "enum": ["low", "medium", "high"] }
        }),
        &["schemaVersion", "rubricResults", "missingElements", "feedback", "correctAnswer", "simpleExplanation", "example", "sources", "suggestedFollowUp", "confidence"],
    )
}

pub fn inventory() -> Value {
    let topic = obj(
        json!({
            "title": { "type": "string" },
            "conceptType": { "type": "string", "enum": crate::domain::ai_contracts::CONCEPT_TYPES },
            "difficulty": { "type": ["integer", "null"] },
            "sourceChunkIds": { "type": "array", "items": { "type": "string" } }
        }),
        &["title", "conceptType", "difficulty", "sourceChunkIds"],
    );
    obj(json!({ "schemaVersion": { "type": "integer", "enum": [1] }, "topics": { "type": "array", "items": topic } }), &["schemaVersion", "topics"])
}

pub fn tasks() -> Value {
    let task = obj(
        json!({
            "title": { "type": "string" },
            "completionCriteria": { "type": "string" },
            "taskType": { "type": "string", "enum": ["reading", "active_recall", "review", "practice", "writing", "research", "mock", "final_review", "other"] },
            "estimateMinutes": { "type": "integer" }
        }),
        &["title", "completionCriteria", "taskType", "estimateMinutes"],
    );
    obj(json!({ "schemaVersion": { "type": "integer", "enum": [1] }, "tasks": { "type": "array", "items": task } }), &["schemaVersion", "tasks"])
}

pub fn cheat_entry() -> Value {
    obj(
        json!({
            "schemaVersion": { "type": "integer", "enum": [1] },
            "title": { "type": "string" },
            "category": { "type": "string", "enum": crate::domain::ai_contracts::CHEAT_CATEGORIES },
            "body": { "type": "string" },
            "sources": { "type": "array", "items": source_ref() }
        }),
        &["schemaVersion", "title", "category", "body", "sources"],
    )
}

/// Wrap a schema in the Responses `text.format` object.
pub fn text_format(name: &str, schema: Value) -> Value {
    json!({ "type": "json_schema", "name": name, "schema": schema, "strict": true })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_strict(v: &Value) {
        if v.get("type") == Some(&json!("object")) {
            let props = v["properties"].as_object().unwrap();
            let req: Vec<&str> = v["required"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
            for k in props.keys() {
                assert!(req.contains(&k.as_str()), "{k} must be required in strict mode");
            }
            assert_eq!(v["additionalProperties"], json!(false));
            for p in props.values() {
                assert_strict(p);
            }
        }
        if let Some(items) = v.get("items") {
            assert_strict(items);
        }
    }

    #[test]
    fn all_schemas_are_strict_compatible() {
        for s in [question_batch(), evaluation(), inventory(), tasks(), cheat_entry()] {
            assert_strict(&s);
        }
    }

    #[test]
    fn schema_matches_contract_deserialization() {
        // A document that satisfies the schema must deserialize into the contract types.
        let q = json!({
            "schemaVersion": 1,
            "questions": [{
                "schemaVersion": 1, "questionText": "Define WACC.", "type": "written", "topicIds": [], "difficulty": 2,
                "maxPoints": 2, "rubricItems": [{"id": "r1", "expected": "x", "points": 2, "topicId": null}],
                "choices": null, "correctChoiceIds": null,
                "sources": [{"documentVersionId": "v", "chunkId": "c", "pageIndex": 0}], "rationale": ""
            }]
        });
        let b: crate::domain::ai_contracts::QuestionBatch = serde_json::from_value(q).unwrap();
        assert_eq!(b.questions[0].qtype, "written");
    }
}
