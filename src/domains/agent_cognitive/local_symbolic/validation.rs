use super::schema::*;
use super::validation_graph::{
    optional_fingerprint, valid_id, validate_definition_cycles, validate_lexeme_cycles,
    validate_sorts,
};
use super::validation_rules::{
    validate_cases, validate_composition_rules, validate_concepts, validate_facts,
    validate_inference_rules, validate_lexemes, validate_package_sources, validate_query_rules,
    validate_rewrite_rules,
};
use crate::shared_kernel::crypto::sha256_hex;
use std::collections::{HashMap, HashSet};

const MAX_PACKAGES: usize = 64;

#[derive(Debug, Clone)]
pub struct ValidatedKnowledge {
    pub packages: Vec<KnowledgePackage>,
    pub fingerprint: String,
}

pub fn validate_json(bytes: &[u8]) -> Result<ValidatedKnowledge, &'static str> {
    if bytes.is_empty() || bytes.len() > MAX_PACKAGE_BYTES {
        return Err("knowledge_package_size_invalid");
    }
    let package: KnowledgePackage =
        serde_json::from_slice(bytes).map_err(|_| "knowledge_package_invalid")?;
    validate_packages(vec![package])
}

pub fn validate_packages(
    mut packages: Vec<KnowledgePackage>,
) -> Result<ValidatedKnowledge, &'static str> {
    if packages.is_empty() || packages.len() > MAX_PACKAGES {
        return Err("knowledge_package_count_invalid");
    }
    packages.sort_by(|a, b| a.package_id.cmp(&b.package_id));
    validate_package_shapes(&packages)?;
    validate_total_items(&packages)?;
    let dependencies = package_fingerprints(&packages)?;
    validate_dependencies(&packages, &dependencies)?;
    packages = topological_order(packages)?;
    let index = build_index(&packages)?;
    validate_symbols(&packages, &index)?;
    validate_definition_cycles(&index)?;
    let bytes = serde_json::to_vec(&packages).map_err(|_| "knowledge_package_invalid")?;
    let fingerprint = sha256_hex(&bytes);
    Ok(ValidatedKnowledge {
        packages,
        fingerprint,
    })
}

fn validate_total_items(packages: &[KnowledgePackage]) -> Result<(), &'static str> {
    let total = packages.iter().fold(0usize, |total, package| {
        total
            .saturating_add(package.dependencies.len())
            .saturating_add(package.sources.len())
            .saturating_add(package.sorts.len())
            .saturating_add(package.concepts.len())
            .saturating_add(package.lexemes.len())
            .saturating_add(package.composition_rules.len())
            .saturating_add(package.inference_rules.len())
            .saturating_add(package.rewrite_rules.len())
            .saturating_add(package.facts.len())
            .saturating_add(package.query_rules.len())
            .saturating_add(package.verification_cases.len())
    });
    if total > MAX_TOTAL_PACKAGE_ITEMS {
        return Err("knowledge_total_item_limit");
    }
    Ok(())
}

fn validate_package_shapes(packages: &[KnowledgePackage]) -> Result<(), &'static str> {
    let mut package_ids = HashSet::new();
    for package in packages {
        if !matches!(
            package.schema_version,
            LEGACY_KNOWLEDGE_SCHEMA_VERSION | KNOWLEDGE_SCHEMA_VERSION
        ) || (package.schema_version == LEGACY_KNOWLEDGE_SCHEMA_VERSION
            && (!package.facts.is_empty() || !package.query_rules.is_empty()))
            || !valid_id(&package.package_id)
            || package.version.trim().is_empty()
            || package.version.len() > 64
            || !package_ids.insert(&package.package_id)
            || !optional_fingerprint(package.parent_fingerprint.as_deref())
        {
            return Err("knowledge_package_metadata_invalid");
        }
        validate_collection_sizes(package)?;
        let bytes = serde_json::to_vec(package).map_err(|_| "knowledge_package_invalid")?;
        if bytes.len() > MAX_PACKAGE_BYTES {
            return Err("knowledge_package_size_invalid");
        }
    }
    Ok(())
}

fn validate_collection_sizes(package: &KnowledgePackage) -> Result<(), &'static str> {
    let lengths = [
        package.dependencies.len(),
        package.sources.len(),
        package.sorts.len(),
        package.concepts.len(),
        package.lexemes.len(),
        package.composition_rules.len(),
        package.inference_rules.len(),
        package.rewrite_rules.len(),
        package.facts.len(),
        package.query_rules.len(),
        package.verification_cases.len(),
    ];
    if lengths.into_iter().any(|n| n > MAX_PACKAGE_ITEMS) {
        return Err("knowledge_package_item_limit");
    }
    if package.dependencies.len() > MAX_PACKAGES {
        return Err("knowledge_dependency_limit");
    }
    Ok(())
}

fn package_fingerprints(
    packages: &[KnowledgePackage],
) -> Result<HashMap<String, String>, &'static str> {
    packages
        .iter()
        .map(|package| {
            let bytes = serde_json::to_vec(package).map_err(|_| "knowledge_package_invalid")?;
            Ok((package.package_id.clone(), sha256_hex(&bytes)))
        })
        .collect()
}

