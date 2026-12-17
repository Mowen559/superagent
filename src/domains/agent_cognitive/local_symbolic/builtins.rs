use super::registry::KnowledgeRegistry;
use super::schema::*;
use crate::shared_kernel::crypto::sha256_hex;

const CORE_ID: &str = "core-semantics";

pub fn built_in_packages() -> Result<Vec<KnowledgePackage>, &'static str> {
    let core = core_package();
    let fingerprint = sha256_hex(&serde_json::to_vec(&core).map_err(|_| "builtin_invalid")?);
    Ok(vec![
        core,
        arithmetic_package(&fingerprint),
        relation_package(&fingerprint),
    ])
}

pub fn built_in_registry() -> Result<KnowledgeRegistry, &'static str> {
    KnowledgeRegistry::load(built_in_packages()?)
}

fn core_package() -> KnowledgePackage {
    let mut concepts = Vec::new();
    for value in 0..=9 {
        let definition =
            (value > 0).then(|| apply("nat.successor", vec![apply(&nat_id(value - 1), vec![])]));
        concepts.push(primitive_with_definition(
            &nat_id(value),
            "nat",
            definition,
            "core-lexicon",
        ));
    }
    concepts.extend([
        constructor("nat.successor", &["nat"], "nat"),
        constructor("math.add", &["nat", "nat"], "nat"),
        primitive("person.current_user", "entity"),
        primitive("action.assist", "action"),
        primitive("action.calculate", "action"),
        primitive("modifier.brief", "modifier"),
        primitive("modifier.single", "modifier"),
        primitive("morpheme.count", "morpheme"),
        primitive("morpheme.compute", "morpheme"),
        primitive("morpheme.direction_down", "morpheme"),
        primitive("morpheme.aspect_down", "morpheme"),
        primitive("morpheme.equal_left", "morpheme"),
        primitive("morpheme.equal_right", "morpheme"),
        primitive("morpheme.equal_word", "morpheme"),
        primitive("query.unknown_number", "query"),
        constructor(
            "relation.equality_query",
            &["expression", "query"],
            "relation",
        ),
        constructor(
            "request.calculate",
            &[
                "entity",
                "action",
                "action",
                "expression",
                "relation",
                "modifier",
            ],
            "request",
        ),
    ]);
    let mut lexemes = Vec::new();
    for value in 0..=9 {
        let id = nat_id(value);
        lexemes.push(lexeme(
            &format!("digit.{value}"),
            &value.to_string(),
            LexemeLevel::Symbol,
            &id,
            &[],
            &["numeric_operand"],
        ));
        let han = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"][value as usize];
        lexemes.push(lexeme(
            &format!("han_digit.{value}"),
            han,
            LexemeLevel::Character,
            &id,
            &[],
            &["numeric_operand"],
        ));
    }
    lexemes.extend([
        lexeme(
            "word.help",
            "帮",
            LexemeLevel::Word,
            "action.assist",
            &[],
            &["request_prefix"],
        ),
        lexeme(
            "word.user_self",
            "我",
            LexemeLevel::Word,
            "person.current_user",
            &[],
            &["speaker"],
        ),
        lexeme(
            "char.ji",
            "计",
            LexemeLevel::Character,
            "morpheme.count",
            &[],
            &["calculation_compound"],
        ),
        lexeme(
            "char.suan",
            "算",
            LexemeLevel::Character,
            "morpheme.compute",
            &[],
            &["calculation_compound"],
        ),
        lexeme(
            "word.calculate",
            "计算",
            LexemeLevel::Word,
            "action.calculate",
            &["char.ji", "char.suan"],
            &["verb"],
        ),
        lexeme(
            "char.one.modifier",
            "一",
            LexemeLevel::Character,
            "modifier.single",
            &[],
            &["modifier_component"],
        ),
        lexeme(
            "char.xia.direction",
            "下",
            LexemeLevel::Character,
            "morpheme.direction_down",
            &[],
            &["direction"],
        ),
        lexeme(
            "char.xia.aspect",
            "下",
            LexemeLevel::Character,
            "morpheme.aspect_down",
            &[],
            &["aspect_component"],
        ),
        lexeme(
            "word.brief_modifier",
            "一下",
            LexemeLevel::Word,
            "modifier.brief",
            &["char.one.modifier", "char.xia.aspect"],
            &["after_verb"],
        ),
        lexeme(
            "char.deng",
            "等",
            LexemeLevel::Character,
            "morpheme.equal_left",
            &[],
            &["equality_compound"],
        ),
        lexeme(
            "char.yu",
            "于",
            LexemeLevel::Character,
            "morpheme.equal_right",
            &[],
            &["equality_compound"],
        ),
        lexeme(
            "word.equals",
            "等于",
            LexemeLevel::Word,
            "morpheme.equal_word",
            &["char.deng", "char.yu"],
            &["comparison"],
        ),
        lexeme(
            "word.unknown_number",
            "几",
            LexemeLevel::Word,
            "query.unknown_number",
            &[],
            &["numeric_query"],
        ),
        lexeme(
            "symbol.plus",
            "+",
            LexemeLevel::Symbol,
            "math.add",
            &[],
            &["infix_operator", "precedence:10", "associativity:left"],
        ),
    ]);
    let request_pattern = vec![
        CompositionPart::Sense {
            sense_id: "word.help".into(),
        },
        CompositionPart::Sense {
            sense_id: "word.user_self".into(),
        },
        CompositionPart::Sense {
            sense_id: "word.calculate".into(),
        },
        CompositionPart::Sense {
            sense_id: "word.brief_modifier".into(),
        },
        CompositionPart::Capture {
            name: "expression".into(),
            sort_id: "expression".into(),
        },
        CompositionPart::Sense {
            sense_id: "word.equals".into(),
        },
        CompositionPart::Sense {
            sense_id: "word.unknown_number".into(),
        },
    ];
    let expression = variable("expression", "expression");
    let output = apply(
        "request.calculate",
        vec![
            apply("person.current_user", vec![]),
            apply("action.assist", vec![]),
            apply("action.calculate", vec![]),
            expression.clone(),
            apply(
                "relation.equality_query",
                vec![expression, apply("query.unknown_number", vec![])],
            ),
            apply("modifier.brief", vec![]),
        ],
    );
    KnowledgePackage {
        schema_version: LEGACY_KNOWLEDGE_SCHEMA_VERSION,
        package_id: CORE_ID.into(),
        version: "1.0.0".into(),
        parent_fingerprint: None,
        dependencies: vec![],
        sources: vec![source(
            "core-lexicon",
            "Core Chinese and mathematical semantic entries",
        )],
        sorts: vec![
            sort("term", &[]),
            sort("expression", &["term"]),
            sort("nat", &["expression"]),
            sort("entity", &["term"]),
            sort("action", &["term"]),
            sort("modifier", &["term"]),
            sort("morpheme", &["term"]),
            sort("query", &["term"]),
            sort("relation", &["term"]),
            sort("request", &["term"]),
        ],
        concepts,
        lexemes,
        composition_rules: vec![CompositionRule {
            rule_id: "zh.calculate-result-request".into(),
            pattern: request_pattern,
            output,
            source_id: "core-lexicon".into(),
        }],
        inference_rules: vec![],
        rewrite_rules: vec![],
        verification_cases: vec![],
        facts: vec![],
        query_rules: vec![],
    }
}

