use super::*;
use crate::domains::agent_cognitive::contracts::EvidenceRef;
use serde_json::json;

fn request(event_type: &str, payload: Value, now: DateTime<Utc>) -> String {
    serde_json::to_string(&ReflexRequest {
        context: MessageContext {
            schema_version: MESSAGE_SCHEMA_VERSION,
            session_id: "session-1".into(),
            run_id: "run-1".into(),
            run_fingerprint: "c0".repeat(32),
            workspace_fingerprint: "a1".repeat(32),
            task_id: Some("task-1".into()),
            event_sequence: 1,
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
                    kind: EvidenceKind::TestResult,
                    source: "test_runner".into(),
                    fingerprint: "b2".repeat(32),
                    observed_at: now.to_rfc3339(),
                    valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                },
                EvidenceRef {
                    kind: EvidenceKind::BuildResult,
                    source: "build_runner".into(),
                    fingerprint: "c3".repeat(32),
                    observed_at: now.to_rfc3339(),
                    valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                },
                EvidenceRef {
                    kind: EvidenceKind::Observation,
                    source: "explicit_cli".into(),
                    fingerprint: "d4".repeat(32),
                    observed_at: now.to_rfc3339(),
                    valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                },
                EvidenceRef {
                    kind: EvidenceKind::RuntimeState,
                    source: "authorization_guard".into(),
                    fingerprint: "e5".repeat(32),
                    observed_at: now.to_rfc3339(),
                    valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                },
                EvidenceRef {
                    kind: EvidenceKind::RuntimeState,
                    source: "task_runtime".into(),
                    fingerprint: "f6".repeat(32),
                    observed_at: now.to_rfc3339(),
                    valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                },
                EvidenceRef {
                    kind: EvidenceKind::RuntimeState,
                    source: "tool_execution_gateway".into(),
                    fingerprint: "a7".repeat(32),
                    observed_at: now.to_rfc3339(),
                    valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                },
                EvidenceRef {
                    kind: EvidenceKind::Verifier,
                    source: "independent_verifier".into(),
                    fingerprint: "b8".repeat(32),
                    observed_at: now.to_rfc3339(),
                    valid_until: (now + chrono::Duration::minutes(1)).to_rfc3339(),
                },
            ],
            plan_revision: 0,
            deadline_at: (now + chrono::Duration::minutes(1)).to_rfc3339(),
            idempotency_key: "event-1".into(),
        },
        observed_at: now.to_rfc3339(),
        event_type: event_type.into(),
        payload,
    })
    .unwrap()
}

#[test]
fn test_failure_is_recorded_without_claiming_completion() {
    let now = Utc::now();
    let result = evaluate_json(
        &request(
            "test_result",
            json!({"passed":false,"diagnostic_code":"E_TEST"}),
            now,
        ),
        now,
    )
    .unwrap();
    assert_eq!(result.decision.outcome, ReflexOutcome::Responded);
    assert_eq!(result.decision.response_code, "TEST_FAILURE_RECORDED");
    assert!(result.decision.response.contains("保持未完成"));
    assert_eq!(result.decision.suggested_action, None);
}

#[test]
fn unknown_event_is_unsupported_without_an_action() {
    let now = Utc::now();
    let result = evaluate_json(&request("free_form_request", json!({}), now), now).unwrap();
    assert_eq!(result.decision.outcome, ReflexOutcome::Unsupported);
    assert_eq!(result.decision.response_code, "UNKNOWN_EVENT");
    assert_eq!(result.decision.suggested_action, None);
}

#[test]
fn revoked_authorization_is_a_fixed_deny_rule() {
    let now = Utc::now();
    let result = evaluate_json(&request("authorization_revoked", json!({}), now), now).unwrap();
    assert_eq!(result.decision.outcome, ReflexOutcome::Denied);
    assert_eq!(result.decision.rule_id, "SAFETY_AUTHORIZATION_REVOKED");
}

