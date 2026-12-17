use super::reasoning_terms::{contains_variable, sort_of, substitute_term, unify_term};
use super::{
    KnowledgeRegistry, ReasoningBudget, ReasoningError, RewriteProof, RewriteStep, SemanticTerm,
};
use std::collections::BTreeMap;

struct Redex {
    rule_id: String,
    path: Vec<usize>,
    bindings: BTreeMap<String, SemanticTerm>,
    before: SemanticTerm,
    replacement: SemanticTerm,
}

pub fn normalize(
    registry: &KnowledgeRegistry,
    input: &SemanticTerm,
    budget: ReasoningBudget,
) -> Result<RewriteProof, ReasoningError> {
    sort_of(registry, input).map_err(|error| ReasoningError::InvalidInput(error.into()))?;
    if contains_variable(input) {
        return Err(ReasoningError::InvalidInput(
            "rewrite_input_not_ground".into(),
        ));
    }
    let mut current = input.clone();
    let mut steps = Vec::new();
    loop {
        let Some(redex) = find_redex(registry, &current, &mut Vec::new()) else {
            break;
        };
        if steps.len() >= budget.rewrite_steps {
            return Err(ReasoningError::BudgetExceeded);
        }
        let after = replace_at_path(&current, &redex.path, redex.replacement.clone())
            .ok_or(ReasoningError::ProofInvalid)?;
        sort_of(registry, &after).map_err(|_| ReasoningError::ProofInvalid)?;
        steps.push(RewriteStep {
            rule_id: redex.rule_id,
            path: redex.path,
            bindings: redex.bindings,
            before: current,
            after: after.clone(),
        });
        current = after;
    }
    Ok(RewriteProof {
        initial: input.clone(),
        normal_form: current,
        steps,
        knowledge_fingerprint: registry.fingerprint().to_string(),
    })
}

fn find_redex(
    registry: &KnowledgeRegistry,
    term: &SemanticTerm,
    path: &mut Vec<usize>,
) -> Option<Redex> {
    for rule in registry.rewrite_rules() {
        let mut bindings = BTreeMap::new();
        if unify_term(registry, &rule.left, term, &mut bindings) {
            if let Ok(replacement) = substitute_term(&rule.right, &bindings) {
                return Some(Redex {
                    rule_id: rule.rule_id.clone(),
                    path: path.clone(),
                    bindings,
                    before: term.clone(),
                    replacement,
                });
            }
        }
    }
    let SemanticTerm::Apply { arguments, .. } = term else {
        return None;
    };
    for (index, argument) in arguments.iter().enumerate() {
        path.push(index);
        let found = find_redex(registry, argument, path);
        path.pop();
        if found.is_some() {
            return found;
        }
    }
    None
}

pub fn verify_rewrite(
    registry: &KnowledgeRegistry,
    proof: &RewriteProof,
) -> Result<(), ReasoningError> {
    if proof.knowledge_fingerprint != registry.fingerprint()
        || contains_variable(&proof.initial)
        || sort_of(registry, &proof.initial).is_err()
    {
        return Err(ReasoningError::ProofInvalid);
    }
    let mut current = proof.initial.clone();
    for step in &proof.steps {
        if step.before != current {
            return Err(ReasoningError::ProofInvalid);
        }
        let subtree = term_at_path(&current, &step.path).ok_or(ReasoningError::ProofInvalid)?;
        let rule = registry
            .rewrite_rules()
            .find(|rule| rule.rule_id == step.rule_id)
            .ok_or(ReasoningError::ProofInvalid)?;
        let mut bindings = BTreeMap::new();
        if !unify_term(registry, &rule.left, subtree, &mut bindings) || bindings != step.bindings {
            return Err(ReasoningError::ProofInvalid);
        }
        let replacement =
            substitute_term(&rule.right, &bindings).map_err(|_| ReasoningError::ProofInvalid)?;
        let after = replace_at_path(&current, &step.path, replacement)
            .ok_or(ReasoningError::ProofInvalid)?;
        if after != step.after || sort_of(registry, &after).is_err() {
            return Err(ReasoningError::ProofInvalid);
        }
        current = after;
    }
    if current != proof.normal_form || find_redex(registry, &current, &mut Vec::new()).is_some() {
        return Err(ReasoningError::ProofInvalid);
    }
    Ok(())
}

fn term_at_path<'a>(term: &'a SemanticTerm, path: &[usize]) -> Option<&'a SemanticTerm> {
    let mut current = term;
    for index in path {
        let SemanticTerm::Apply { arguments, .. } = current else {
            return None;
        };
        current = arguments.get(*index)?;
    }
    Some(current)
}

fn replace_at_path(
    term: &SemanticTerm,
    path: &[usize],
    replacement: SemanticTerm,
) -> Option<SemanticTerm> {
    if path.is_empty() {
        return Some(replacement);
    }
    let SemanticTerm::Apply {
        concept_id,
        arguments,
    } = term
    else {
        return None;
    };
    let target = *path.first()?;
    let mut next_arguments = arguments.clone();
    next_arguments[target] = replace_at_path(&arguments[target], &path[1..], replacement)?;
    Some(SemanticTerm::Apply {
        concept_id: concept_id.clone(),
        arguments: next_arguments,
    })
}
