use super::reasoning_terms::{substitute_atom, unify_atom, validate_ground_atom};
use super::{
    DerivationProof, InferenceStep, KnowledgeRegistry, ReasoningBudget, ReasoningError, RuleAtom,
};
use std::collections::BTreeMap;

struct PremiseMatch {
    bindings: BTreeMap<String, super::SemanticTerm>,
    premises: Vec<RuleAtom>,
}

pub fn derive(
    registry: &KnowledgeRegistry,
    initial_facts: &[RuleAtom],
    goal: &RuleAtom,
    budget: ReasoningBudget,
) -> Result<Option<DerivationProof>, ReasoningError> {
    if initial_facts.len() > budget.inference_facts {
        return Err(ReasoningError::BudgetExceeded);
    }
    validate_ground_atom(registry, goal)
        .map_err(|error| ReasoningError::InvalidInput(error.into()))?;
    for fact in initial_facts {
        validate_ground_atom(registry, fact)
            .map_err(|error| ReasoningError::InvalidInput(error.into()))?;
    }
    let mut facts = initial_facts.to_vec();
    facts.dedup();
    if facts.contains(goal) {
        return Ok(Some(proof(registry, initial_facts, goal, vec![])));
    }
    let rules: Vec<_> = registry.inference_rules().cloned().collect();
    let mut steps = Vec::new();
    let mut branches = 0;
    loop {
        let fact_count = facts.len();
        for rule in &rules {
            let mut matches = Vec::new();
            match_premises(
                registry,
                &rule.premises,
                &facts,
                0,
                BTreeMap::new(),
                Vec::new(),
                &mut matches,
                &mut branches,
                budget.inference_branches,
            )?;
            for matched in matches {
                let conclusion = substitute_atom(&rule.conclusion, &matched.bindings)
                    .map_err(|error| ReasoningError::InvalidInput(error.into()))?;
                if facts.contains(&conclusion) {
                    continue;
                }
                if facts.len() >= budget.inference_facts || steps.len() >= budget.inference_steps {
                    return Err(ReasoningError::BudgetExceeded);
                }
                validate_ground_atom(registry, &conclusion)
                    .map_err(|error| ReasoningError::InvalidInput(error.into()))?;
                facts.push(conclusion.clone());
                steps.push(InferenceStep {
                    rule_id: rule.rule_id.clone(),
                    bindings: matched.bindings,
                    premises: matched.premises,
                    conclusion: conclusion.clone(),
                });
                if &conclusion == goal {
                    let proof = proof(registry, initial_facts, goal, steps);
                    verify_derivation(registry, &proof)?;
                    return Ok(Some(proof));
                }
            }
        }
        if facts.len() == fact_count {
            return Ok(None);
        }
    }
}

fn match_premises(
    registry: &KnowledgeRegistry,
    patterns: &[RuleAtom],
    facts: &[RuleAtom],
    index: usize,
    bindings: BTreeMap<String, super::SemanticTerm>,
    used: Vec<RuleAtom>,
    output: &mut Vec<PremiseMatch>,
    branches: &mut usize,
    branch_limit: usize,
) -> Result<(), ReasoningError> {
    if index == patterns.len() {
        output.push(PremiseMatch {
            bindings,
            premises: used,
        });
        return Ok(());
    }
    for fact in facts {
        *branches += 1;
        if *branches > branch_limit {
            return Err(ReasoningError::BudgetExceeded);
        }
        let mut next = bindings.clone();
        if unify_atom(registry, &patterns[index], fact, &mut next) {
            let mut next_used = used.clone();
            next_used.push(fact.clone());
            match_premises(
                registry,
                patterns,
                facts,
                index + 1,
                next,
                next_used,
                output,
                branches,
                branch_limit,
            )?;
        }
    }
    Ok(())
}

fn proof(
    registry: &KnowledgeRegistry,
    initial_facts: &[RuleAtom],
    goal: &RuleAtom,
    steps: Vec<InferenceStep>,
) -> DerivationProof {
    DerivationProof {
        initial_facts: initial_facts.to_vec(),
        goal: goal.clone(),
        steps,
        knowledge_fingerprint: registry.fingerprint().to_string(),
    }
}

pub fn verify_derivation(
    registry: &KnowledgeRegistry,
    proof: &DerivationProof,
) -> Result<(), ReasoningError> {
    if proof.knowledge_fingerprint != registry.fingerprint() {
        return Err(ReasoningError::ProofInvalid);
    }
    validate_ground_atom(registry, &proof.goal).map_err(|_| ReasoningError::ProofInvalid)?;
    let mut facts = proof.initial_facts.clone();
    for fact in &facts {
        validate_ground_atom(registry, fact).map_err(|_| ReasoningError::ProofInvalid)?;
    }
    let rules: Vec<_> = registry.inference_rules().cloned().collect();
    for step in &proof.steps {
        let rule = rules
            .iter()
            .find(|rule| rule.rule_id == step.rule_id)
            .ok_or(ReasoningError::ProofInvalid)?;
        if rule.premises.len() != step.premises.len()
            || step.premises.iter().any(|fact| !facts.contains(fact))
        {
            return Err(ReasoningError::ProofInvalid);
        }
        let mut bindings = BTreeMap::new();
        for (pattern, fact) in rule.premises.iter().zip(&step.premises) {
            if !unify_atom(registry, pattern, fact, &mut bindings) {
                return Err(ReasoningError::ProofInvalid);
            }
        }
        if bindings != step.bindings
            || substitute_atom(&rule.conclusion, &bindings).ok().as_ref() != Some(&step.conclusion)
            || facts.contains(&step.conclusion)
        {
            return Err(ReasoningError::ProofInvalid);
        }
        validate_ground_atom(registry, &step.conclusion)
            .map_err(|_| ReasoningError::ProofInvalid)?;
        facts.push(step.conclusion.clone());
    }
    if facts.contains(&proof.goal) {
        Ok(())
    } else {
        Err(ReasoningError::ProofInvalid)
    }
}