fn topological_order(
    mut pending: Vec<KnowledgePackage>,
) -> Result<Vec<KnowledgePackage>, &'static str> {
    pending.sort_by(|a, b| a.package_id.cmp(&b.package_id));
    let mut ordered = Vec::with_capacity(pending.len());
    let mut loaded = HashSet::new();
    while !pending.is_empty() {
        let Some(position) = pending.iter().position(|package| {
            package
                .dependencies
                .iter()
                .all(|dependency| loaded.contains(&dependency.package_id))
        }) else {
            return Err("knowledge_dependency_cycle");
        };
        let package = pending.remove(position);
        loaded.insert(package.package_id.clone());
        ordered.push(package);
    }
    Ok(ordered)
}
fn validate_dependencies(
    packages: &[KnowledgePackage],
    fingerprints: &HashMap<String, String>,
) -> Result<(), &'static str> {
    let by_id: HashMap<_, _> = packages
        .iter()
        .map(|p| (p.package_id.as_str(), p))
        .collect();
    for package in packages {
        let mut seen = HashSet::new();
        for dependency in &package.dependencies {
            let Some(actual) = fingerprints.get(&dependency.package_id) else {
                return Err("knowledge_dependency_missing");
            };
            if actual != &dependency.fingerprint || !seen.insert(&dependency.package_id) {
                return Err("knowledge_dependency_fingerprint_invalid");
            }
        }
        let mut visiting = HashSet::new();
        let mut visited = HashSet::new();
        visit_package(&package.package_id, &by_id, &mut visiting, &mut visited)?;
    }
    Ok(())
}

fn visit_package<'a>(
    id: &'a str,
    packages: &HashMap<&'a str, &'a KnowledgePackage>,
    visiting: &mut HashSet<&'a str>,
    visited: &mut HashSet<&'a str>,
) -> Result<(), &'static str> {
    if visited.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id) {
        return Err("knowledge_dependency_cycle");
    }
    let package = packages.get(id).ok_or("knowledge_dependency_missing")?;
    for dependency in &package.dependencies {
        visit_package(&dependency.package_id, packages, visiting, visited)?;
    }
    visiting.remove(id);
    visited.insert(id);
    Ok(())
}

#[derive(Default)]
pub(super) struct KnowledgeIndex<'a> {
    pub(super) sorts: HashMap<&'a str, &'a SemanticSort>,
    pub(super) concepts: HashMap<&'a str, &'a ConceptDefinition>,
    pub(super) lexemes: HashMap<&'a str, &'a LexemeSense>,
    pub(super) sources: HashMap<(&'a str, &'a str), ()>,
}

fn build_index(packages: &[KnowledgePackage]) -> Result<KnowledgeIndex<'_>, &'static str> {
    let mut index = KnowledgeIndex::default();
    let mut fact_ids = HashSet::new();
    for package in packages {
        for source in &package.sources {
            if !valid_id(&source.source_id)
                || source.description.trim().is_empty()
                || !index
                    .sources
                    .insert((&package.package_id, &source.source_id), ())
                    .is_none()
            {
                return Err("knowledge_source_invalid");
            }
        }
        for sort in &package.sorts {
            if !valid_id(&sort.sort_id) || index.sorts.insert(&sort.sort_id, sort).is_some() {
                return Err("knowledge_sort_duplicate_or_invalid");
            }
        }
        for concept in &package.concepts {
            if !valid_id(&concept.concept_id)
                || index
                    .concepts
                    .insert(&concept.concept_id, concept)
                    .is_some()
            {
                return Err("knowledge_concept_duplicate_or_invalid");
            }
        }
        for lexeme in &package.lexemes {
            if !valid_id(&lexeme.sense_id)
                || lexeme.surface.trim().is_empty()
                || lexeme.surface.len() > MAX_SURFACE_BYTES
                || index.lexemes.insert(&lexeme.sense_id, lexeme).is_some()
            {
                return Err("knowledge_lexeme_duplicate_or_invalid");
            }
        }
        for fact in &package.facts {
            if !valid_id(&fact.fact_id) || !fact_ids.insert(fact.fact_id.as_str()) {
                return Err("knowledge_fact_duplicate_or_invalid");
            }
        }
        for rule in &package.query_rules {
            if !valid_id(&rule.rule_id) {
                return Err("knowledge_query_rule_invalid");
            }
        }
    }
    Ok(index)
}

fn validate_symbols(
    packages: &[KnowledgePackage],
    index: &KnowledgeIndex<'_>,
) -> Result<(), &'static str> {
    validate_sorts(index)?;
    for package in packages {
        validate_package_sources(package, index)?;
        validate_concepts(package, index)?;
        validate_lexemes(package, index)?;
        validate_composition_rules(package, index)?;
        validate_inference_rules(package, index)?;
        validate_facts(package, index)?;
        validate_query_rules(package, index)?;
        validate_rewrite_rules(package, index)?;
        validate_cases(package)?;
    }
    Ok(())
}