fn arithmetic_package(core_fingerprint: &str) -> KnowledgePackage {
    let a = variable("a", "nat");
    let b = variable("b", "nat");
    let zero_rule = RewriteRule {
        rule_id: "natural.add-zero".into(),
        left: apply("math.add", vec![a.clone(), apply("nat.0", vec![])]),
        right: a,
        source_id: "natural-addition".into(),
    };
    let successor_rule = RewriteRule {
        rule_id: "natural.add-successor".into(),
        left: apply(
            "math.add",
            vec![
                variable("a", "nat"),
                apply("nat.successor", vec![b.clone()]),
            ],
        ),
        right: apply(
            "nat.successor",
            vec![apply("math.add", vec![variable("a", "nat"), b])],
        ),
        source_id: "natural-addition".into(),
    };
    KnowledgePackage {
        schema_version: LEGACY_KNOWLEDGE_SCHEMA_VERSION,
        package_id: "natural-arithmetic".into(),
        version: "1.0.0".into(),
        parent_fingerprint: None,
        dependencies: vec![dependency(CORE_ID, core_fingerprint)],
        sources: vec![source(
            "natural-addition",
            "Recursive Peano definition of natural addition",
        )],
        sorts: vec![],
        concepts: vec![],
        lexemes: vec![],
        composition_rules: vec![],
        inference_rules: vec![],
        rewrite_rules: vec![zero_rule, successor_rule],
        verification_cases: vec![],
        facts: vec![],
        query_rules: vec![],
    }
}

