use super::*;

#[test]
fn tokenizer_preserves_multigrain_senses_and_sentence_spans() {
    let registry = built_in_registry().unwrap();
    let input = "帮我计算一下1+1等于几";
    let lattice = tokenize(&registry, input).unwrap();

    assert!(lattice.covered());
    assert!(lattice.arcs.iter().any(|arc| arc.surface == "计算"));
    assert!(lattice.arcs.iter().any(|arc| arc.surface == "计"));
    assert!(lattice.arcs.iter().any(|arc| arc.surface == "+"));
    assert_eq!(lattice.input, input);
}

#[test]
fn context_tags_disambiguate_one_as_a_number_or_modifier() {
    let registry = built_in_registry().unwrap();
    let lattice = tokenize(&registry, "一下").unwrap();
    let one_start = "一下".find('一').unwrap();
    let one = lattice
        .arcs_at(one_start)
        .find(|arc| arc.surface == "一")
        .unwrap();
    let brief = lattice
        .arcs_at(one_start)
        .find(|arc| arc.surface == "一下")
        .unwrap();

    let numeric = resolve_sense(one, &["numeric_operand"]);
    assert!(
        matches!(
            &numeric,
        SenseResolution::Selected(candidate) if candidate.sense_id == "han_digit.1"
        ),
        "resolution={numeric:?}, candidates={:?}",
        one.candidates
    );
    assert!(matches!(
        resolve_sense(one, &["modifier_component"]),
        SenseResolution::Selected(candidate) if candidate.sense_id == "char.one.modifier"
    ));
    assert!(matches!(
        resolve_sense(brief, &["after_verb"]),
        SenseResolution::Selected(candidate) if candidate.sense_id == "word.brief_modifier"
    ));
    assert!(matches!(
        resolve_sense(one, &[]),
        SenseResolution::Ambiguous(senses) if senses.len() == 2
    ));
}

#[test]
fn tokenizer_abstains_on_unknown_surfaces_and_bounds_input() {
    let registry = built_in_registry().unwrap();
    assert!(matches!(
        tokenize(&registry, "这是什么未知词"),
        Err(TokenizeError::UnknownSurface { .. })
    ));
    assert_eq!(
        tokenize(&registry, &"x".repeat(MAX_INPUT_BYTES + 1)).unwrap_err(),
        TokenizeError::InputTooLong
    );
}

#[test]
fn composition_builds_a_typed_request_from_word_and_symbol_meanings() {
    let registry = built_in_registry().unwrap();
    let frame = compose_request(&registry, "帮我计算一下1+1等于几").unwrap();
    let request = frame.calculation_request().unwrap();

    assert_eq!(frame.composition_rule_id, "zh.calculate-result-request");
    assert_eq!(
        request.requester,
        SemanticTerm::Apply {
            concept_id: "person.current_user".into(),
            arguments: vec![]
        }
    );
    assert_eq!(
        request.action,
        SemanticTerm::Apply {
            concept_id: "action.calculate".into(),
            arguments: vec![]
        }
    );
    assert_eq!(
        request.query,
        SemanticTerm::Apply {
            concept_id: "relation.equality_query".into(),
            arguments: vec![
                request.expression.clone(),
                SemanticTerm::Apply {
                    concept_id: "query.unknown_number".into(),
                    arguments: vec![]
                },
            ],
        }
    );
    assert!(
        frame
            .lexical_trace
            .iter()
            .any(|item| item.sense_id == "word.calculate")
    );
    assert!(frame.lexical_trace.iter().any(|item| {
        item.sense_id == "char.one.modifier"
            && item.component_of.as_deref() == Some("word.brief_modifier")
    }));
}

#[test]
fn composition_parses_unseen_numeric_combinations_and_rejects_bad_order() {
    let registry = built_in_registry().unwrap();
    let frame = compose_request(&registry, "帮我计算一下1+2等于几").unwrap();
    let request = frame.calculation_request().unwrap();
    assert_ne!(
        request.expression,
        compose_request(&registry, "帮我计算一下1+1等于几")
            .unwrap()
            .calculation_request()
            .unwrap()
            .expression
    );
    assert_eq!(
        compose_request(&registry, "计算帮我1+1等于几").unwrap_err(),
        CompositionError::NoRule
    );
    assert!(matches!(
        compose_request(&registry, "帮我计算一下1+1啊等于几"),
        Err(CompositionError::Lexical(_))
    ));
}

