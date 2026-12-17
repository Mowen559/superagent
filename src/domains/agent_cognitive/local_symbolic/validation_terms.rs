use super::schema::*;
use super::validation::KnowledgeIndex;
use super::validation_graph::valid_id;
use std::collections::HashMap;
pub(super) fn atom_sorts(
    atom: &RuleAtom,
    index: &KnowledgeIndex<'_>,
    variables: &mut HashMap<String, String>,
) -> Result<Vec<String>, &'static str> {
    let concept = index
        .concepts
        .get(atom.predicate_id.as_str())
        .ok_or("knowledge_predicate_missing")?;
    let ConceptKind::Predicate { argument_sorts } = &concept.kind else {
        return Err("knowledge_concept_not_predicate");
    };
    if argument_sorts.len() != atom.arguments.len() {
        return Err("knowledge_predicate_arity_mismatch");
    }
    for (term, expected) in atom.arguments.iter().zip(argument_sorts) {
        let actual = term_sort(term, index, variables)?;
        if !is_subsort(&actual, expected, index) {
            return Err("knowledge_predicate_type_mismatch");
        }
    }
    Ok(argument_sorts.clone())
}

pub(super) fn term_sort(
    term: &SemanticTerm,
    index: &KnowledgeIndex<'_>,
    variables: &mut HashMap<String, String>,
) -> Result<String, &'static str> {
    term_sort_at_depth(term, index, variables, 0)
}

fn term_sort_at_depth(
    term: &SemanticTerm,
    index: &KnowledgeIndex<'_>,
    variables: &mut HashMap<String, String>,
    depth: usize,
) -> Result<String, &'static str> {
    if depth > MAX_SEMANTIC_DEPTH {
        return Err("knowledge_semantic_depth_limit");
    }
    match term {
        SemanticTerm::Variable { name, sort_id } => {
            require_sort(sort_id, index)?;
            bind_variable(name, sort_id, variables)?;
            Ok(sort_id.clone())
        }
        SemanticTerm::Integer { sort_id, .. } | SemanticTerm::Text { sort_id, .. } => {
            require_sort(sort_id, index)?;
            Ok(sort_id.clone())
        }
        SemanticTerm::Apply {
            concept_id,
            arguments,
        } => {
            let concept = index
                .concepts
                .get(concept_id.as_str())
                .ok_or("knowledge_term_concept_missing")?;
            let (expected, result) = match &concept.kind {
                ConceptKind::Primitive { result_sort } if arguments.is_empty() => {
                    (Vec::new(), result_sort)
                }
                ConceptKind::Constructor {
                    argument_sorts,
                    result_sort,
                } => (argument_sorts.clone(), result_sort),
                _ => return Err("knowledge_term_concept_kind_invalid"),
            };
            if expected.len() != arguments.len() {
                return Err("knowledge_constructor_arity_mismatch");
            }
            for (argument, expected_sort) in arguments.iter().zip(expected) {
                let actual_sort = term_sort_at_depth(argument, index, variables, depth + 1)?;
                if !is_subsort(&actual_sort, &expected_sort, index) {
                    return Err("knowledge_constructor_type_mismatch");
                }
            }
            Ok(result.clone())
        }
    }
}

pub(super) fn concept_result_sort<'a>(concept: &'a ConceptDefinition) -> Option<&'a str> {
    match &concept.kind {
        ConceptKind::Primitive { result_sort } | ConceptKind::Constructor { result_sort, .. } => {
            Some(result_sort)
        }
        ConceptKind::Predicate { .. } => None,
    }
}

pub(super) fn require_sort(sort: &str, index: &KnowledgeIndex<'_>) -> Result<(), &'static str> {
    if index.sorts.contains_key(sort) {
        Ok(())
    } else {
        Err("knowledge_sort_missing")
    }
}

pub(super) fn is_subsort(actual: &str, expected: &str, index: &KnowledgeIndex<'_>) -> bool {
    if actual == expected {
        return true;
    }
    index.sorts.get(actual).is_some_and(|sort| {
        sort.parent_sorts
            .iter()
            .any(|p| is_subsort(p, expected, index))
    })
}

pub(super) fn bind_variable(
    name: &str,
    sort: &str,
    variables: &mut HashMap<String, String>,
) -> Result<(), &'static str> {
    if !valid_id(name) {
        return Err("knowledge_variable_invalid");
    }
    if let Some(existing) = variables.get(name) {
        if existing != sort {
            return Err("knowledge_variable_type_conflict");
        }
    } else {
        variables.insert(name.to_string(), sort.to_string());
    }
    Ok(())
}
