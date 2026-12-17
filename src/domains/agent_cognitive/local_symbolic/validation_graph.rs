use super::schema::*;
use super::validation::KnowledgeIndex;
use std::collections::HashSet;
pub(super) fn validate_sorts(index: &KnowledgeIndex<'_>) -> Result<(), &'static str> {
    for sort in index.sorts.values() {
        let mut parents = HashSet::new();
        for parent in &sort.parent_sorts {
            if !index.sorts.contains_key(parent.as_str()) || !parents.insert(parent) {
                return Err("knowledge_sort_parent_invalid");
            }
        }
    }
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for id in index.sorts.keys() {
        visit_sort(id, index, &mut visiting, &mut visited, 0)?;
    }
    Ok(())
}

fn visit_sort<'a>(
    id: &'a str,
    index: &KnowledgeIndex<'a>,
    visiting: &mut HashSet<&'a str>,
    visited: &mut HashSet<&'a str>,
    depth: usize,
) -> Result<(), &'static str> {
    if depth > MAX_SEMANTIC_DEPTH {
        return Err("knowledge_semantic_depth_limit");
    }
    if visited.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id) {
        return Err("knowledge_sort_cycle");
    }
    if let Some(sort) = index.sorts.get(id) {
        for parent in &sort.parent_sorts {
            visit_sort(parent, index, visiting, visited, depth + 1)?;
        }
    }
    visiting.remove(id);
    visited.insert(id);
    Ok(())
}

pub(super) fn validate_lexeme_cycles(index: &KnowledgeIndex<'_>) -> Result<(), &'static str> {
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for id in index.lexemes.keys() {
        visit_lexeme(id, index, &mut visiting, &mut visited, 0)?;
    }
    Ok(())
}

fn visit_lexeme<'a>(
    id: &'a str,
    index: &KnowledgeIndex<'a>,
    visiting: &mut HashSet<&'a str>,
    visited: &mut HashSet<&'a str>,
    depth: usize,
) -> Result<(), &'static str> {
    if depth > MAX_SEMANTIC_DEPTH {
        return Err("knowledge_semantic_depth_limit");
    }
    if visited.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id) {
        return Err("knowledge_lexeme_cycle");
    }
    if let Some(lexeme) = index.lexemes.get(id) {
        for component in &lexeme.component_senses {
            visit_lexeme(component, index, visiting, visited, depth + 1)?;
        }
    }
    visiting.remove(id);
    visited.insert(id);
    Ok(())
}

pub(super) fn validate_definition_cycles(index: &KnowledgeIndex<'_>) -> Result<(), &'static str> {
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for id in index.concepts.keys() {
        visit_definition(id, index, &mut visiting, &mut visited, 0)?;
    }
    Ok(())
}

fn visit_definition<'a>(
    id: &'a str,
    index: &KnowledgeIndex<'a>,
    visiting: &mut HashSet<&'a str>,
    visited: &mut HashSet<&'a str>,
    depth: usize,
) -> Result<(), &'static str> {
    if depth > MAX_SEMANTIC_DEPTH {
        return Err("knowledge_semantic_depth_limit");
    }
    if visited.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id) {
        return Err("knowledge_definition_cycle");
    }
    if let Some(term) = index.concepts.get(id).and_then(|c| c.definition.as_ref()) {
        let mut refs = HashSet::new();
        collect_concepts(term, &mut refs);
        for child in refs {
            visit_definition(child, index, visiting, visited, depth + 1)?;
        }
    }
    visiting.remove(id);
    visited.insert(id);
    Ok(())
}

fn collect_concepts<'a>(term: &'a SemanticTerm, output: &mut HashSet<&'a str>) {
    if let SemanticTerm::Apply {
        concept_id,
        arguments,
    } = term
    {
        output.insert(concept_id);
        for argument in arguments {
            collect_concepts(argument, output);
        }
    }
}

pub(super) fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        && value.as_bytes()[0].is_ascii_alphabetic()
}

pub(super) fn optional_fingerprint(value: Option<&str>) -> bool {
    value.is_none_or(valid_fingerprint)
}

pub(super) fn valid_fingerprint(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}
