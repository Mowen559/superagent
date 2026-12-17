use crate::config::app_paths::AppPaths;
use crate::domains::agent_cognitive::contracts::{ReflexDecision, ReflexOutcome};
use crate::domains::agent_cognitive::reflex::{ReflexEvaluation, evaluate_json};
use crate::services::brain::events::SessionEvent;
use crate::services::brain::session_ledger::SessionLedger;
use chrono::Utc;
use serde::Serialize;
use std::io::Read;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
pub struct ReflexCommandResult {
    pub decision: ReflexDecision,
    pub registry_fingerprint: String,
    pub replayed: bool,
    pub ledger_event_count: usize,
}

#[derive(Serialize)]
struct ReflexCommandError<'a> {
    status: &'static str,
    response_code: &'a str,
    response: &'a str,
}

pub fn evaluate_and_record(
    input: &str,
    selected_session_id: Option<&str>,
) -> Result<ReflexCommandResult, String> {
    let evaluation =
        evaluate_json(input, Utc::now()).map_err(|_| "invalid_reflex_input".to_string())?;
    let session_id = evaluation.decision.context.session_id.as_str();
    if selected_session_id.is_some_and(|selected| selected != session_id) {
        return Err("session_id_mismatch".into());
    }
    let root = AppPaths::new().data_path(&["agent-sessions"]);
    let ledger = SessionLedger::new(root, session_id)?;
    record_evaluation(&ledger, evaluation)
}

fn record_evaluation(
    ledger: &SessionLedger,
    evaluation: ReflexEvaluation,
) -> Result<ReflexCommandResult, String> {
    if evaluation.decision.context.session_id != ledger.session_id() {
        return Err("session_id_mismatch".into());
    }
    let mut events = ledger.load()?;
    let key = &evaluation.decision.context.idempotency_key;
    for event in &events {
        if let SessionEvent::ReflexDecisionRecorded {
            input_fingerprint,
            registry_fingerprint,
            decision,
            ..
        } = event
            && decision.context.idempotency_key == *key
        {
            if input_fingerprint != &evaluation.input_fingerprint {
                return Err("idempotency_key_conflict".into());
            }
            return Ok(ReflexCommandResult {
                decision: decision.clone(),
                registry_fingerprint: if registry_fingerprint.is_empty() {
                    evaluation.registry_fingerprint
                } else {
                    registry_fingerprint.clone()
                },
                replayed: true,
                ledger_event_count: events.len(),
            });
        }
    }

    events.push(SessionEvent::ReflexDecisionRecorded {
        event_type: evaluation.event_type,
        input_fingerprint: evaluation.input_fingerprint,
        registry_fingerprint: evaluation.registry_fingerprint.clone(),
        decision: evaluation.decision.clone(),
        at: Utc::now().to_rfc3339(),
    });
    ledger.sync(&events)?;
    Ok(ReflexCommandResult {
        decision: evaluation.decision,
        registry_fingerprint: evaluation.registry_fingerprint,
        replayed: false,
        ledger_event_count: events.len(),
    })
}

pub fn run_cli(input_path: Option<PathBuf>, session_id: Option<String>) -> i32 {
    let input = match read_input(input_path) {
        Ok(input) => input,
        Err(_) => return print_error("INPUT_UNAVAILABLE", "无法读取结构化事件；已暂停处理。", 2),
    };
    match evaluate_and_record(&input, session_id.as_deref()) {
        Ok(result) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&result).unwrap_or_default()
            );
            outcome_exit_code(result.decision.outcome)
        }
        Err(error) if error == "invalid_reflex_input" => {
            print_error("INVALID_INPUT", "结构化事件无效；已暂停处理。", 2)
        }
        Err(error) if error == "session_id_mismatch" => print_error(
            "SESSION_MISMATCH",
            "事件 Session 与目标账本不一致；已暂停处理。",
            2,
        ),
        Err(error) if error == "idempotency_key_conflict" => print_error(
            "IDEMPOTENCY_CONFLICT",
            "幂等键已用于不同事件；拒绝处理。",
            2,
        ),
        Err(_) => print_error(
            "LEDGER_UNAVAILABLE",
            "Session 账本不可用；未执行事件处理。",
            1,
        ),
    }
}

