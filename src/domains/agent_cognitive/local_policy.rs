//! Compact, data-only local policy bundles.
//!
//! This module interprets bounded diagnostic rankings. It never runs tools,
//! loads code, invokes a model, or claims that a policy was GPU-trained.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const POLICY_SCHEMA_VERSION: u16 = 1;
/// Parser safety limit; target-device performance budgets are certified separately.
pub const MAX_POLICY_BUNDLE_BYTES: usize = 1024 * 1024;
const MAX_POLICY_RULES: usize = 1024;
const MAX_RULE_CONDITIONS: usize = 8;
const MAX_RULE_ACTIONS: usize = 8;
const MAX_ID_BYTES: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    Test,
    Build,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticAction {
    InspectFailureOutput,
    RerunFailingTarget,
    InspectChangedFiles,
    TraceRelevantCallers,
    ReviewRelatedContract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionOutcome {
    Passed,
    Failed,
    Inconclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureKey {
    FailureKind,
    ErrorFingerprint,
    LastAction,
    LastActionOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum FeatureValue {
    FailureKind(FailureKind),
    ErrorFingerprint(String),
    Action(DiagnosticAction),
    ActionOutcome(ActionOutcome),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureCondition {
    pub key: FeatureKey,
    pub value: FeatureValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairedActionEvidence {
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
}

impl PairedActionEvidence {
    fn support(&self) -> u64 {
        u64::from(self.wins) + u64::from(self.losses) + u64::from(self.ties)
    }

    fn score_permille(&self) -> u16 {
        let support = self.support();
        if support == 0 {
            return 0;
        }
        let points = u64::from(self.wins) * 2 + u64::from(self.ties);
        ((points * 1000) / (support * 2)) as u16
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RankedAction {
    pub action: DiagnosticAction,
    pub evidence: PairedActionEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyRule {
    pub rule_id: String,
    pub conditions: Vec<FeatureCondition>,
    pub minimum_support: u32,
    pub minimum_score_permille: u16,
    pub actions: Vec<RankedAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyBundle {
    pub schema_version: u16,
    pub bundle_id: String,
    pub project_fingerprint: String,
    pub training_dataset_fingerprint: String,
    pub optimizer_fingerprint: Option<String>,
    pub gpu_update_receipt_fingerprint: Option<String>,
    pub holdout_report_fingerprint: Option<String>,
    pub parent_fingerprint: Option<String>,
    pub rules: Vec<PolicyRule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyObservation {
    pub project_fingerprint: String,
    pub failure_kind: FailureKind,
    pub error_fingerprint: Option<String>,
    pub last_action: Option<DiagnosticAction>,
    pub last_action_outcome: Option<ActionOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbstainReason {
    ProjectScopeMismatch,
    NoMatchingRule,
    InsufficientPairedEvidence,
    BelowMinimumScore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyRecommendation {
    pub bundle_fingerprint: String,
    pub rule_id: String,
    pub action: DiagnosticAction,
    /// Paired win/tie/loss score, not a probability or statistical confidence.
    pub score_permille: u16,
    pub paired_support: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyDecision {
    Recommend(PolicyRecommendation),
    Abstain(AbstainReason),
}

/// A structurally valid bundle. This does not imply holdout certification or GPU provenance.
#[derive(Debug, Clone)]
pub struct ParsedPolicyBundle {
    bundle: PolicyBundle,
    fingerprint: String,
}

impl PolicyBundle {
    pub fn from_json(bytes: &[u8]) -> Result<ParsedPolicyBundle, &'static str> {
        if bytes.is_empty() || bytes.len() > MAX_POLICY_BUNDLE_BYTES {
            return Err("policy_bundle_size_invalid");
        }
        let bundle: Self = serde_json::from_slice(bytes).map_err(|_| "policy_bundle_invalid")?;
        bundle.validate()
    }

    pub fn to_json(&self) -> Result<Vec<u8>, &'static str> {
        validate_bundle(self)?;
        let bytes = serde_json::to_vec(self).map_err(|_| "policy_bundle_invalid")?;
        if bytes.len() > MAX_POLICY_BUNDLE_BYTES {
            return Err("policy_bundle_size_invalid");
        }
        Ok(bytes)
    }

    /// Validate the data format only; governance must certify before runtime activation.
    pub fn validate(self) -> Result<ParsedPolicyBundle, &'static str> {
        validate_bundle(&self)?;
        let bytes = serde_json::to_vec(&self).map_err(|_| "policy_bundle_invalid")?;
        if bytes.len() > MAX_POLICY_BUNDLE_BYTES {
            return Err("policy_bundle_size_invalid");
        }
        let fingerprint = crate::shared_kernel::crypto::sha256_hex(&bytes);
        Ok(ParsedPolicyBundle {
            bundle: self,
            fingerprint,
        })
    }
}

impl ParsedPolicyBundle {
    pub fn id(&self) -> &str {
        &self.bundle.bundle_id
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn project_fingerprint(&self) -> &str {
        &self.bundle.project_fingerprint
    }

    pub fn gpu_update_receipt_fingerprint(&self) -> Option<&str> {
        self.bundle.gpu_update_receipt_fingerprint.as_deref()
    }

    pub fn recommend(
        &self,
        observation: &PolicyObservation,
    ) -> Result<PolicyDecision, &'static str> {
        validate_observation(observation)?;
        if observation.project_fingerprint != self.bundle.project_fingerprint {
            return Ok(PolicyDecision::Abstain(AbstainReason::ProjectScopeMismatch));
        }

        let mut matched = false;
        let mut adequate_support = false;
        let mut eligible = Vec::new();
        for rule in &self.bundle.rules {
            if !rule_matches(rule, observation) {
                continue;
            }
            matched = true;
            for candidate in &rule.actions {
                let support = candidate.evidence.support();
                if support < u64::from(rule.minimum_support) {
                    continue;
                }
                adequate_support = true;
                let score = candidate.evidence.score_permille();
                if score >= rule.minimum_score_permille {
                    eligible.push(EligibleAction {
                        specificity: rule.conditions.len(),
                        rule_id: &rule.rule_id,
                        action: candidate.action,
                        score,
                        support,
                    });
                }
            }
        }

        eligible.sort_by(|left, right| {
            right
                .specificity
                .cmp(&left.specificity)
                .then_with(|| right.score.cmp(&left.score))
                .then_with(|| right.support.cmp(&left.support))
                .then_with(|| left.rule_id.cmp(right.rule_id))
                .then_with(|| left.action.cmp(&right.action))
        });
        if let Some(best) = eligible.first() {
            return Ok(PolicyDecision::Recommend(PolicyRecommendation {
                bundle_fingerprint: self.fingerprint.clone(),
                rule_id: best.rule_id.to_string(),
                action: best.action,
                score_permille: best.score,
                paired_support: best.support,
            }));
        }
        let reason = if !matched {
            AbstainReason::NoMatchingRule
        } else if !adequate_support {
            AbstainReason::InsufficientPairedEvidence
        } else {
            AbstainReason::BelowMinimumScore
        };
        Ok(PolicyDecision::Abstain(reason))
    }
}

struct EligibleAction<'a> {
    specificity: usize,
    rule_id: &'a str,
    action: DiagnosticAction,
    score: u16,
    support: u64,
}

fn validate_bundle(bundle: &PolicyBundle) -> Result<(), &'static str> {
    if bundle.schema_version != POLICY_SCHEMA_VERSION {
        return Err("policy_schema_unsupported");
    }
    if !valid_id(&bundle.bundle_id)
        || !valid_fingerprint(&bundle.project_fingerprint)
        || !valid_fingerprint(&bundle.training_dataset_fingerprint)
        || !optional_fingerprint(bundle.optimizer_fingerprint.as_deref())
        || !optional_fingerprint(bundle.gpu_update_receipt_fingerprint.as_deref())
        || !optional_fingerprint(bundle.holdout_report_fingerprint.as_deref())
        || !optional_fingerprint(bundle.parent_fingerprint.as_deref())
    {
        return Err("policy_bundle_metadata_invalid");
    }
    if bundle.rules.is_empty() || bundle.rules.len() > MAX_POLICY_RULES {
        return Err("policy_rule_count_invalid");
    }

    let mut rule_ids = HashSet::new();
    for rule in &bundle.rules {
        validate_rule(rule)?;
        if !rule_ids.insert(&rule.rule_id) {
            return Err("policy_rule_id_duplicate");
        }
    }
    Ok(())
}

fn validate_rule(rule: &PolicyRule) -> Result<(), &'static str> {
    if !valid_id(&rule.rule_id)
        || rule.conditions.is_empty()
        || rule.conditions.len() > MAX_RULE_CONDITIONS
        || rule.actions.is_empty()
        || rule.actions.len() > MAX_RULE_ACTIONS
        || rule.minimum_support == 0
        || !(500..=1000).contains(&rule.minimum_score_permille)
    {
        return Err("policy_rule_invalid");
    }
    let mut keys = HashSet::new();
    for condition in &rule.conditions {
        validate_condition(condition)?;
        if !keys.insert(condition.key) {
            return Err("policy_condition_duplicate");
        }
    }
    let mut actions = HashSet::new();
    for candidate in &rule.actions {
        if !actions.insert(candidate.action) {
            return Err("policy_action_duplicate");
        }
    }
    Ok(())
}

fn validate_condition(condition: &FeatureCondition) -> Result<(), &'static str> {
    match (condition.key, &condition.value) {
        (FeatureKey::FailureKind, FeatureValue::FailureKind(_))
        | (FeatureKey::LastAction, FeatureValue::Action(_))
        | (FeatureKey::LastActionOutcome, FeatureValue::ActionOutcome(_)) => Ok(()),
        (FeatureKey::ErrorFingerprint, FeatureValue::ErrorFingerprint(value))
            if valid_fingerprint(value) =>
        {
            Ok(())
        }
        _ => Err("policy_condition_type_invalid"),
    }
}

fn validate_observation(observation: &PolicyObservation) -> Result<(), &'static str> {
    if !valid_fingerprint(&observation.project_fingerprint)
        || !optional_fingerprint(observation.error_fingerprint.as_deref())
        || observation.last_action.is_some() != observation.last_action_outcome.is_some()
    {
        return Err("policy_observation_invalid");
    }
    Ok(())
}

fn rule_matches(rule: &PolicyRule, observation: &PolicyObservation) -> bool {
    rule.conditions
        .iter()
        .all(|condition| match (&condition.key, &condition.value) {
            (FeatureKey::FailureKind, FeatureValue::FailureKind(value)) => {
                observation.failure_kind == *value
            }
            (FeatureKey::ErrorFingerprint, FeatureValue::ErrorFingerprint(value)) => {
                observation.error_fingerprint.as_ref() == Some(value)
            }
            (FeatureKey::LastAction, FeatureValue::Action(value)) => {
                observation.last_action == Some(*value)
            }
            (FeatureKey::LastActionOutcome, FeatureValue::ActionOutcome(value)) => {
                observation.last_action_outcome == Some(*value)
            }
            _ => false,
        })
}

fn optional_fingerprint(value: Option<&str>) -> bool {
    value.is_none_or(valid_fingerprint)
}

fn valid_fingerprint(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

#[cfg(test)]
#[path = "local_policy_tests.rs"]
mod tests;
