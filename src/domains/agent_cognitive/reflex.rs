use super::contracts::{
    EvidenceKind, MESSAGE_SCHEMA_VERSION, MessageContext, Observation, ObservationKind,
    ReflexDecision, ReflexOutcome,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[path = "reflex_registry.rs"]
mod registry;
use registry::{EVENT_REGISTRY, event_registry_fingerprint};

pub const REFLEX_RULE_VERSION: &str = "phase-a-v1";
pub const MAX_REFLEX_INPUT_BYTES: usize = 64 * 1024;
const MAX_EVIDENCE_AGE_SECONDS: i64 = 300;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReflexRequest {
    pub context: MessageContext,
    pub observed_at: String,
    pub event_type: String,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct ReflexEvaluation {
    pub event_type: String,
    pub input_fingerprint: String,
    pub registry_fingerprint: String,
    pub decision: ReflexDecision,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResultPayload {
    passed: bool,
    diagnostic_code: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeadlinePayload {
    task_deadline_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FingerprintPayload {
    action_fingerprint: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BaselinePayload {
    expected_fingerprint: String,
    actual_fingerprint: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionPayload {
    action_id: String,
}

pub fn evaluate_json(input: &str, now: DateTime<Utc>) -> Result<ReflexEvaluation, String> {
    if input.len() > MAX_REFLEX_INPUT_BYTES {
        return Err("invalid_reflex_input".into());
    }
    let request: ReflexRequest =
        serde_json::from_str(input).map_err(|_| "invalid_reflex_input".to_string())?;
    if request.event_type.len() > 64 || !is_token(&request.event_type) {
        return Err("invalid_reflex_input".into());
    }
    let canonical = serde_json::to_vec(&request).map_err(|_| "invalid_reflex_input".to_string())?;
    let input_fingerprint = Sha256::digest(canonical)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let event_type = request.event_type.clone();
    let decision = match parse_observation_kind(&request.event_type, &request.payload, now) {
        Ok(kind) => {
            if validate_event_evidence(&request.event_type, &request.context).is_err() {
                unsupported_decision(
                    request.context.clone(),
                    &request.observed_at,
                    "SAFETY_UNTRUSTED_EVIDENCE",
                    "UNTRUSTED_EVIDENCE",
                    "事件缺少匹配且新鲜的来源证据；已暂停处理。",
                    now,
                )
            } else {
                decide(
                    Observation {
                        context: request.context.clone(),
                        observed_at: request.observed_at.clone(),
                        kind,
                    },
                    now,
                )
            }
        }
        Err(error) => unsupported_decision(
            request.context.clone(),
            &request.observed_at,
            if error == "unknown_reflex_event" {
                "REFLEX_UNKNOWN_EVENT"
            } else {
                "REFLEX_MALFORMED_EVENT"
            },
            if error == "unknown_reflex_event" {
                "UNKNOWN_EVENT"
            } else {
                "MALFORMED_EVENT"
            },
            if error == "unknown_reflex_event" {
                "事件类型未登记；已暂停处理。"
            } else {
                "事件结构无效；已暂停处理。"
            },
            now,
        ),
    };
    Ok(ReflexEvaluation {
        event_type,
        input_fingerprint,
        registry_fingerprint: event_registry_fingerprint(),
        decision,
    })
}

fn parse_observation_kind(
    event_type: &str,
    payload: &Value,
    now: DateTime<Utc>,
) -> Result<ObservationKind, String> {
    let kind = match event_type {
        "test_result" | "build_result" => {
            let result: ResultPayload = parse_payload(payload)?;
            if result
                .diagnostic_code
                .as_ref()
                .is_some_and(|code| code.len() > 64 || !is_token(code))
            {
                return Err("malformed_reflex_event".into());
            }
            if event_type == "test_result" {
                ObservationKind::TestResult {
                    passed: result.passed,
                    diagnostic_code: result.diagnostic_code,
                }
            } else {
                ObservationKind::BuildResult {
                    passed: result.passed,
                    diagnostic_code: result.diagnostic_code,
                }
            }
        }
        "user_cancelled" if empty_payload(payload) => ObservationKind::UserCancelled,
        "authorization_revoked" if empty_payload(payload) => ObservationKind::AuthorizationRevoked,
        "deadline_expired" => {
            let value: DeadlinePayload = parse_payload(payload)?;
            let deadline = DateTime::parse_from_rfc3339(&value.task_deadline_at)
                .map_err(|_| "malformed_reflex_event".to_string())?
                .with_timezone(&Utc);
            if deadline > now {
                return Err("malformed_reflex_event".into());
            }
            ObservationKind::DeadlineExpired {
                task_deadline_at: value.task_deadline_at,
            }
        }
        "duplicate_action" => {
            let value: FingerprintPayload = parse_payload(payload)?;
            if !is_fingerprint(&value.action_fingerprint) {
                return Err("malformed_reflex_event".into());
            }
            ObservationKind::DuplicateAction {
                action_fingerprint: value.action_fingerprint,
            }
        }
        "stale_workspace_baseline" => {
            let value: BaselinePayload = parse_payload(payload)?;
            if !is_fingerprint(&value.expected_fingerprint)
                || !is_fingerprint(&value.actual_fingerprint)
                || value.expected_fingerprint == value.actual_fingerprint
            {
                return Err("malformed_reflex_event".into());
            }
            ObservationKind::StaleWorkspaceBaseline {
                expected_fingerprint: value.expected_fingerprint,
                actual_fingerprint: value.actual_fingerprint,
            }
        }
        "verification_missing" => {
            let value: ActionPayload = parse_payload(payload)?;
            if !is_token(&value.action_id) {
                return Err("malformed_reflex_event".into());
            }
            ObservationKind::VerificationMissing {
                action_id: value.action_id,
            }
        }
        _ => return Err("unknown_reflex_event".into()),
    };
    Ok(kind)
}

fn decide(observation: Observation, now: DateTime<Utc>) -> ReflexDecision {
    let context = observation.context;
    if validate_context(&context, &observation.observed_at, now).is_err() {
        return decision(
            context,
            "SAFETY_INVALID_OBSERVATION",
            ReflexOutcome::Unsupported,
            "INVALID_OBSERVATION",
            "事件来源、版本、时效或工作区证据无效；已暂停处理。",
        );
    }

    match observation.kind {
        ObservationKind::TestResult { passed, .. } => decision(
            context,
            "PHASE_A_TEST_RESULT",
            ReflexOutcome::Responded,
            if passed {
                "TEST_RESULT_RECORDED"
            } else {
                "TEST_FAILURE_RECORDED"
            },
            if passed {
                "已记录测试结果；此事件不代表 Run 已完成。"
            } else {
                "已记录测试失败；Phase A 不推测修复方案，Run 保持未完成。"
            },
        ),
        ObservationKind::BuildResult { passed, .. } => decision(
            context,
            "PHASE_A_BUILD_RESULT",
            ReflexOutcome::Responded,
            if passed {
                "BUILD_RESULT_RECORDED"
            } else {
                "BUILD_FAILURE_RECORDED"
            },
            if passed {
                "已记录构建结果；此事件不代表 Run 已完成。"
            } else {
                "已记录构建失败；Phase A 不推测修复方案，Run 保持未完成。"
            },
        ),
        ObservationKind::UserCancelled => decision(
            context,
            "SAFETY_USER_CANCELLED",
            ReflexOutcome::Paused,
            "CANCELLATION_ACKNOWLEDGED",
            "已收到取消事件；暂停后续动作。",
        ),
        ObservationKind::AuthorizationRevoked => decision(
            context,
            "SAFETY_AUTHORIZATION_REVOKED",
            ReflexOutcome::Denied,
            "AUTHORIZATION_REVOKED",
            "授权已撤销；拒绝后续动作。",
        ),
        ObservationKind::DeadlineExpired { .. } => decision(
            context,
            "SAFETY_DEADLINE_EXPIRED",
            ReflexOutcome::Paused,
            "DEADLINE_EXPIRED",
            "任务期限已过；暂停并等待新的授权或输入。",
        ),
        ObservationKind::DuplicateAction { .. } => decision(
            context,
            "SAFETY_DUPLICATE_ACTION",
            ReflexOutcome::Denied,
            "DUPLICATE_ACTION_BLOCKED",
            "检测到重复动作；拒绝重复派发。",
        ),
        ObservationKind::StaleWorkspaceBaseline { .. } => decision(
            context,
            "SAFETY_STALE_WORKSPACE",
            ReflexOutcome::Paused,
            "WORKSPACE_BASELINE_STALE",
            "工作区基线已变化；暂停并要求重新观察。",
        ),
        ObservationKind::VerificationMissing { .. } => decision(
            context,
            "SAFETY_VERIFICATION_REQUIRED",
            ReflexOutcome::Paused,
            "VERIFICATION_MISSING",
            "缺少独立验证收据；Run 不得标记完成。",
        ),
    }
}

fn unsupported_decision(
    context: MessageContext,
    observed_at: &str,
    rule_id: &str,
    response_code: &str,
    response: &str,
    now: DateTime<Utc>,
) -> ReflexDecision {
    if validate_context(&context, observed_at, now).is_err() {
        return decision(
            context,
            "SAFETY_INVALID_OBSERVATION",
            ReflexOutcome::Unsupported,
            "INVALID_OBSERVATION",
            "事件来源、版本、时效或工作区证据无效；已暂停处理。",
        );
    }
    decision(
        context,
        rule_id,
        ReflexOutcome::Unsupported,
        response_code,
        response,
    )
}

fn decision(
    context: MessageContext,
    rule_id: &str,
    outcome: ReflexOutcome,
    response_code: &str,
    response: &str,
) -> ReflexDecision {
    ReflexDecision {
        context,
        rule_version: REFLEX_RULE_VERSION.into(),
        rule_id: rule_id.into(),
        outcome,
        response_code: response_code.into(),
        response: response.into(),
        suggested_action: None,
    }
}

fn validate_context(
    context: &MessageContext,
    observed_at: &str,
    now: DateTime<Utc>,
) -> Result<(), ()> {
    if context.schema_version != MESSAGE_SCHEMA_VERSION
        || !is_token(&context.session_id)
        || !is_token(&context.run_id)
        || !is_fingerprint(&context.run_fingerprint)
        || !is_fingerprint(&context.workspace_fingerprint)
        || context.task_id.as_ref().is_some_and(|task| !is_token(task))
        || context.event_sequence == 0
        || !is_token(&context.idempotency_key)
        || context.evidence.is_empty()
    {
        return Err(());
    }
    let deadline = DateTime::parse_from_rfc3339(&context.deadline_at)
        .map_err(|_| ())?
        .with_timezone(&Utc);
    let observed = DateTime::parse_from_rfc3339(observed_at)
        .map_err(|_| ())?
        .with_timezone(&Utc);
    if deadline <= now
        || observed < now - chrono::Duration::seconds(MAX_EVIDENCE_AGE_SECONDS)
        || observed > now + chrono::Duration::minutes(5)
    {
        return Err(());
    }
    if !context.evidence.iter().all(|evidence| {
        if !is_token(&evidence.source) || !is_fingerprint(&evidence.fingerprint) {
            return false;
        }
        let Ok(observed_at) = DateTime::parse_from_rfc3339(&evidence.observed_at) else {
            return false;
        };
        let Ok(valid_until) = DateTime::parse_from_rfc3339(&evidence.valid_until) else {
            return false;
        };
        let observed_at = observed_at.with_timezone(&Utc);
        let valid_until = valid_until.with_timezone(&Utc);
        observed_at <= now + chrono::Duration::minutes(5)
            && observed_at >= now - chrono::Duration::seconds(MAX_EVIDENCE_AGE_SECONDS)
            && observed_at <= observed + chrono::Duration::seconds(5)
            && valid_until > now
            && valid_until >= observed_at
    }) || !context.evidence.iter().any(|evidence| {
        evidence.kind == EvidenceKind::Workspace
            && evidence.fingerprint == context.workspace_fingerprint
    }) || !context.evidence.iter().any(|evidence| {
        evidence.kind == EvidenceKind::Run
            && evidence.source == "run_snapshot"
            && evidence.fingerprint == context.run_fingerprint
    }) {
        return Err(());
    }
    Ok(())
}

fn validate_event_evidence(event_type: &str, context: &MessageContext) -> Result<(), ()> {
    let spec = EVENT_REGISTRY
        .iter()
        .find(|spec| spec.event_type == event_type)
        .ok_or(())?;
    if context.evidence.iter().any(|evidence| {
        evidence.kind == spec.evidence_kind && evidence.source == spec.evidence_source
    }) {
        return Ok(());
    }
    Err(())
}

fn parse_payload<T: for<'de> Deserialize<'de>>(payload: &Value) -> Result<T, String> {
    serde_json::from_value(payload.clone()).map_err(|_| "malformed_reflex_event".to_string())
}

fn empty_payload(payload: &Value) -> bool {
    payload.as_object().is_some_and(serde_json::Map::is_empty)
}

fn is_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn is_fingerprint(value: &str) -> bool {
    (16..=128).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
#[path = "reflex_tests.rs"]
mod tests;
