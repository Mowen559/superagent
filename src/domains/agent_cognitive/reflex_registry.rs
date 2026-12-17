use super::super::contracts::EvidenceKind;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy)]
pub(super) struct EventSpec {
    pub(super) event_type: &'static str,
    pub(super) evidence_kind: EvidenceKind,
    pub(super) evidence_source: &'static str,
    pub(super) rule_id: &'static str,
    pub(super) response_policy: &'static str,
}

pub(super) const EVENT_REGISTRY: [EventSpec; 8] = [
    EventSpec {
        event_type: "test_result",
        evidence_kind: EvidenceKind::TestResult,
        evidence_source: "test_runner",
        rule_id: "PHASE_A_TEST_RESULT",
        response_policy: "pass=respond:TEST_RESULT_RECORDED:已记录测试结果；此事件不代表 Run 已完成。|fail=respond:TEST_FAILURE_RECORDED:已记录测试失败；Phase A 不推测修复方案，Run 保持未完成。",
    },
    EventSpec {
        event_type: "build_result",
        evidence_kind: EvidenceKind::BuildResult,
        evidence_source: "build_runner",
        rule_id: "PHASE_A_BUILD_RESULT",
        response_policy: "pass=respond:BUILD_RESULT_RECORDED:已记录构建结果；此事件不代表 Run 已完成。|fail=respond:BUILD_FAILURE_RECORDED:已记录构建失败；Phase A 不推测修复方案，Run 保持未完成。",
    },
    EventSpec {
        event_type: "user_cancelled",
        evidence_kind: EvidenceKind::Observation,
        evidence_source: "explicit_cli",
        rule_id: "SAFETY_USER_CANCELLED",
        response_policy: "pause:CANCELLATION_ACKNOWLEDGED:已收到取消事件；暂停后续动作。",
    },
    EventSpec {
        event_type: "authorization_revoked",
        evidence_kind: EvidenceKind::RuntimeState,
        evidence_source: "authorization_guard",
        rule_id: "SAFETY_AUTHORIZATION_REVOKED",
        response_policy: "deny:AUTHORIZATION_REVOKED:授权已撤销；拒绝后续动作。",
    },
    EventSpec {
        event_type: "deadline_expired",
        evidence_kind: EvidenceKind::RuntimeState,
        evidence_source: "task_runtime",
        rule_id: "SAFETY_DEADLINE_EXPIRED",
        response_policy: "pause:DEADLINE_EXPIRED:任务期限已过；暂停并等待新的授权或输入。",
    },
    EventSpec {
        event_type: "duplicate_action",
        evidence_kind: EvidenceKind::RuntimeState,
        evidence_source: "tool_execution_gateway",
        rule_id: "SAFETY_DUPLICATE_ACTION",
        response_policy: "deny:DUPLICATE_ACTION_BLOCKED:检测到重复动作；拒绝重复派发。",
    },
    EventSpec {
        event_type: "stale_workspace_baseline",
        evidence_kind: EvidenceKind::Workspace,
        evidence_source: "workspace_guard",
        rule_id: "SAFETY_STALE_WORKSPACE",
        response_policy: "pause:WORKSPACE_BASELINE_STALE:工作区基线已变化；暂停并要求重新观察。",
    },
    EventSpec {
        event_type: "verification_missing",
        evidence_kind: EvidenceKind::Verifier,
        evidence_source: "independent_verifier",
        rule_id: "SAFETY_VERIFICATION_REQUIRED",
        response_policy: "pause:VERIFICATION_MISSING:缺少独立验证收据；Run 不得标记完成。",
    },
];

pub(super) fn event_registry_fingerprint() -> String {
    let registry = EVENT_REGISTRY
        .iter()
        .map(|spec| {
            format!(
                "{}|{:?}|{}|{}|{}|no_action",
                spec.event_type,
                spec.evidence_kind,
                spec.evidence_source,
                spec.rule_id,
                spec.response_policy
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Sha256::digest(registry.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
