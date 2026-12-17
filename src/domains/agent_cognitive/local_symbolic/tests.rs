use super::*;

fn package() -> KnowledgePackage {
    KnowledgePackage {
        schema_version: KNOWLEDGE_SCHEMA_VERSION,
        package_id: "test-core".into(),
        version: "1.0.0".into(),
        parent_fingerprint: None,
        dependencies: vec![],
        sources: vec![KnowledgeSource {
            source_id: "dictionary".into(),
            description: "Test semantic source".into(),
            reference: None,
        }],
        sorts: vec![
            SemanticSort {
                sort_id: "entity".into(),
                parent_sorts: vec![],
            },
            SemanticSort {
                sort_id: "text".into(),
                parent_sorts: vec![],
            },
        ],
        concepts: vec![ConceptDefinition {
            concept_id: "entity.thing".into(),
            kind: ConceptKind::Primitive {
                result_sort: "entity".into(),
            },
            definition: None,
            source_id: "dictionary".into(),
        }],
        lexemes: vec![],
        composition_rules: vec![],
        inference_rules: vec![],
        rewrite_rules: vec![],
        verification_cases: vec![],
        facts: vec![],
        query_rules: vec![],
    }
}

fn package_with_fact() -> KnowledgePackage {
    let mut candidate = package();
    candidate.concepts.push(ConceptDefinition {
        concept_id: "relation.connected".into(),
        kind: ConceptKind::Predicate {
            argument_sorts: vec!["entity".into()],
        },
        definition: None,
        source_id: "dictionary".into(),
    });
    candidate.facts.push(KnowledgeFact {
        fact_id: "thing-connected".into(),
        atom: RuleAtom {
            predicate_id: "relation.connected".into(),
            arguments: vec![SemanticTerm::Apply {
                concept_id: "entity.thing".into(),
                arguments: vec![],
            }],
        },
        source_id: "dictionary".into(),
    });
    candidate
}

#[test]
fn valid_package_is_versioned_and_fingerprinted() {
    let validated = validate_packages(vec![package()]).unwrap();
    assert_eq!(validated.packages[0].package_id, "test-core");
    assert_eq!(validated.fingerprint.len(), 64);
}

#[test]
fn facts_are_typed_grounded_sourced_and_exposed_by_registry() {
    let registry = KnowledgeRegistry::load(vec![package_with_fact()]).unwrap();
    let facts: Vec<_> = registry.facts().collect();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].0, "test-core");
    assert_eq!(facts[0].1.fact_id, "thing-connected");
    assert_eq!(facts[0].1.source_id, "dictionary");

    let mut unsourced = package_with_fact();
    unsourced.facts[0].source_id = "missing-source".into();
    assert_eq!(
        validate_packages(vec![unsourced]).unwrap_err(),
        "knowledge_source_missing"
    );

    let mut ungrounded = package_with_fact();
    ungrounded.facts[0].atom.arguments[0] = SemanticTerm::Variable {
        name: "x".into(),
        sort_id: "entity".into(),
    };
    assert_eq!(
        validate_packages(vec![ungrounded]).unwrap_err(),
        "knowledge_fact_not_ground"
    );

    let mut wrong_type = package_with_fact();
    wrong_type.facts[0].atom.arguments[0] = SemanticTerm::Text {
        value: "wrong sort".into(),
        sort_id: "text".into(),
    };
    assert_eq!(
        validate_packages(vec![wrong_type]).unwrap_err(),
        "knowledge_predicate_type_mismatch"
    );

    let mut duplicate_id = package_with_fact();
    duplicate_id.facts.push(duplicate_id.facts[0].clone());
    assert_eq!(
        validate_packages(vec![duplicate_id]).unwrap_err(),
        "knowledge_fact_duplicate_or_invalid"
    );
}

#[test]
fn empty_fact_v1_package_roundtrips_without_changing_its_serialized_fingerprint() {
    let legacy = r#"{"schema_version":1,"package_id":"legacy","version":"1.0.0","parent_fingerprint":null,"dependencies":[],"sources":[],"sorts":[],"concepts":[],"lexemes":[],"composition_rules":[],"inference_rules":[],"rewrite_rules":[],"verification_cases":[]}"#;
    let package: KnowledgePackage = serde_json::from_str(legacy).unwrap();
    assert!(package.facts.is_empty());
    assert_eq!(serde_json::to_vec(&package).unwrap(), legacy.as_bytes());
    assert!(validate_packages(vec![package.clone()]).is_ok());

    let mut invalid_v1 = package;
    invalid_v1.facts = package_with_fact().facts;
    assert_eq!(
        validate_packages(vec![invalid_v1]).unwrap_err(),
        "knowledge_package_metadata_invalid"
    );
}