fn relation_package(core_fingerprint: &str) -> KnowledgePackage {
    let socrates = apply("entity.socrates", vec![]);
    let human = apply("entity.human", vec![]);
    let x = variable("x", "entity");
    KnowledgePackage {
        schema_version: KNOWLEDGE_SCHEMA_VERSION,
        package_id: "simple-relations".into(),
        version: "1.0.0".into(),
        parent_fingerprint: None,
        dependencies: vec![dependency(CORE_ID, core_fingerprint)],
        sources: vec![source(
            "relation-example",
            "Example class membership and property rule",
        )],
        sorts: vec![],
        concepts: vec![
            primitive_from("entity.socrates", "entity", "relation-example"),
            primitive_from("entity.human", "entity", "relation-example"),
            primitive_from("relation.modal.future", "modifier", "relation-example"),
            primitive_from("query.yes_no", "query", "relation-example"),
            predicate("relation.is_a", &["entity", "entity"]),
            predicate("property.mortal", &["entity"]),
            predicate("property.not_mortal", &["entity"]),
        ],
        lexemes: vec![
            relation_lexeme(
                "entity.socrates.name",
                "苏格拉底",
                LexemeLevel::Word,
                "entity.socrates",
                &[],
            ),
            relation_lexeme(
                "relation.modal.future.word",
                "会",
                LexemeLevel::Character,
                "relation.modal.future",
                &[],
            ),
            relation_lexeme(
                "property.mortal.word",
                "死亡",
                LexemeLevel::Word,
                "property.mortal",
                &[],
            ),
            relation_lexeme(
                "query.yes_no.particle",
                "吗",
                LexemeLevel::Character,
                "query.yes_no",
                &[],
            ),
            relation_lexeme(
                "query.yes_no.particle.full_stop",
                "吗？",
                LexemeLevel::Word,
                "query.yes_no",
                &["query.yes_no.particle"],
            ),
        ],
        composition_rules: vec![],
        inference_rules: vec![InferenceRule {
            rule_id: "human-is-mortal".into(),
            premises: vec![atom("relation.is_a", vec![x.clone(), human.clone()])],
            conclusion: atom("property.mortal", vec![x]),
            source_id: "relation-example".into(),
        }],
        rewrite_rules: vec![],
        facts: vec![KnowledgeFact {
            fact_id: "socrates-is-human".into(),
            atom: atom("relation.is_a", vec![socrates.clone(), human.clone()]),
            source_id: "relation-example".into(),
        }],
        query_rules: vec![
            relation_query_rule("zh.ask-mortality", "query.yes_no.particle"),
            relation_query_rule(
                "zh.ask-mortality-punctuated",
                "query.yes_no.particle.full_stop",
            ),
        ],
        verification_cases: vec![VerificationCase {
            case_id: "socrates-is-mortal".into(),
            input: "socrates is a human".into(),
            facts: vec![atom("relation.is_a", vec![socrates.clone(), human])],
            expected: VerificationExpectation::Derived {
                atom: atom("property.mortal", vec![socrates]),
            },
        }],
    }
}

fn nat_id(value: u8) -> String {
    format!("nat.{value}")
}

fn source(id: &str, description: &str) -> KnowledgeSource {
    KnowledgeSource {
        source_id: id.into(),
        description: description.into(),
        reference: None,
    }
}

fn dependency(package_id: &str, fingerprint: &str) -> PackageDependency {
    PackageDependency {
        package_id: package_id.into(),
        fingerprint: fingerprint.into(),
    }
}