#[test]
fn relation_question_composes_registered_entity_predicate_and_question_particle() {
    let registry = built_in_registry().unwrap();
    for (input, expected_rule) in [
        ("苏格拉底会死亡吗", "zh.ask-mortality"),
        ("苏格拉底会死亡吗？", "zh.ask-mortality-punctuated"),
    ] {
        let frame = compose_request(&registry, input).unwrap();
        assert!(frame.meaning.is_none());
        assert_eq!(frame.composition_rule_id, expected_rule);
        let goal = frame.goal.as_ref().unwrap();
        assert_eq!(goal.predicate_id, "property.mortal");
        assert_eq!(
            goal.arguments,
            vec![SemanticTerm::Apply {
                concept_id: "entity.socrates".into(),
                arguments: vec![],
            }]
        );
        assert_eq!(
            frame.opposite_goal.as_ref().unwrap().predicate_id,
            "property.not_mortal"
        );
        for sense in [
            "entity.socrates.name",
            "relation.modal.future.word",
            "property.mortal.word",
        ] {
            assert!(
                frame
                    .lexical_trace
                    .iter()
                    .any(|entry| entry.sense_id == sense)
            );
        }
    }

    assert_eq!(
        compose_request(&registry, "死亡会苏格拉底吗").unwrap_err(),
        CompositionError::NoRule
    );
}

#[test]
fn relation_question_abstains_on_unknown_or_ambiguous_entity_senses() {
    let registry = built_in_registry().unwrap();
    assert!(matches!(
        compose_request(&registry, "柏拉图会死亡吗"),
        Err(CompositionError::Lexical(_))
    ));

    let mut packages = built_in_packages().unwrap();
    let relations = packages
        .iter_mut()
        .find(|package| package.package_id == "simple-relations")
        .unwrap();
    relations.lexemes.push(LexemeSense {
        sense_id: "ambiguous.socrates.entity".into(),
        surface: "苏格拉底".into(),
        level: LexemeLevel::Word,
        concept_id: "entity.human".into(),
        component_senses: vec![],
        context_tags: vec![],
        source_id: "relation-example".into(),
    });
    let ambiguous_registry = KnowledgeRegistry::load(packages).unwrap();
    assert_eq!(
        compose_request(&ambiguous_registry, "苏格拉底会死亡吗").unwrap_err(),
        CompositionError::Ambiguous
    );
}

#[test]
fn relation_answer_contains_a_verified_fact_and_rule_chain() {
    let registry = built_in_registry().unwrap();
    let answer = answer(&registry, "苏格拉底会死亡吗").unwrap().unwrap();

    assert!(answer.content.contains("是，苏格拉底会死亡"));
    assert_eq!(answer.evidence["status"], "true");
    assert_eq!(answer.evidence["composition_source_id"], "relation-example");
    let proof = &answer.evidence["positive_proof"];
    assert!(
        proof["initial_facts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|fact| {
                fact["sources"].as_array().unwrap().iter().any(|source| {
                    source["fact_id"] == "socrates-is-human"
                        && source["source_id"] == "relation-example"
                })
            })
    );
    assert!(proof["steps"].as_array().unwrap().iter().any(|step| {
        step["rule_id"] == "human-is-mortal" && step["source_id"] == "relation-example"
    }));
}

#[test]
fn relation_answer_distinguishes_false_unknown_and_conflicting_evidence() {
    let unknown_registry = registry_with_negative_fact(false, false);
    let unknown = answer(&unknown_registry, "苏格拉底会死亡吗")
        .unwrap()
        .unwrap();
    assert_eq!(unknown.evidence["status"], "unknown");
    assert!(unknown.content.contains("这不表示它为假"));
    assert!(unknown.evidence["positive_proof"].is_null());

    let false_registry = registry_with_negative_fact(false, true);
    let false_answer = answer(&false_registry, "苏格拉底会死亡吗")
        .unwrap()
        .unwrap();
    assert_eq!(false_answer.evidence["status"], "false");
    assert!(false_answer.evidence["opposite_proof"].is_object());

    let conflict_registry = registry_with_negative_fact(true, true);
    let conflict = answer(&conflict_registry, "苏格拉底会死亡吗")
        .unwrap()
        .unwrap();
    assert_eq!(conflict.evidence["status"], "conflict");
    assert!(conflict.evidence["positive_proof"].is_object());
    assert!(conflict.evidence["opposite_proof"].is_object());
}

