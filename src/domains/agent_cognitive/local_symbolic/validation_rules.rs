use super::schema::*;
use super::validation::KnowledgeIndex;
use super::validation_graph::{valid_id, validate_lexeme_cycles};
use super::validation_terms::{
    atom_sorts, bind_variable, concept_result_sort, is_subsort, require_sort, term_sort,
};
use std::collections::{HashMap, HashSet};
const MAX_CASE_INPUT_BYTES: usize = 1024;
pub(super) fn validate_package_sources(
    package: &KnowledgePackage,
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    for id in package_source_ids(package) {
        if !index
            .sources
            .contains_key(&(package.package_id.as_str(), id))
        {
            return Err("knowledge_source_missing");
        }
    }
    Ok(())
}

fn package_source_ids(package: &KnowledgePackage) -> Vec<&str> {
    let mut ids = Vec::new();
    ids.extend(package.concepts.iter().map(|x| x.source_id.as_str()));
    ids.extend(package.lexemes.iter().map(|x| x.source_id.as_str()));
    ids.extend(
        package
            .composition_rules
            .iter()
            .map(|x| x.source_id.as_str()),
    );
    ids.extend(package.inference_rules.iter().map(|x| x.source_id.as_str()));
    ids.extend(package.rewrite_rules.iter().map(|x| x.source_id.as_str()));
    ids.extend(package.facts.iter().map(|x| x.source_id.as_str()));
    ids.extend(package.query_rules.iter().map(|x| x.source_id.as_str()));
    ids
}

pub(super) fn validate_facts(
    package: &KnowledgePackage,
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    for fact in &package.facts {
        if !ground_atom(&fact.atom) {
            return Err("knowledge_fact_not_ground");
        }
        atom_sorts(&fact.atom, index, &mut HashMap::new())?;
    }
    Ok(())
}

fn ground_atom(atom: &RuleAtom) -> bool {
    fn ground(term: &SemanticTerm) -> bool {
        match term {
            SemanticTerm::Variable { .. } => false,
            SemanticTerm::Apply { arguments, .. } => arguments.iter().all(ground),
            SemanticTerm::Integer { .. } | SemanticTerm::Text { .. } => true,
        }
    }
    atom.arguments.iter().all(ground)
}

pub(super) fn validate_query_rules(
    package: &KnowledgePackage,
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    for rule in &package.query_rules {
        if !valid_id(&rule.rule_id)
            || rule.pattern.is_empty()
            || rule.pattern.len() > MAX_RULE_PARTS
            || rule
                .pattern
                .iter()
                .filter(|part| matches!(part, CompositionPart::Capture { .. }))
                .count()
                > 1
        {
            return Err("knowledge_query_rule_invalid");
        }
        let mut variables = HashMap::new();
        for part in &rule.pattern {
            match part {
                CompositionPart::Sense { sense_id } => {
                    if !index.lexemes.contains_key(sense_id.as_str()) {
                        return Err("knowledge_composition_sense_missing");
                    }
                }
                CompositionPart::Capture { name, sort_id } => {
                    require_sort(sort_id, index)?;
                    bind_variable(name, sort_id, &mut variables)?;
                }
            }
        }
        let bound: HashSet<_> = variables.keys().cloned().collect();
        atom_sorts(&rule.goal, index, &mut variables)?;
        if variables.keys().any(|name| !bound.contains(name)) {
            return Err("knowledge_rule_variable_unbound");
        }
        if let Some(opposite) = &rule.opposite_goal {
            atom_sorts(opposite, index, &mut variables)?;
            if variables.keys().any(|name| !bound.contains(name)) {
                return Err("knowledge_rule_variable_unbound");
            }
        }
    }
    Ok(())
}

