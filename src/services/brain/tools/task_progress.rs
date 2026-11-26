use crate::domains::agent_cognitive::executor::ToolExecutor;
use crate::services::brain::task_progress::{ProgressUpdate, SharedTaskProgress};
use serde_json::{Value, json};

pub struct TaskProgressTool(pub SharedTaskProgress);

impl ToolExecutor for TaskProgressTool {
    fn name(&self) -> &'static str {
        "update_task_progress"
    }
    fn description(&self) -> &'static str {
        "Inspect task progress or cite successful tool receipt IDs from this Run to complete one or more subgoals and resolve context questions (prefer action=\"batch_update\" when binding multiple items in dependency order). Dependencies, evidence kinds, context sources and verification freshness are checked atomically by the runtime. A model-written plan or Todo is not evidence. Question indices start at zero."
    }
    fn parameters_schema(&self) -> Value {
        json!({"type": "object", "additionalProperties": false, "properties": {
            "action": {"type": "string", "enum": ["status", "complete_step", "resolve_question", "batch_update"]},
            "step_id": {"type": "string", "maxLength": 32},
            "question_index": {"type": "integer", "minimum": 0, "maximum": crate::services::brain::task_understanding::MAX_QUESTIONS - 1},
            "receipt_ids": {"type": "array", "minItems": 1, "maxItems": 8, "items": {"type": "string", "maxLength": 128}},
            "steps": {"type": "array", "maxItems": crate::services::brain::task_understanding::MAX_STEPS, "items": {
                "type": "object", "additionalProperties": false,
                "properties": {
                    "step_id": {"type": "string", "minLength": 1, "maxLength": 32},
                    "receipt_ids": {"type": "array", "minItems": 1, "maxItems": 8, "items": {"type": "string", "maxLength": 128}}
                },
                "required": ["step_id", "receipt_ids"]
            }},
            "questions": {"type": "array", "maxItems": crate::services::brain::task_understanding::MAX_QUESTIONS, "items": {
                "type": "object", "additionalProperties": false,
                "properties": {
                    "question_index": {"type": "integer", "minimum": 0, "maximum": crate::services::brain::task_understanding::MAX_QUESTIONS - 1},
                    "receipt_ids": {"type": "array", "minItems": 1, "maxItems": 8, "items": {"type": "string", "maxLength": 128}}
                },
                "required": ["question_index", "receipt_ids"]
            }}
        }, "required": ["action"]})
    }
    fn execute(&self, args: Value) -> Result<Value, String> {
        let update = serde_json::from_value::<ProgressUpdate>(args).map_err(|e| e.to_string())?;
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .update(update)
    }
}