fn registry_with_negative_fact(
    include_positive: bool,
    include_negative: bool,
) -> KnowledgeRegistry {
    let mut packages = built_in_packages().unwrap();
    let relations = packages
        .iter_mut()
        .find(|package| package.package_id == "simple-relations")
        .unwrap();
    if !include_positive {
        relations.facts.clear();
    }
    if include_negative {
        relations.facts.push(KnowledgeFact {
            fact_id: "socrates-not-mortal".into(),
            atom: RuleAtom {
                predicate_id: "property.not_mortal".into(),
                arguments: vec![SemanticTerm::Apply {
                    concept_id: "entity.socrates".into(),
                    arguments: vec![],
                }],
            },
            source_id: "relation-example".into(),
        });
    }
    KnowledgeRegistry::load(packages).unwrap()
}

#[test]
fn one_rewrite_engine_proves_addition_and_new_combinations() {
    let registry = built_in_registry().unwrap();
    for (input, expected) in [
        ("帮我计算一下1+1等于几", 2),
        ("帮我计算一下1+2等于几", 3),
        ("帮我计算一下1+1+1等于几", 3),
    ] {
        let frame = compose_request(&registry, input).unwrap();
        let expression = frame.calculation_request().unwrap().expression;
        let proof = normalize(&registry, &expression, ReasoningBudget::default()).unwrap();
        assert_eq!(proof.normal_form, natural_term(expected));
        verify_rewrite(&registry, &proof).unwrap();
    }
}

#[test]
fn rewrite_verifier_rejects_tampered_proof_steps() {
    let registry = built_in_registry().unwrap();
    let expression = compose_request(&registry, "帮我计算一下1+1等于几")
        .unwrap()
        .calculation_request()
        .unwrap()
        .expression;
    let mut proof = normalize(&registry, &expression, ReasoningBudget::default()).unwrap();
    proof.steps[0].after = SemanticTerm::Apply {
        concept_id: "nat.0".into(),
        arguments: vec![],
    };
    assert_eq!(
        verify_rewrite(&registry, &proof).unwrap_err(),
        ReasoningError::ProofInvalid
    );
}

#[test]
fn generic_relation_rule_derives_mortal_and_checks_its_proof() {
    let registry = built_in_registry().unwrap();
    let facts = vec![RuleAtom {
        predicate_id: "relation.is_a".into(),
        arguments: vec![
            SemanticTerm::Apply {
                concept_id: "entity.socrates".into(),
                arguments: vec![],
            },
            SemanticTerm::Apply {
                concept_id: "entity.human".into(),
                arguments: vec![],
            },
        ],
    }];
    let goal = RuleAtom {
        predicate_id: "property.mortal".into(),
        arguments: vec![SemanticTerm::Apply {
            concept_id: "entity.socrates".into(),
            arguments: vec![],
        }],
    };

    let proof = derive(&registry, &facts, &goal, ReasoningBudget::default())
        .unwrap()
        .unwrap();
    verify_derivation(&registry, &proof).unwrap();
    let unsupported_goal = RuleAtom {
        predicate_id: "property.mortal".into(),
        arguments: vec![SemanticTerm::Apply {
            concept_id: "entity.human".into(),
            arguments: vec![],
        }],
    };
    assert!(
        derive(
            &registry,
            &facts,
            &unsupported_goal,
            ReasoningBudget::default()
        )
        .unwrap()
        .is_none()
    );
}

#[test]
fn relation_proof_verifier_rejects_tampering() {
    let registry = built_in_registry().unwrap();
    let fact = RuleAtom {
        predicate_id: "relation.is_a".into(),
        arguments: vec![
            SemanticTerm::Apply {
                concept_id: "entity.socrates".into(),
                arguments: vec![],
            },
            SemanticTerm::Apply {
                concept_id: "entity.human".into(),
                arguments: vec![],
            },
        ],
    };
    let goal = RuleAtom {
        predicate_id: "property.mortal".into(),
        arguments: vec![SemanticTerm::Apply {
            concept_id: "entity.socrates".into(),
            arguments: vec![],
        }],
    };
    let mut proof = derive(&registry, &[fact], &goal, ReasoningBudget::default())
        .unwrap()
        .unwrap();
    proof.steps[0].conclusion.predicate_id = "relation.is_a".into();
    assert_eq!(
        verify_derivation(&registry, &proof).unwrap_err(),
        ReasoningError::ProofInvalid
    );
}

fn natural_term(value: u64) -> SemanticTerm {
    let mut term = SemanticTerm::Apply {
        concept_id: "nat.0".into(),
        arguments: vec![],
    };
    for _ in 0..value {
        term = SemanticTerm::Apply {
            concept_id: "nat.successor".into(),
            arguments: vec![term],
        };
    }
    term
}
