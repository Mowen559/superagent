use super::super::{
    DerivationProof, InferenceStep, KnowledgeRegistry, ReasoningBudget, RuleAtom, SemanticFrame,
    SemanticTerm, derive, verify_derivation,
};
use super::LocalAnswer;
use serde_json::{Value, json};

#[derive(Clone, Copy)]
enum RelationStatus {
    True,
    False,
    Unknown,
    Conflict,
}

pub(super) fn answer_relation(
    registry: &KnowledgeRegistry,
    frame: &SemanticFrame,
) -> Result<LocalAnswer, String> {
    let goal = frame
        .goal
        .as_ref()
        .ok_or_else(|| "local_relation_goal_missing".to_string())?;
    let opposite = frame.opposite_goal.as_ref();
    let facts = registry
        .facts()
        .map(|(_, fact)| fact.atom.clone())
        .collect::<Vec<_>>();
    let positive = derive_checked(registry, &facts, goal)?;
    let negative = opposite
        .map(|goal| derive_checked(registry, &facts, goal))
        .transpose()?
        .flatten();
    let status = relation_status(positive.is_some(), negative.is_some());
    let claim = describe_goal(frame, goal);
    let content = render_answer(status, &claim);
    let evidence = relation_evidence(
        registry,
        frame,
        status,
        positive.as_ref(),
        negative.as_ref(),
    );
    Ok(LocalAnswer { content, evidence })
}

fn derive_checked(
    registry: &KnowledgeRegistry,
    facts: &[RuleAtom],
    goal: &RuleAtom,
) -> Result<Option<DerivationProof>, String> {
    let proof = derive(registry, facts, goal, ReasoningBudget::default())
        .map_err(|error| format!("local_symbolic_reasoning_failed:{error:?}"))?;
    if let Some(proof) = &proof {
        let registered = registry
            .facts()
            .map(|(_, fact)| fact.atom.clone())
            .collect::<Vec<_>>();
        if proof
            .initial_facts
            .iter()
            .any(|fact| !registered.contains(fact))
        {
            return Err("local_symbolic_unregistered_fact_in_proof".into());
        }
        verify_derivation(registry, proof)
            .map_err(|error| format!("local_symbolic_proof_rejected:{error:?}"))?;
    }
    Ok(proof)
}

fn relation_status(positive: bool, negative: bool) -> RelationStatus {
    match (positive, negative) {
        (true, true) => RelationStatus::Conflict,
        (true, false) => RelationStatus::True,
        (false, true) => RelationStatus::False,
        (false, false) => RelationStatus::Unknown,
    }
}

fn render_answer(status: RelationStatus, claim: &str) -> String {
    match status {
        RelationStatus::True => format!("是，{claim}。该结论有本地证明。"),
        RelationStatus::False => format!("否，当前知识证明「{claim}」不成立。"),
        RelationStatus::Unknown => {
            format!("当前知识不能证明「{claim}」；这不表示它为假。")
        }
        RelationStatus::Conflict => {
            format!("现有知识对「{claim}」存在冲突，正反两种结论都有证明。")
        }
    }
}

fn describe_goal(frame: &SemanticFrame, goal: &RuleAtom) -> String {
    let subject = frame
        .captures
        .get("subject")
        .and_then(term_concept_id)
        .and_then(|id| surface_for_concept(frame, id))
        .unwrap_or_else(|| "该对象".into());
    let predicate =
        surface_for_concept(frame, &goal.predicate_id).unwrap_or(goal.predicate_id.as_str());
    let modal = frame
        .lexical_trace
        .iter()
        .any(|entry| entry.concept_id == "relation.modal.future")
        .then_some("会")
        .unwrap_or_default();
    format!("{subject}{modal}{predicate}")
}

fn term_concept_id(term: &SemanticTerm) -> Option<&str> {
    match term {
        SemanticTerm::Apply {
            concept_id,
            arguments,
        } if arguments.is_empty() => Some(concept_id),
        _ => None,
    }
}

fn surface_for_concept<'a>(frame: &'a SemanticFrame, concept_id: &str) -> Option<&'a str> {
    frame
        .lexical_trace
        .iter()
        .find(|entry| entry.concept_id == concept_id && entry.component_of.is_none())
        .map(|entry| entry.surface.as_str())
}

fn relation_evidence(
    registry: &KnowledgeRegistry,
    frame: &SemanticFrame,
    status: RelationStatus,
    positive: Option<&DerivationProof>,
    negative: Option<&DerivationProof>,
) -> Value {
    let query_source = registry
        .query_rules()
        .find(|rule| rule.rule_id == frame.composition_rule_id)
        .map(|rule| rule.source_id.as_str());
    json!({
        "kind": "local_symbolic",
        "task_kind": "relation_query",
        "status": status_name(status),
        "composition_rule_id": frame.composition_rule_id,
        "composition_source_id": query_source,
        "knowledge_fingerprint": registry.fingerprint(),
        "knowledge_packages": registry.packages().iter().map(|package| json!({
            "package_id": package.package_id,
            "version": package.version,
        })).collect::<Vec<_>>(),
        "lexical_trace": frame.lexical_trace.iter().map(|entry| lexeme_evidence(registry, entry)).collect::<Vec<_>>(),
        "positive_proof": positive.map(|proof| proof_evidence(registry, proof)),
        "opposite_proof": negative.map(|proof| proof_evidence(registry, proof)),
    })
}

fn status_name(status: RelationStatus) -> &'static str {
    match status {
        RelationStatus::True => "true",
        RelationStatus::False => "false",
        RelationStatus::Unknown => "unknown",
        RelationStatus::Conflict => "conflict",
    }
}

fn proof_evidence(registry: &KnowledgeRegistry, proof: &DerivationProof) -> Value {
    json!({
        "goal": atom_label(&proof.goal),
        "initial_facts": proof.initial_facts.iter().map(|fact| fact_evidence(registry, fact)).collect::<Vec<_>>(),
        "steps": proof.steps.iter().map(|step| step_evidence(registry, step)).collect::<Vec<_>>(),
    })
}

fn fact_evidence(registry: &KnowledgeRegistry, atom: &RuleAtom) -> Value {
    let sources = registry
        .facts()
        .filter(|(_, fact)| fact.atom == *atom)
        .map(|(package_id, fact)| {
            json!({
                "fact_id": fact.fact_id,
                "package_id": package_id,
                "source_id": fact.source_id,
            })
        })
        .collect::<Vec<_>>();
    json!({"atom": atom_label(atom), "sources": sources})
}

fn step_evidence(registry: &KnowledgeRegistry, step: &InferenceStep) -> Value {
    let source_id = registry
        .inference_rules()
        .find(|rule| rule.rule_id == step.rule_id)
        .map(|rule| rule.source_id.as_str());
    json!({
        "rule_id": step.rule_id,
        "source_id": source_id,
        "bindings": step.bindings,
        "premises": step.premises.iter().map(atom_label).collect::<Vec<_>>(),
        "conclusion": atom_label(&step.conclusion),
    })
}

fn lexeme_evidence(registry: &KnowledgeRegistry, entry: &super::super::LexemeTrace) -> Value {
    let source_id = registry
        .lexeme(&entry.sense_id)
        .map(|lexeme| lexeme.source_id.as_str());
    json!({
        "span_bytes": [entry.byte_start, entry.byte_end],
        "surface": entry.surface,
        "sense_id": entry.sense_id,
        "concept_id": entry.concept_id,
        "source_id": source_id,
        "component_of": entry.component_of,
    })
}

fn atom_label(atom: &RuleAtom) -> Value {
    serde_json::to_value(atom).unwrap_or(Value::Null)
}
