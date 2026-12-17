use super::*;

const PROJECT: &str = "a1";
const ERROR: &str = "b2";

fn evidence(wins: u32, losses: u32, ties: u32) -> PairedActionEvidence {
    PairedActionEvidence { wins, losses, ties }
}

fn bundle() -> PolicyBundle {
    PolicyBundle {
        schema_version: POLICY_SCHEMA_VERSION,
        bundle_id: "build-diagnostic-v1".into(),
        project_fingerprint: PROJECT.repeat(32),
        training_dataset_fingerprint: "c3".repeat(32),
        optimizer_fingerprint: None,
        gpu_update_receipt_fingerprint: None,
        holdout_report_fingerprint: None,
        parent_fingerprint: None,
        rules: vec![PolicyRule {
            rule_id: "test-failure".into(),
            conditions: vec![FeatureCondition {
                key: FeatureKey::FailureKind,
                value: FeatureValue::FailureKind(FailureKind::Test),
            }],
            minimum_support: 5,
            minimum_score_permille: 600,
            actions: vec![
                RankedAction {
                    action: DiagnosticAction::InspectFailureOutput,
                    evidence: evidence(7, 2, 1),
                },
                RankedAction {
                    action: DiagnosticAction::RerunFailingTarget,
                    evidence: evidence(4, 5, 1),
                },
            ],
        }],
    }
}

fn observation() -> PolicyObservation {
    PolicyObservation {
        project_fingerprint: PROJECT.repeat(32),
        failure_kind: FailureKind::Test,
        error_fingerprint: Some(ERROR.repeat(32)),
        last_action: None,
        last_action_outcome: None,
    }
}

#[test]
fn bundle_serialization_is_bounded_and_fingerprinted() {
    let bytes = bundle().to_json().unwrap();
    assert!(bytes.len() <= MAX_POLICY_BUNDLE_BYTES);
    let parsed = PolicyBundle::from_json(&bytes).unwrap();
    assert_eq!(parsed.id(), "build-diagnostic-v1");
    assert_eq!(parsed.fingerprint().len(), 64);
    assert_eq!(parsed.gpu_update_receipt_fingerprint(), None);
}

#[test]
fn compact_bundle_recommends_best_supported_action_without_execution() {
    let validated = bundle().validate().unwrap();
    let decision = validated.recommend(&observation()).unwrap();
    let PolicyDecision::Recommend(recommendation) = decision else {
        panic!("expected a policy recommendation");
    };

    assert_eq!(
        recommendation.action,
        DiagnosticAction::InspectFailureOutput
    );
    assert_eq!(recommendation.score_permille, 750);
    assert_eq!(recommendation.paired_support, 10);
    assert_eq!(recommendation.rule_id, "test-failure");
    assert_eq!(recommendation.bundle_fingerprint, validated.fingerprint());
}

#[test]
fn policy_is_project_scoped_and_abstains_for_other_projects() {
    let validated = bundle().validate().unwrap();
    let mut input = observation();
    input.project_fingerprint = "d4".repeat(32);

    assert_eq!(
        validated.recommend(&input).unwrap(),
        PolicyDecision::Abstain(AbstainReason::ProjectScopeMismatch)
    );
}

#[test]
fn unsupported_task_and_weak_evidence_abstain() {
    let validated = bundle().validate().unwrap();
    let mut input = observation();
    input.failure_kind = FailureKind::Build;
    assert_eq!(
        validated.recommend(&input).unwrap(),
        PolicyDecision::Abstain(AbstainReason::NoMatchingRule)
    );

    let mut candidate = bundle();
    candidate.rules[0].minimum_support = 100;
    let validated = candidate.validate().unwrap();
    assert_eq!(
        validated.recommend(&observation()).unwrap(),
        PolicyDecision::Abstain(AbstainReason::InsufficientPairedEvidence)
    );
}

#[test]
fn below_threshold_actions_are_not_recommended() {
    let mut candidate = bundle();
    candidate.rules[0].minimum_score_permille = 800;
    let validated = candidate.validate().unwrap();
    assert_eq!(
        validated.recommend(&observation()).unwrap(),
        PolicyDecision::Abstain(AbstainReason::BelowMinimumScore)
    );
}

#[test]
fn parser_rejects_unknown_fields_and_oversized_payloads() {
    let mut value = serde_json::to_value(bundle()).unwrap();
    value["executable"] = serde_json::json!("run arbitrary code");
    let bytes = serde_json::to_vec(&value).unwrap();
    assert_eq!(
        PolicyBundle::from_json(&bytes).unwrap_err(),
        "policy_bundle_invalid"
    );

    let oversized = vec![b' '; MAX_POLICY_BUNDLE_BYTES + 1];
    assert_eq!(
        PolicyBundle::from_json(&oversized).unwrap_err(),
        "policy_bundle_size_invalid"
    );
}

#[test]
fn parser_rejects_untyped_conditions_and_unknown_actions() {
    let mut value = serde_json::to_value(bundle()).unwrap();
    value["rules"][0]["conditions"][0]["value"] =
        serde_json::json!({"kind":"error_fingerprint","value":"not-a-digest"});
    let bytes = serde_json::to_vec(&value).unwrap();
    assert_eq!(
        PolicyBundle::from_json(&bytes).unwrap_err(),
        "policy_condition_type_invalid"
    );

    let mut value = serde_json::to_value(bundle()).unwrap();
    value["rules"][0]["actions"][0]["action"] = serde_json::json!("run_shell_command");
    let bytes = serde_json::to_vec(&value).unwrap();
    assert_eq!(
        PolicyBundle::from_json(&bytes).unwrap_err(),
        "policy_bundle_invalid"
    );
}

#[test]
fn malformed_observations_are_rejected_before_matching() {
    let validated = bundle().validate().unwrap();
    let mut input = observation();
    input.last_action = Some(DiagnosticAction::InspectFailureOutput);
    assert_eq!(
        validated.recommend(&input).unwrap_err(),
        "policy_observation_invalid"
    );
}