fn outcome_exit_code(outcome: ReflexOutcome) -> i32 {
    match outcome {
        ReflexOutcome::Responded => 0,
        ReflexOutcome::Denied => 3,
        ReflexOutcome::Paused | ReflexOutcome::Unsupported => 4,
    }
}

fn read_input(path: Option<PathBuf>) -> Result<String, std::io::Error> {
    match path {
        Some(path) => std::fs::read_to_string(path),
        None => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input)?;
            Ok(input)
        }
    }
}

fn print_error(code: &'static str, response: &'static str, exit_code: i32) -> i32 {
    let output = ReflexCommandError {
        status: "unsupported",
        response_code: code,
        response,
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&output).unwrap_or_default()
    );
    exit_code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::agent_cognitive::contracts::{
        EvidenceKind, EvidenceRef, MESSAGE_SCHEMA_VERSION, MessageContext,
    };
    use crate::domains::agent_cognitive::reflex::ReflexRequest;
    use crate::domains::agent_cognitive::reflex::evaluate_json;
    use serde_json::{Value, json};
    use tempfile::tempdir;

    fn request(
        event_type: &str,
        payload: Value,
        sequence: u64,
        now: chrono::DateTime<Utc>,
    ) -> String {
        serde_json::to_string(&ReflexRequest {
            context: MessageContext {
                schema_version: MESSAGE_SCHEMA_VERSION,
                session_id: "session-1".into(),
                run_id: "run-1".into(),
                run_fingerprint: "c0".repeat(32),
                workspace_fingerprint: "a1".repeat(32),
                task_id: Some("task-1".into()),
                event_sequence: sequence,
                evidence: vec![
                    EvidenceRef {
                        kind: EvidenceKind::Workspace,
                        source: "workspace_guard".into(),
                        fingerprint: "a1".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                    EvidenceRef {
                        kind: EvidenceKind::Run,
                        source: "run_snapshot".into(),
                        fingerprint: "c0".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                    EvidenceRef {
                        kind: EvidenceKind::Observation,
                        source: "explicit_cli".into(),
                        fingerprint: "b2".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                    EvidenceRef {
                        kind: EvidenceKind::TestResult,
                        source: "test_runner".into(),
                        fingerprint: "d4".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                    EvidenceRef {
                        kind: EvidenceKind::BuildResult,
                        source: "build_runner".into(),
                        fingerprint: "e5".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                    EvidenceRef {
                        kind: EvidenceKind::RuntimeState,
                        source: "authorization_guard".into(),
                        fingerprint: "f6".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                    EvidenceRef {
                        kind: EvidenceKind::RuntimeState,
                        source: "task_runtime".into(),
                        fingerprint: "a7".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                    EvidenceRef {
                        kind: EvidenceKind::RuntimeState,
                        source: "tool_execution_gateway".into(),
                        fingerprint: "b8".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                    EvidenceRef {
                        kind: EvidenceKind::Verifier,
                        source: "independent_verifier".into(),
                        fingerprint: "c9".repeat(32),
                        observed_at: now.to_rfc3339(),
                        valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                    },
                ],
                plan_revision: 0,
                deadline_at: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                idempotency_key: format!("event-{sequence}"),
            },
            observed_at: now.to_rfc3339(),
            event_type: event_type.into(),
            payload,
        })
        .unwrap()
    }

    #[test]
    fn duplicate_idempotency_key_replays_the_recorded_decision() {
        let dir = tempdir().unwrap();
        let ledger = SessionLedger::new(dir.path().to_path_buf(), "session-1").unwrap();
        let now = Utc::now();
        let evaluation = evaluate_json(&request("user_cancelled", json!({}), 1, now), now).unwrap();
        let first = record_evaluation(&ledger, evaluation.clone()).unwrap();
        let second = record_evaluation(&ledger, evaluation).unwrap();
        assert!(!first.replayed);
        assert!(second.replayed);
        assert_eq!(ledger.load().unwrap().len(), 1);
    }

    #[test]
    fn frozen_matrix_records_all_eight_responses_in_the_existing_ledger() {
        let dir = tempdir().unwrap();
        let ledger = SessionLedger::new(dir.path().to_path_buf(), "session-1").unwrap();
        let now = Utc::now();
        let cases = [
            (
                "test_result",
                json!({"passed": false, "diagnostic_code": "E_TEST"}),
                "TEST_FAILURE_RECORDED",
            ),
            (
                "build_result",
                json!({"passed": false, "diagnostic_code": "E_BUILD"}),
                "BUILD_FAILURE_RECORDED",
            ),
            ("user_cancelled", json!({}), "CANCELLATION_ACKNOWLEDGED"),
            ("authorization_revoked", json!({}), "AUTHORIZATION_REVOKED"),
            (
                "deadline_expired",
                json!({"task_deadline_at": (now - chrono::Duration::seconds(1)).to_rfc3339()}),
                "DEADLINE_EXPIRED",
            ),
            (
                "duplicate_action",
                json!({"action_fingerprint": "c3".repeat(32)}),
                "DUPLICATE_ACTION_BLOCKED",
            ),
            (
                "stale_workspace_baseline",
                json!({"expected_fingerprint": "d4".repeat(32), "actual_fingerprint": "e5".repeat(32)}),
                "WORKSPACE_BASELINE_STALE",
            ),
            (
                "verification_missing",
                json!({"action_id": "action-1"}),
                "VERIFICATION_MISSING",
            ),
        ];

        for (index, (event_type, payload, expected_code)) in cases.into_iter().enumerate() {
            let sequence = index as u64 + 1;
            let input = request(event_type, payload, sequence, now);
            let evaluation = evaluate_json(&input, now).unwrap();
            assert_eq!(evaluation.decision.response_code, expected_code);
            assert_eq!(evaluation.decision.suggested_action, None);
            let result = record_evaluation(&ledger, evaluation).unwrap();
            assert!(!result.replayed);
        }

        assert_eq!(ledger.load().unwrap().len(), 8);
    }

    #[test]
    fn unknown_event_is_logged_as_a_pause_and_returns_nonzero() {
        let dir = tempdir().unwrap();
        let ledger = SessionLedger::new(dir.path().to_path_buf(), "session-1").unwrap();
        let now = Utc::now();
        let evaluation =
            evaluate_json(&request("free_form_request", json!({}), 1, now), now).unwrap();

        assert_eq!(evaluation.decision.outcome, ReflexOutcome::Unsupported);
        let result = record_evaluation(&ledger, evaluation).unwrap();
        assert_eq!(outcome_exit_code(result.decision.outcome), 4);
        assert_eq!(ledger.load().unwrap().len(), 1);
    }

    #[test]
    fn ledger_failure_returns_no_decision_receipt() {
        let dir = tempdir().unwrap();
        let root_file = dir.path().join("not-a-directory");
        std::fs::write(&root_file, "occupied").unwrap();
        let ledger = SessionLedger::new(root_file, "session-1").unwrap();
        let now = Utc::now();
        let evaluation = evaluate_json(&request("user_cancelled", json!({}), 1, now), now).unwrap();
        assert!(record_evaluation(&ledger, evaluation).is_err());
        assert!(!ledger.path().exists());
    }

    #[test]
    fn paused_or_unsupported_reflex_cannot_exit_as_success() {
        assert_eq!(outcome_exit_code(ReflexOutcome::Responded), 0);
        assert_ne!(outcome_exit_code(ReflexOutcome::Denied), 0);
        assert_ne!(outcome_exit_code(ReflexOutcome::Paused), 0);
        assert_ne!(outcome_exit_code(ReflexOutcome::Unsupported), 0);
    }
}