#[test]
fn json_rejects_unknown_root_fields_and_oversized_frames() {
    let mut value = serde_json::to_value(package()).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .insert("surprise".into(), serde_json::json!(true));
    let bytes = serde_json::to_vec(&value).unwrap();
    assert_eq!(
        validate_json(&bytes).unwrap_err(),
        "knowledge_package_invalid"
    );
    assert_eq!(
        validate_json(&vec![b' '; MAX_PACKAGE_BYTES + 1]).unwrap_err(),
        "knowledge_package_size_invalid"
    );
}

#[test]
fn package_rejects_dangling_sort_references() {
    let mut candidate = package();
    candidate.sorts[0].parent_sorts.push("missing-sort".into());
    assert_eq!(
        validate_packages(vec![candidate]).unwrap_err(),
        "knowledge_sort_parent_invalid"
    );
}

#[test]
fn package_rejects_missing_lexeme_concepts() {
    let mut candidate = package();
    candidate.lexemes.push(LexemeSense {
        sense_id: "one.sense".into(),
        surface: "一".into(),
        level: LexemeLevel::Character,
        concept_id: "missing.concept".into(),
        component_senses: vec![],
        context_tags: vec![],
        source_id: "dictionary".into(),
    });
    assert_eq!(
        validate_packages(vec![candidate]).unwrap_err(),
        "knowledge_lexeme_invalid"
    );
}

#[test]
fn package_rejects_definition_type_mismatches() {
    let mut candidate = package();
    candidate.concepts.push(ConceptDefinition {
        concept_id: "entity.label".into(),
        kind: ConceptKind::Primitive {
            result_sort: "entity".into(),
        },
        definition: Some(SemanticTerm::Text {
            value: "label".into(),
            sort_id: "text".into(),
        }),
        source_id: "dictionary".into(),
    });
    assert_eq!(
        validate_packages(vec![candidate]).unwrap_err(),
        "knowledge_definition_type_mismatch"
    );
}

#[test]
fn package_rejects_composition_capture_type_mismatches() {
    let mut candidate = package();
    candidate.composition_rules.push(CompositionRule {
        rule_id: "bad-capture-sort".into(),
        pattern: vec![CompositionPart::Capture {
            name: "value".into(),
            sort_id: "entity".into(),
        }],
        output: SemanticTerm::Variable {
            name: "value".into(),
            sort_id: "text".into(),
        },
        source_id: "dictionary".into(),
    });
    assert_eq!(
        validate_packages(vec![candidate]).unwrap_err(),
        "knowledge_variable_type_conflict"
    );
}

#[test]
fn package_rejects_cyclic_semantic_definitions() {
    let mut candidate = package();
    for (id, target) in [
        ("entity.left", "entity.right"),
        ("entity.right", "entity.left"),
    ] {
        candidate.concepts.push(ConceptDefinition {
            concept_id: id.into(),
            kind: ConceptKind::Primitive {
                result_sort: "entity".into(),
            },
            definition: Some(SemanticTerm::Apply {
                concept_id: target.into(),
                arguments: vec![],
            }),
            source_id: "dictionary".into(),
        });
    }
    assert_eq!(
        validate_packages(vec![candidate]).unwrap_err(),
        "knowledge_definition_cycle"
    );
}

#[test]
fn package_rejects_dependency_fingerprint_mismatch() {
    let mut root = package();
    root.package_id = "extension".into();
    root.dependencies.push(PackageDependency {
        package_id: "test-core".into(),
        fingerprint: "0".repeat(64),
    });
    assert_eq!(
        validate_packages(vec![package(), root]).unwrap_err(),
        "knowledge_dependency_fingerprint_invalid"
    );
}

#[test]
fn package_dependencies_load_before_dependents_regardless_of_input_order() {
    let core = package();
    let core_fingerprint =
        crate::shared_kernel::crypto::sha256_hex(&serde_json::to_vec(&core).unwrap());
    let mut extension = package();
    extension.package_id = "extension".into();
    extension.sources.clear();
    extension.sorts.clear();
    extension.concepts.clear();
    extension.dependencies.push(PackageDependency {
        package_id: core.package_id.clone(),
        fingerprint: core_fingerprint,
    });

    let validated = validate_packages(vec![extension, core]).unwrap();
    assert_eq!(validated.packages[0].package_id, "test-core");
    assert_eq!(validated.packages[1].package_id, "extension");
}

#[test]
fn registry_rejects_conflicting_global_symbols() {
    let mut first = package();
    first.package_id = "first".into();
    let mut second = package();
    second.package_id = "second".into();
    second.sorts.clear();
    second.concepts[0].concept_id = first.concepts[0].concept_id.clone();

    assert_eq!(
        KnowledgeRegistry::load(vec![first, second]).unwrap_err(),
        "knowledge_concept_duplicate_or_invalid"
    );
}

