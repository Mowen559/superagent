use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MESSAGE_SCHEMA_VERSION: u16 = 1;
pub const COGNITIVE_IPC_SCHEMA_VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CognitiveRequestContext {
    pub schema_version: u16,
    pub request_id: String,
    pub runtime_instance_id: String,
    pub session_id: Option<String>,
    pub run_id: Option<String>,
    pub task_id: Option<String>,
    pub deadline_at: String,
    pub cancellation_id: String,
    pub build_fingerprint: String,
    pub evidence_fingerprint: Option<String>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    Observation,
    Run,
    Workspace,
    TestResult,
    BuildResult,
    RuntimeState,
    Verifier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRef {
    pub kind: EvidenceKind,
    pub source: String,
    pub fingerprint: String,
    pub observed_at: String,
    pub valid_until: String,
}

/// Correlation and freshness fields shared by every message crossing brain roles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageContext {
    pub schema_version: u16,
    pub session_id: String,
    pub run_id: String,
    pub run_fingerprint: String,
    pub workspace_fingerprint: String,
    pub task_id: Option<String>,
    pub event_sequence: u64,
    pub evidence: Vec<EvidenceRef>,
    pub plan_revision: u64,
    /// RFC 3339 deadline for accepting this message.
    pub deadline_at: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub context: MessageContext,
    pub observed_at: String,
    pub kind: ObservationKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum ObservationKind {
    TestResult {
        passed: bool,
        diagnostic_code: Option<String>,
    },
    BuildResult {
        passed: bool,
        diagnostic_code: Option<String>,
    },
    UserCancelled,
    AuthorizationRevoked,
    DeadlineExpired {
        task_deadline_at: String,
    },
    DuplicateAction {
        action_fingerprint: String,
    },
    StaleWorkspaceBaseline {
        expected_fingerprint: String,
        actual_fingerprint: String,
    },
    VerificationMissing {
        action_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanProposal {
    pub context: MessageContext,
    pub proposal_id: String,
    pub objective: String,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    CollectDiagnostics,
    RunNamedQualityCheck,
    PauseRun,
    RejectAction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionIntent {
    pub context: MessageContext,
    pub action_id: String,
    pub kind: ActionKind,
    pub arguments: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReflexOutcome {
    Responded,
    Paused,
    Denied,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReflexDecision {
    pub context: MessageContext,
    pub rule_version: String,
    pub rule_id: String,
    pub outcome: ReflexOutcome,
    pub response_code: String,
    pub response: String,
    pub suggested_action: Option<ActionKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    Succeeded,
    Failed,
    Denied,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionReceipt {
    pub context: MessageContext,
    pub action_id: String,
    pub status: ReceiptStatus,
    pub evidence: Vec<EvidenceRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeOutcome {
    Completed,
    Failed,
    Cancelled,
    Unverified,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperienceEpisode {
    pub context: MessageContext,
    pub observations: Vec<Observation>,
    pub proposals: Vec<PlanProposal>,
    pub actions: Vec<ActionIntent>,
    pub receipts: Vec<ActionReceipt>,
    pub outcome: EpisodeOutcome,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;

    fn context() -> MessageContext {
        MessageContext {
            schema_version: MESSAGE_SCHEMA_VERSION,
            session_id: "session-1".into(),
            run_id: "run-1".into(),
            run_fingerprint: "c3".repeat(32),
            workspace_fingerprint: "a1".repeat(32),
            task_id: Some("task-1".into()),
            event_sequence: 7,
            evidence: vec![
                EvidenceRef {
                    kind: EvidenceKind::Workspace,
                    source: "workspace_adapter".into(),
                    fingerprint: "a1".repeat(32),
                    observed_at: "2026-12-16T11:00:00Z".into(),
                    valid_until: "2026-12-16T12:01:00Z".into(),
                },
                EvidenceRef {
                    kind: EvidenceKind::Run,
                    source: "run_snapshot".into(),
                    fingerprint: "c3".repeat(32),
                    observed_at: "2026-12-16T11:00:00Z".into(),
                    valid_until: "2026-12-16T12:01:00Z".into(),
                },
            ],
            plan_revision: 2,
            deadline_at: "2026-12-16T12:00:00Z".into(),
            idempotency_key: "event-7".into(),
        }
    }

    fn assert_context_round_trip<T: Serialize + DeserializeOwned>(message: T) {
        let value = serde_json::to_value(&message).unwrap();
        assert_eq!(value["context"]["schema_version"], MESSAGE_SCHEMA_VERSION);
        assert_eq!(value["context"]["session_id"], "session-1");
        assert_eq!(value["context"]["run_id"], "run-1");
        assert_eq!(value["context"]["run_fingerprint"], "c3".repeat(32));
        assert_eq!(value["context"]["workspace_fingerprint"], "a1".repeat(32));
        assert_eq!(value["context"]["event_sequence"], 7);
        assert_eq!(value["context"]["plan_revision"], 2);
        assert_eq!(value["context"]["idempotency_key"], "event-7");
        assert_eq!(
            value["context"]["evidence"][0]["source"],
            "workspace_adapter"
        );
        assert_eq!(value["context"]["deadline_at"], "2026-12-16T12:00:00Z");
        let _: T = serde_json::from_value(value).unwrap();
    }

    #[test]
    fn role_messages_share_versioned_run_evidence_and_idempotency_context() {
        let context = context();
        let observation = Observation {
            context: context.clone(),
            observed_at: "2026-12-16T11:00:00Z".into(),
            kind: ObservationKind::UserCancelled,
        };
        let action = ActionIntent {
            context: context.clone(),
            action_id: "action-7".into(),
            kind: ActionKind::PauseRun,
            arguments: Value::Null,
        };
        let receipt = ActionReceipt {
            context: context.clone(),
            action_id: "action-7".into(),
            status: ReceiptStatus::Cancelled,
            evidence: context.evidence.clone(),
        };
        let proposal = PlanProposal {
            context: context.clone(),
            proposal_id: "proposal-7".into(),
            objective: "pause after cancellation".into(),
            steps: vec!["pause".into()],
        };
        let decision = ReflexDecision {
            context: context.clone(),
            rule_version: "phase-a-v1".into(),
            rule_id: "SAFETY_USER_CANCELLED".into(),
            outcome: ReflexOutcome::Paused,
            response_code: "CANCELLATION_ACKNOWLEDGED".into(),
            response: "已暂停".into(),
            suggested_action: Some(ActionKind::PauseRun),
        };
        let episode = ExperienceEpisode {
            context,
            observations: vec![observation.clone()],
            proposals: vec![proposal.clone()],
            actions: vec![action.clone()],
            receipts: vec![receipt.clone()],
            outcome: EpisodeOutcome::Cancelled,
        };

        assert_context_round_trip(observation);
        assert_context_round_trip(proposal);
        assert_context_round_trip(action);
        assert_context_round_trip(decision);
        assert_context_round_trip(receipt);
        assert_context_round_trip(episode);
    }
}