fn event_case(
    event_type: &str,
    now: DateTime<Utc>,
) -> (Value, &'static str, &'static str, ReflexOutcome) {
    match event_type {
        "test_result" => (
            json!({"passed":false,"diagnostic_code":"E_TEST"}),
            "TEST_FAILURE_RECORDED",
            "已记录测试失败；Phase A 不推测修复方案，Run 保持未完成。",
            ReflexOutcome::Responded,
        ),
        "build_result" => (
            json!({"passed":false,"diagnostic_code":"E_BUILD"}),
            "BUILD_FAILURE_RECORDED",
            "已记录构建失败；Phase A 不推测修复方案，Run 保持未完成。",
            ReflexOutcome::Responded,
        ),
        "user_cancelled" => (
            json!({}),
            "CANCELLATION_ACKNOWLEDGED",
            "已收到取消事件；暂停后续动作。",
            ReflexOutcome::Paused,
        ),
        "authorization_revoked" => (
            json!({}),
            "AUTHORIZATION_REVOKED",
            "授权已撤销；拒绝后续动作。",
            ReflexOutcome::Denied,
        ),
        "deadline_expired" => (
            json!({"task_deadline_at":(now - chrono::Duration::seconds(1)).to_rfc3339()}),
            "DEADLINE_EXPIRED",
            "任务期限已过；暂停并等待新的授权或输入。",
            ReflexOutcome::Paused,
        ),
        "duplicate_action" => (
            json!({"action_fingerprint":"c3".repeat(32)}),
            "DUPLICATE_ACTION_BLOCKED",
            "检测到重复动作；拒绝重复派发。",
            ReflexOutcome::Denied,
        ),
        "stale_workspace_baseline" => (
            json!({"expected_fingerprint":"d4".repeat(32),"actual_fingerprint":"e5".repeat(32)}),
            "WORKSPACE_BASELINE_STALE",
            "工作区基线已变化；暂停并要求重新观察。",
            ReflexOutcome::Paused,
        ),
        "verification_missing" => (
            json!({"action_id":"action-1"}),
            "VERIFICATION_MISSING",
            "缺少独立验证收据；Run 不得标记完成。",
            ReflexOutcome::Paused,
        ),
        _ => panic!("event not in frozen registry: {event_type}"),
    }
}

#[test]
fn frozen_event_registry_has_eight_fresh_source_bound_events() {
    let now = Utc::now();
    assert_eq!(EVENT_REGISTRY.len(), 8);
    for spec in EVENT_REGISTRY {
        let (payload, expected_code, expected_response, expected_outcome) =
            event_case(spec.event_type, now);
        let result = evaluate_json(&request(spec.event_type, payload, now), now).unwrap();
        assert_eq!(result.decision.rule_id, spec.rule_id, "{}", spec.event_type);
        assert_eq!(
            result.decision.response_code, expected_code,
            "{}",
            spec.event_type
        );
        assert_eq!(
            result.decision.response, expected_response,
            "{}",
            spec.event_type
        );
        assert_eq!(
            result.decision.outcome, expected_outcome,
            "{}",
            spec.event_type
        );
        assert_eq!(
            result.decision.suggested_action, None,
            "{}",
            spec.event_type
        );
    }
    assert_eq!(
        event_registry_fingerprint(),
        "da50044613f272c26be2d95c5b3d75cd30ad9a77b0f47e23110ae26fa473435f"
    );
}

#[test]
fn stale_or_wrong_source_evidence_pauses_instead_of_claiming_a_result() {
    let now = Utc::now();
    let mut request: ReflexRequest = serde_json::from_str(&request(
        "test_result",
        json!({"passed":false,"diagnostic_code":"E_TEST"}),
        now,
    ))
    .unwrap();
    request
        .context
        .evidence
        .retain(|evidence| evidence.source != "test_runner");
    let input = serde_json::to_string(&request).unwrap();
    let result = evaluate_json(&input, now).unwrap();
    assert_eq!(result.decision.outcome, ReflexOutcome::Unsupported);
    assert_eq!(result.decision.response_code, "UNTRUSTED_EVIDENCE");
}

#[test]
fn expired_evidence_is_rejected_and_malformed_payload_is_unsupported() {
    let now = Utc::now();
    let mut stale: ReflexRequest = serde_json::from_str(&request(
        "test_result",
        json!({"passed": false, "diagnostic_code": "E_TEST"}),
        now,
    ))
    .unwrap();
    stale.context.evidence[0].observed_at = (now - chrono::Duration::minutes(10)).to_rfc3339();
    let result = evaluate_json(&serde_json::to_string(&stale).unwrap(), now).unwrap();
    assert_eq!(result.decision.response_code, "INVALID_OBSERVATION");
    assert_eq!(result.decision.suggested_action, None);

    let mut stale_event: ReflexRequest = serde_json::from_str(&request(
        "test_result",
        json!({"passed": false, "diagnostic_code": "E_TEST"}),
        now,
    ))
    .unwrap();
    stale_event.observed_at = (now - chrono::Duration::minutes(10)).to_rfc3339();
    let result = evaluate_json(&serde_json::to_string(&stale_event).unwrap(), now).unwrap();
    assert_eq!(result.decision.response_code, "INVALID_OBSERVATION");

    let malformed =
        evaluate_json(&request("test_result", json!({"passed": "yes"}), now), now).unwrap();
    assert_eq!(malformed.decision.response_code, "MALFORMED_EVENT");
    assert_eq!(malformed.decision.suggested_action, None);
}