#[test]
fn builtins_have_valid_dependency_order_and_combined_fingerprint() {
    let packages = built_in_packages().unwrap();
    let registry = KnowledgeRegistry::load(packages.clone()).unwrap();
    let reverse = KnowledgeRegistry::load(packages.into_iter().rev().collect()).unwrap();

    assert_eq!(registry.fingerprint(), reverse.fingerprint());
    assert_eq!(
        registry
            .packages()
            .iter()
            .map(|p| p.package_id.as_str())
            .collect::<Vec<_>>(),
        ["core-semantics", "natural-arithmetic", "simple-relations"]
    );
    assert!(registry.concept("property.mortal").is_some());
    assert_eq!(registry.inference_rules().count(), 1);
    assert_eq!(registry.rewrite_rules().count(), 2);
}

#[test]
fn candidate_store_stages_immutably_and_activates_only_for_new_loads() {
    let temp = std::env::temp_dir().join(format!("superagent-knowledge-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp).unwrap();
    let source_file = temp.join("extension.json");
    let store = KnowledgeStore::new(temp.join("knowledge"));
    let candidate = extension_package();
    std::fs::write(&source_file, serde_json::to_vec(&candidate).unwrap()).unwrap();
    let old = store.load_active();
    let staged = store.stage_file(&source_file).unwrap();

    assert!(staged.valid);
    assert!(
        store
            .load_active()
            .registry
            .concept("entity.extra")
            .is_none()
    );
    let active_fingerprint = store
        .activate(&staged.package_id, Some(&staged.fingerprint))
        .unwrap();
    assert_eq!(
        old.registry.fingerprint(),
        built_in_registry().unwrap().fingerprint()
    );
    assert_ne!(active_fingerprint, old.registry.fingerprint());
    let loaded = store.load_active();
    assert!(loaded.warning.is_none());
    assert!(loaded.registry.concept("entity.extra").is_some());
    assert_eq!(loaded.registry.fingerprint(), active_fingerprint);

    let inventory = store.inventory().unwrap();
    assert!(
        inventory
            .candidates
            .iter()
            .any(|item| item.active && item.valid)
    );
    std::fs::remove_dir_all(temp).unwrap();
}

#[test]
fn candidate_without_a_valid_source_cannot_be_staged_or_activated() {
    let temp = std::env::temp_dir().join(format!("superagent-knowledge-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp).unwrap();
    let source_file = temp.join("source-less.json");
    let mut candidate = extension_package();
    candidate.sources.clear();
    std::fs::write(&source_file, serde_json::to_vec(&candidate).unwrap()).unwrap();
    let store = KnowledgeStore::new(temp.join("knowledge"));

    assert!(store.stage_file(&source_file).is_err());
    assert_eq!(
        store.activate("extension-pack", None).unwrap_err(),
        "knowledge_candidate_missing"
    );
    std::fs::remove_dir_all(temp).unwrap();
}

#[test]
fn missing_active_candidate_falls_back_to_the_complete_builtin_registry() {
    let temp = std::env::temp_dir().join(format!("superagent-knowledge-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp).unwrap();
    let source_file = temp.join("extension.json");
    let store = KnowledgeStore::new(temp.join("knowledge"));
    std::fs::write(
        &source_file,
        serde_json::to_vec(&extension_package()).unwrap(),
    )
    .unwrap();
    let staged = store.stage_file(&source_file).unwrap();
    store
        .activate(&staged.package_id, Some(&staged.fingerprint))
        .unwrap();
    std::fs::remove_file(
        temp.join("knowledge")
            .join("candidates")
            .join(&staged.package_id)
            .join(format!("{}.json", staged.fingerprint)),
    )
    .unwrap();

    let loaded = store.load_active();
    assert!(loaded.warning.is_some());
    assert!(loaded.registry.concept("entity.extra").is_none());
    assert_eq!(
        loaded.registry.fingerprint(),
        built_in_registry().unwrap().fingerprint()
    );
    std::fs::remove_dir_all(temp).unwrap();
}

fn extension_package() -> KnowledgePackage {
    let core = built_in_packages().unwrap().remove(0);
    let dependency_fingerprint =
        crate::shared_kernel::crypto::sha256_hex(&serde_json::to_vec(&core).unwrap());
    KnowledgePackage {
        schema_version: KNOWLEDGE_SCHEMA_VERSION,
        package_id: "extension-pack".into(),
        version: "1.0.0".into(),
        parent_fingerprint: None,
        dependencies: vec![PackageDependency {
            package_id: core.package_id,
            fingerprint: dependency_fingerprint,
        }],
        sources: vec![KnowledgeSource {
            source_id: "extension-source".into(),
            description: "Reviewed extension source".into(),
            reference: None,
        }],
        sorts: vec![],
        concepts: vec![ConceptDefinition {
            concept_id: "entity.extra".into(),
            kind: ConceptKind::Primitive {
                result_sort: "entity".into(),
            },
            definition: None,
            source_id: "extension-source".into(),
        }],
        lexemes: vec![],
        composition_rules: vec![],
        inference_rules: vec![],
        rewrite_rules: vec![],
        verification_cases: vec![],
        facts: vec![],
        query_rules: vec![],
    }
}
