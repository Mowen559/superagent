use super::{
    CompositionError, KnowledgeRegistry, LexemeTrace, ReasoningBudget, SemanticFrame, SemanticTerm,
    compose_request, normalize, verify_rewrite,
};
use serde_json::{Value, json};

mod relations;

#[derive(Debug, Clone, PartialEq)]
pub struct LocalAnswer {
    pub content: String,
    pub evidence: Value,
}

pub fn answer(registry: &KnowledgeRegistry, input: &str) -> Result<Option<LocalAnswer>, String> {
    let frame = match compose_request(registry, input) {
        Ok(frame) => frame,
        Err(CompositionError::ResourceLimit) => return Err("local_semantic_resource_limit".into()),
        Err(
            CompositionError::NoRule | CompositionError::Ambiguous | CompositionError::Lexical(_),
        ) => {
            return Ok(None);
        }
    };
    if let Some(request) = frame.calculation_request() {
        if !is_apply(&request.action, "action.calculate") || !is_equality_query(&request.query) {
            return Ok(None);
        }
        return answer_calculation(registry, &frame, &request.expression);
    }
    if frame.goal.is_some() {
        return relations::answer_relation(registry, &frame).map(Some);
    }
    Ok(None)
}

fn answer_calculation(
    registry: &KnowledgeRegistry,
    frame: &SemanticFrame,
    expression: &SemanticTerm,
) -> Result<Option<LocalAnswer>, String> {
    let proof = normalize(registry, expression, ReasoningBudget::default())
        .map_err(|error| format!("local_symbolic_reasoning_failed:{error:?}"))?;
    verify_rewrite(registry, &proof)
        .map_err(|error| format!("local_symbolic_proof_rejected:{error:?}"))?;
    let result = natural_value(&proof.normal_form)
        .ok_or_else(|| "local_symbolic_result_type_unsupported".to_string())?;
    let expression = render_expression(expression)
        .ok_or_else(|| "local_symbolic_expression_render_failed".to_string())?;
    let content = format!("本地符号推理：{expression} = {result}。{}", explain(&frame));
    let evidence = evidence(registry, &frame, &proof, result);
    Ok(Some(LocalAnswer { content, evidence }))
}

fn is_apply(term: &SemanticTerm, expected: &str) -> bool {
    matches!(term, SemanticTerm::Apply { concept_id, .. } if concept_id == expected)
}

fn is_equality_query(term: &SemanticTerm) -> bool {
    let SemanticTerm::Apply {
        concept_id,
        arguments,
    } = term
    else {
        return false;
    };
    concept_id == "relation.equality_query"
        && arguments.len() == 2
        && matches!(&arguments[1], SemanticTerm::Apply { concept_id, arguments } if concept_id == "query.unknown_number" && arguments.is_empty())
}

fn natural_value(term: &SemanticTerm) -> Option<u64> {
    match term {
        SemanticTerm::Apply {
            concept_id,
            arguments,
        } if concept_id == "nat.0" && arguments.is_empty() => Some(0),
        SemanticTerm::Apply {
            concept_id,
            arguments,
        } if concept_id == "nat.successor" && arguments.len() == 1 => {
            natural_value(&arguments[0])?.checked_add(1)
        }
        _ => None,
    }
}

fn render_expression(term: &SemanticTerm) -> Option<String> {
    if let Some(value) = natural_value(term) {
        return Some(value.to_string());
    }
    let SemanticTerm::Apply {
        concept_id,
        arguments,
    } = term
    else {
        return None;
    };
    if concept_id == "math.add" && arguments.len() == 2 {
        return Some(format!(
            "{} + {}",
            render_expression(&arguments[0])?,
            render_expression(&arguments[1])?
        ));
    }
    None
}

fn explain(frame: &SemanticFrame) -> String {
    let selected = frame
        .lexical_trace
        .iter()
        .filter(|item| item.component_of.is_none())
        .map(|item| format!("{}→{}", item.surface, item.concept_id))
        .collect::<Vec<_>>()
        .join("；");
    format!("词义/符号命中：{selected}。")
}

fn evidence(
    registry: &KnowledgeRegistry,
    frame: &SemanticFrame,
    proof: &super::RewriteProof,
    result: u64,
) -> Value {
    let lexical_trace = frame
        .lexical_trace
        .iter()
        .map(|entry| lexeme_evidence(registry, entry))
        .collect::<Vec<_>>();
    let rewrite_steps = proof
        .steps
        .iter()
        .map(|step| {
            let source_id = registry
                .rewrite_rules()
                .find(|rule| rule.rule_id == step.rule_id)
                .map(|rule| rule.source_id.as_str());
            json!({
                "rule_id": step.rule_id,
                "source_id": source_id,
                "before": term_label(&step.before),
                "after": term_label(&step.after),
                "bindings": step.bindings,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "kind": "local_symbolic",
        "composition_rule_id": frame.composition_rule_id,
        "knowledge_fingerprint": registry.fingerprint(),
        "knowledge_packages": registry.packages().iter().map(|p| json!({
            "package_id": p.package_id,
            "version": p.version,
        })).collect::<Vec<_>>(),
        "lexical_trace": lexical_trace,
        "rewrite_steps": rewrite_steps,
        "normal_form": term_label(&proof.normal_form),
        "result": result,
    })
}

fn lexeme_evidence(registry: &KnowledgeRegistry, entry: &LexemeTrace) -> Value {
    let source_id = registry
        .lexeme(&entry.sense_id)
        .map(|lexeme| lexeme.source_id.as_str());
    json!({
        "span_bytes": [entry.byte_start, entry.byte_end],
        "surface": entry.surface,
        "sense_id": entry.sense_id,
        "concept_id": entry.concept_id,
        "source_id": source_id,
        "context_tags": entry.context_tags,
        "component_of": entry.component_of,
    })
}

fn term_label(term: &SemanticTerm) -> Value {
    serde_json::to_value(term).unwrap_or(Value::Null)
}
