use super::super::ConceptKind;
use super::{KnowledgeRegistry, RuleAtom, SemanticTerm};
use std::collections::{BTreeMap, HashSet};

pub(super) fn sort_of(
    registry: &KnowledgeRegistry,
    term: &SemanticTerm,
) -> Result<String, &'static str> {
    match term {
        SemanticTerm::Variable { sort_id, .. }
        | SemanticTerm::Integer { sort_id, .. }
        | SemanticTerm::Text { sort_id, .. } => registry
            .sort(sort_id)
            .map(|_| sort_id.clone())
            .ok_or("knowledge_sort_missing"),
        SemanticTerm::Apply {
            concept_id,
            arguments,
        } => {
            let concept = registry
                .concept(concept_id)
                .ok_or("knowledge_term_concept_missing")?;
            match &concept.kind {
                ConceptKind::Primitive { result_sort } if arguments.is_empty() => {
                    Ok(result_sort.clone())
                }
                ConceptKind::Constructor {
                    argument_sorts,
                    result_sort,
                } if argument_sorts.len() == arguments.len() => {
                    for (argument, expected) in arguments.iter().zip(argument_sorts) {
                        let actual = sort_of(registry, argument)?;
                        if !is_subsort(registry, &actual, expected) {
                            return Err("knowledge_constructor_type_mismatch");
                        }
                    }
                    Ok(result_sort.clone())
                }
                _ => Err("knowledge_term_concept_kind_invalid"),
            }
        }
    }
}

pub(super) fn is_subsort(registry: &KnowledgeRegistry, actual: &str, expected: &str) -> bool {
    if actual == expected {
        return true;
    }
    let mut pending = vec![actual];
    let mut visited = HashSet::new();
    while let Some(current) = pending.pop() {
        if !visited.insert(current) {
            continue;
        }
        if let Some(sort) = registry.sort(current) {
            for parent in &sort.parent_sorts {
                if parent == expected {
                    return true;
                }
                pending.push(parent);
            }
        }
    }
    false
}

pub(super) fn validate_ground_atom(
    registry: &KnowledgeRegistry,
    atom: &RuleAtom,
) -> Result<(), &'static str> {
    let concept = registry
        .concept(&atom.predicate_id)
        .ok_or("knowledge_predicate_missing")?;
    let ConceptKind::Predicate { argument_sorts } = &concept.kind else {
        return Err("knowledge_concept_not_predicate");
    };
    if argument_sorts.len() != atom.arguments.len() {
        return Err("knowledge_predicate_arity_mismatch");
    }
    for (term, expected) in atom.arguments.iter().zip(argument_sorts) {
        if contains_variable(term) {
            return Err("knowledge_fact_not_ground");
        }
        let actual = sort_of(registry, term)?;
        if !is_subsort(registry, &actual, expected) {
            return Err("knowledge_predicate_type_mismatch");
        }
    }
    Ok(())
}

pub(super) fn unify_atom(
    registry: &KnowledgeRegistry,
    pattern: &RuleAtom,
    value: &RuleAtom,
    bindings: &mut BTreeMap<String, SemanticTerm>,
) -> bool {
    pattern.predicate_id == value.predicate_id
        && pattern.arguments.len() == value.arguments.len()
        && pattern
            .arguments
            .iter()
            .zip(&value.arguments)
            .all(|(pattern, value)| unify_term(registry, pattern, value, bindings))
}

pub(super) fn unify_term(
    registry: &KnowledgeRegistry,
    pattern: &SemanticTerm,
    value: &SemanticTerm,
    bindings: &mut BTreeMap<String, SemanticTerm>,
) -> bool {
    if let SemanticTerm::Variable { name, sort_id } = pattern {
        let Ok(value_sort) = sort_of(registry, value) else {
            return false;
        };
        if !is_subsort(registry, &value_sort, sort_id) {
            return false;
        }
        return match bindings.get(name) {
            Some(existing) => existing == value,
            None => {
                bindings.insert(name.clone(), value.clone());
                true
            }
        };
    }
    match (pattern, value) {
        (
            SemanticTerm::Apply {
                concept_id: left_id,
                arguments: left_args,
            },
            SemanticTerm::Apply {
                concept_id: right_id,
                arguments: right_args,
            },
        ) => {
            left_id == right_id
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| unify_term(registry, left, right, bindings))
        }
        (
            SemanticTerm::Integer {
                value: a,
                sort_id: sa,
            },
            SemanticTerm::Integer {
                value: b,
                sort_id: sb,
            },
        ) => a == b && sa == sb,
        (
            SemanticTerm::Text {
                value: a,
                sort_id: sa,
            },
            SemanticTerm::Text {
                value: b,
                sort_id: sb,
            },
        ) => a == b && sa == sb,
        (SemanticTerm::Variable { .. }, _) => false,
        _ => false,
    }
}

pub(super) fn substitute_term(
    term: &SemanticTerm,
    bindings: &BTreeMap<String, SemanticTerm>,
) -> Result<SemanticTerm, &'static str> {
    match term {
        SemanticTerm::Variable { name, .. } => bindings
            .get(name)
            .cloned()
            .ok_or("knowledge_rule_variable_unbound"),
        SemanticTerm::Apply {
            concept_id,
            arguments,
        } => Ok(SemanticTerm::Apply {
            concept_id: concept_id.clone(),
            arguments: arguments
                .iter()
                .map(|argument| substitute_term(argument, bindings))
                .collect::<Result<_, _>>()?,
        }),
        _ => Ok(term.clone()),
    }
}

pub(super) fn substitute_atom(
    atom: &RuleAtom,
    bindings: &BTreeMap<String, SemanticTerm>,
) -> Result<RuleAtom, &'static str> {
    Ok(RuleAtom {
        predicate_id: atom.predicate_id.clone(),
        arguments: atom
            .arguments
            .iter()
            .map(|term| substitute_term(term, bindings))
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn contains_variable(term: &SemanticTerm) -> bool {
    match term {
        SemanticTerm::Variable { .. } => true,
        SemanticTerm::Apply { arguments, .. } => arguments.iter().any(contains_variable),
        SemanticTerm::Integer { .. } | SemanticTerm::Text { .. } => false,
    }
}