fn sort(id: &str, parents: &[&str]) -> SemanticSort {
    SemanticSort {
        sort_id: id.into(),
        parent_sorts: parents.iter().map(|x| (*x).into()).collect(),
    }
}

fn primitive(id: &str, result_sort: &str) -> ConceptDefinition {
    primitive_from(id, result_sort, "core-lexicon")
}

fn primitive_from(id: &str, result_sort: &str, source_id: &str) -> ConceptDefinition {
    primitive_with_definition(id, result_sort, None, source_id)
}

fn primitive_with_definition(
    id: &str,
    result_sort: &str,
    definition: Option<SemanticTerm>,
    source_id: &str,
) -> ConceptDefinition {
    ConceptDefinition {
        concept_id: id.into(),
        kind: ConceptKind::Primitive {
            result_sort: result_sort.into(),
        },
        definition,
        source_id: source_id.into(),
    }
}

fn constructor(id: &str, arguments: &[&str], result_sort: &str) -> ConceptDefinition {
    ConceptDefinition {
        concept_id: id.into(),
        kind: ConceptKind::Constructor {
            argument_sorts: arguments.iter().map(|x| (*x).into()).collect(),
            result_sort: result_sort.into(),
        },
        definition: None,
        source_id: "core-lexicon".into(),
    }
}

fn predicate(id: &str, arguments: &[&str]) -> ConceptDefinition {
    ConceptDefinition {
        concept_id: id.into(),
        kind: ConceptKind::Predicate {
            argument_sorts: arguments.iter().map(|x| (*x).into()).collect(),
        },
        definition: None,
        source_id: "relation-example".into(),
    }
}

fn lexeme(
    sense_id: &str,
    surface: &str,
    level: LexemeLevel,
    concept_id: &str,
    component_senses: &[&str],
    context_tags: &[&str],
) -> LexemeSense {
    LexemeSense {
        sense_id: sense_id.into(),
        surface: surface.into(),
        level,
        concept_id: concept_id.into(),
        component_senses: component_senses.iter().map(|x| (*x).into()).collect(),
        context_tags: context_tags.iter().map(|x| (*x).into()).collect(),
        source_id: "core-lexicon".into(),
    }
}

fn variable(name: &str, sort_id: &str) -> SemanticTerm {
    SemanticTerm::Variable {
        name: name.into(),
        sort_id: sort_id.into(),
    }
}

fn apply(concept_id: &str, arguments: Vec<SemanticTerm>) -> SemanticTerm {
    SemanticTerm::Apply {
        concept_id: concept_id.into(),
        arguments,
    }
}

fn atom(predicate_id: &str, arguments: Vec<SemanticTerm>) -> RuleAtom {
    RuleAtom {
        predicate_id: predicate_id.into(),
        arguments,
    }
}

fn relation_lexeme(
    sense_id: &str,
    surface: &str,
    level: LexemeLevel,
    concept_id: &str,
    component_senses: &[&str],
) -> LexemeSense {
    LexemeSense {
        sense_id: sense_id.into(),
        surface: surface.into(),
        level,
        concept_id: concept_id.into(),
        component_senses: component_senses.iter().map(|id| (*id).into()).collect(),
        context_tags: vec![],
        source_id: "relation-example".into(),
    }
}

fn relation_query_rule(rule_id: &str, question_sense: &str) -> QueryCompositionRule {
    let subject = variable("subject", "entity");
    QueryCompositionRule {
        rule_id: rule_id.into(),
        pattern: vec![
            CompositionPart::Capture {
                name: "subject".into(),
                sort_id: "entity".into(),
            },
            CompositionPart::Sense {
                sense_id: "relation.modal.future.word".into(),
            },
            CompositionPart::Sense {
                sense_id: "property.mortal.word".into(),
            },
            CompositionPart::Sense {
                sense_id: question_sense.into(),
            },
        ],
        goal: atom("property.mortal", vec![subject.clone()]),
        opposite_goal: Some(atom("property.not_mortal", vec![subject])),
        source_id: "relation-example".into(),
    }
}