pub(super) fn validate_concepts(
    package: &KnowledgePackage,
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    for concept in &package.concepts {
        let result_sort = match &concept.kind {
            ConceptKind::Primitive { result_sort }
            | ConceptKind::Constructor { result_sort, .. } => Some(result_sort),
            ConceptKind::Predicate { .. } => None,
        };
        if let Some(sort) = result_sort {
            require_sort(sort, index)?;
        }
        if let ConceptKind::Constructor { argument_sorts, .. }
        | ConceptKind::Predicate { argument_sorts } = &concept.kind
        {
            if argument_sorts.len() > MAX_RULE_PARTS {
                return Err("knowledge_concept_arity_limit");
            }
            for sort in argument_sorts {
                require_sort(sort, index)?;
            }
        }
        if let Some(definition) = &concept.definition {
            let mut variables = HashMap::new();
            let found = term_sort(definition, index, &mut variables)?;
            let expected = concept_result_sort(concept).ok_or("predicate_definition_invalid")?;
            if !is_subsort(&found, expected, index) {
                return Err("knowledge_definition_type_mismatch");
            }
        }
    }
    Ok(())
}

pub(super) fn validate_lexemes(
    package: &KnowledgePackage,
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    for lexeme in &package.lexemes {
        if !index.concepts.contains_key(lexeme.concept_id.as_str())
            || lexeme.context_tags.iter().any(|tag| tag.trim().is_empty())
            || lexeme.component_senses.len() > MAX_COMPONENTS
        {
            return Err("knowledge_lexeme_invalid");
        }
        for component in &lexeme.component_senses {
            if !index.lexemes.contains_key(component.as_str()) || component == &lexeme.sense_id {
                return Err("knowledge_lexeme_component_invalid");
            }
        }
    }
    validate_lexeme_cycles(index)
}

pub(super) fn validate_composition_rules(
    package: &KnowledgePackage,
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    for rule in &package.composition_rules {
        if !valid_id(&rule.rule_id)
            || rule.pattern.is_empty()
            || rule.pattern.len() > MAX_RULE_PARTS
        {
            return Err("knowledge_composition_rule_invalid");
        }
        let mut variables = HashMap::new();
        for part in &rule.pattern {
            match part {
                CompositionPart::Sense { sense_id } => {
                    if !index.lexemes.contains_key(sense_id.as_str()) {
                        return Err("knowledge_composition_sense_missing");
                    }
                }
                CompositionPart::Capture { name, sort_id } => {
                    require_sort(sort_id, index)?;
                    bind_variable(name, sort_id, &mut variables)?;
                }
            }
        }
        term_sort(&rule.output, index, &mut variables)?;
    }
    Ok(())
}

pub(super) fn validate_inference_rules(
    package: &KnowledgePackage,
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    for rule in &package.inference_rules {
        if !valid_id(&rule.rule_id)
            || rule.premises.is_empty()
            || rule.premises.len() > MAX_RULE_PREMISES
        {
            return Err("knowledge_inference_rule_invalid");
        }
        let mut variables = HashMap::new();
        for premise in &rule.premises {
            atom_sorts(premise, index, &mut variables)?;
        }
        let bound: HashSet<_> = variables.keys().cloned().collect();
        atom_sorts(&rule.conclusion, index, &mut variables)?;
        if variables.keys().any(|name| !bound.contains(name)) {
            return Err("knowledge_rule_variable_unbound");
        }
    }
    Ok(())
}

pub(super) fn validate_rewrite_rules(
    package: &KnowledgePackage,
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    for rule in &package.rewrite_rules {
        if !valid_id(&rule.rule_id) {
            return Err("knowledge_rewrite_rule_invalid");
        }
        let mut left_vars = HashMap::new();
        let left_sort = term_sort(&rule.left, index, &mut left_vars)?;
        let mut right_vars = HashMap::new();
        let right_sort = term_sort(&rule.right, index, &mut right_vars)?;
        if left_sort != right_sort || right_vars.keys().any(|name| !left_vars.contains_key(name)) {
            return Err("knowledge_rewrite_type_mismatch");
        }
    }
    Ok(())
}

pub(super) fn validate_cases(package: &KnowledgePackage) -> Result<(), &'static str> {
    let mut ids = HashSet::new();
    for case in &package.verification_cases {
        if !valid_id(&case.case_id)
            || case.input.len() > MAX_CASE_INPUT_BYTES
            || !ids.insert(&case.case_id)
        {
            return Err("knowledge_verification_case_invalid");
        }
    }
    Ok(())
}
