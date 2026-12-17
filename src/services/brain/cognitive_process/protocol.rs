use crate::domains::agent_cognitive::contracts::{
    COGNITIVE_IPC_SCHEMA_VERSION, CognitiveRequestContext,
};
use crate::domains::model_gateway::providers::TokenUsage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum CognitiveMessage {
    ParentHello {
        schema_version: u16,
        build_fingerprint: String,
        runtime_instance_id: String,
        parent_pid: u32,
    },
    ChildReady {
        schema_version: u16,
        build_fingerprint: String,
        runtime_instance_id: String,
        child_pid: u32,
        role: String,
    },
    ParentHeartbeat {
        runtime_instance_id: String,
    },
    ChildHeartbeat {
        runtime_instance_id: String,
        child_pid: u32,
    },
    ChatWithTools {
        context: CognitiveRequestContext,
        model_override: Option<String>,
        purpose: Option<String>,
        temperature: f64,
        messages: Vec<Value>,
        system: Option<String>,
        tools: Option<Value>,
    },
    ChatRaw {
        context: CognitiveRequestContext,
        model_override: Option<String>,
        purpose: Option<String>,
        temperature: f64,
        messages: Vec<Value>,
        system: Option<String>,
    },
    ChatWithToolsResult {
        context: CognitiveRequestContext,
        result: Result<CognitiveChatReply, String>,
    },
    Cancel {
        request_id: String,
        cancellation_id: String,
    },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CognitiveChatReply {
    pub message: Value,
    pub usage: TokenUsage,
}

pub fn build_fingerprint() -> String {
    let build_id = option_env!("SUPERAGENT_BUILD_ID").unwrap_or("dev");
    format!(
        "{}:{}:{}",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        build_id
    )
}

pub fn schema_version() -> u16 {
    COGNITIVE_IPC_SCHEMA_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_request_and_usage_round_trip_over_versioned_frame() {
        let context = CognitiveRequestContext {
            schema_version: schema_version(),
            request_id: "request-1".into(),
            runtime_instance_id: "runtime-1".into(),
            session_id: Some("session-1".into()),
            run_id: Some("run-1".into()),
            task_id: None,
            deadline_at: "2026-12-16T12:00:00Z".into(),
            cancellation_id: "cancel-1".into(),
            build_fingerprint: build_fingerprint(),
            evidence_fingerprint: None,
            idempotency_key: "request-1".into(),
        };
        let message = CognitiveMessage::ChatWithTools {
            context: context.clone(),
            model_override: Some("test-model".into()),
            purpose: Some("cognition".into()),
            temperature: 0.2,
            messages: vec![serde_json::json!({"role":"user","content":"hello"})],
            system: None,
            tools: None,
        };
        let frame = serde_json::to_vec(&message).unwrap();
        assert!(frame.len() <= MAX_FRAME_BYTES);
        let decoded: CognitiveMessage = serde_json::from_slice(&frame).unwrap();
        match decoded {
            CognitiveMessage::ChatWithTools {
                context: received, ..
            } => {
                assert_eq!(received.request_id, context.request_id);
                assert_eq!(received.session_id, context.session_id);
                assert_eq!(received.build_fingerprint, context.build_fingerprint);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
}
