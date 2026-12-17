use super::{KnowledgeRegistry, RuleAtom, SemanticTerm};
use std::collections::BTreeMap;

mod inference;
#[path = "reasoning_terms.rs"]
mod reasoning_terms;
mod rewrite;

pub(super) fn sort_of(
    registry: &KnowledgeRegistry,
    term: &SemanticTerm,
) -> Result<String, &'static str> {
    reasoning_terms::sort_of(registry, term)
}

pub(super) fn is_subsort(registry: &KnowledgeRegistry, actual: &str, expected: &str) -> bool {
    reasoning_terms::is_subsort(registry, actual, expected)
}

pub(super) fn substitute_atom(
    atom: &RuleAtom,
    bindings: &BTreeMap<String, SemanticTerm>,
) -> Result<RuleAtom, &'static str> {
    reasoning_terms::substitute_atom(atom, bindings)
}

pub const DEFAULT_REWRITE_STEP_LIMIT: usize = 512;
pub const DEFAULT_INFERENCE_STEP_LIMIT: usize = 512;
pub const DEFAULT_INFERENCE_FACT_LIMIT: usize = 1024;
pub const DEFAULT_INFERENCE_BRANCH_LIMIT: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReasoningBudget {
    pub rewrite_steps: usize,
    pub inference_steps: usize,
    pub inference_facts: usize,
    pub inference_branches: usize,
}

impl Default for ReasoningBudget {
    fn default() -> Self {
        Self {
            rewrite_steps: DEFAULT_REWRITE_STEP_LIMIT,
            inference_steps: DEFAULT_INFERENCE_STEP_LIMIT,
            inference_facts: DEFAULT_INFERENCE_FACT_LIMIT,
            inference_branches: DEFAULT_INFERENCE_BRANCH_LIMIT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReasoningError {
    InvalidInput(String),
    BudgetExceeded,
    ProofInvalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewriteStep {
    pub rule_id: String,
    pub path: Vec<usize>,
    pub bindings: BTreeMap<String, SemanticTerm>,
    pub before: SemanticTerm,
    pub after: SemanticTerm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewriteProof {
    pub initial: SemanticTerm,
    pub normal_form: SemanticTerm,
    pub steps: Vec<RewriteStep>,
    pub knowledge_fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InferenceStep {
    pub rule_id: String,
    pub bindings: BTreeMap<String, SemanticTerm>,
    pub premises: Vec<RuleAtom>,
    pub conclusion: RuleAtom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivationProof {
    pub initial_facts: Vec<RuleAtom>,
    pub goal: RuleAtom,
    pub steps: Vec<InferenceStep>,
    pub knowledge_fingerprint: String,
}

pub use inference::derive;
pub use inference::verify_derivation;
pub use rewrite::normalize;
pub use rewrite::verify_rewrite;
