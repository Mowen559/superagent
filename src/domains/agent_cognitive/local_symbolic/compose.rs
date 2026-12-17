use super::reasoner::{is_subsort, sort_of, substitute_atom};
use super::{
    CompositionPart, ExpressionError, KnowledgeRegistry, LexicalArc, LexicalCandidate,
    SelectedLexeme, SemanticTerm, TokenLattice, parse_expression, tokenize,
};
use std::collections::BTreeMap;

const MAX_COMPOSITION_MATCHES: usize = 128;
const MAX_CAPTURE_SPANS: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexemeTrace {
    pub byte_start: usize,
    pub byte_end: usize,
    pub surface: String,
    pub sense_id: String,
    pub concept_id: String,
    pub context_tags: Vec<String>,
    pub component_of: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticFrame {
    pub meaning: Option<SemanticTerm>,
    pub goal: Option<super::RuleAtom>,
    pub opposite_goal: Option<super::RuleAtom>,
    pub captures: BTreeMap<String, SemanticTerm>,
    pub composition_rule_id: String,
    pub lexical_trace: Vec<LexemeTrace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalculationRequest {
    pub requester: SemanticTerm,
    pub request_action: SemanticTerm,
    pub action: SemanticTerm,
    pub expression: SemanticTerm,
    pub query: SemanticTerm,
    pub modifier: SemanticTerm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompositionError {
    NoRule,
    Ambiguous,
    ResourceLimit,
    Lexical(String),
}

impl SemanticFrame {
    pub fn calculation_request(&self) -> Option<CalculationRequest> {
        let SemanticTerm::Apply {
            concept_id,
            arguments,
        } = self.meaning.as_ref()?
        else {
            return None;
        };
        if concept_id != "request.calculate" || arguments.len() != 6 {
            return None;
        }
        Some(CalculationRequest {
            requester: arguments[0].clone(),
            request_action: arguments[1].clone(),
            action: arguments[2].clone(),
            expression: arguments[3].clone(),
            query: arguments[4].clone(),
            modifier: arguments[5].clone(),
        })
    }
}

pub fn compose_request(
    registry: &KnowledgeRegistry,
    input: &str,
) -> Result<SemanticFrame, CompositionError> {
    let lattice = tokenize(registry, input)
        .map_err(|error| CompositionError::Lexical(format!("{error:?}")))?;
    let mut matches = Vec::new();
    let mut ambiguous = false;
    for rule in registry.composition_rules() {
        match apply_rule(registry, &lattice, rule) {
            Ok(mut found) => matches.append(&mut found),
            Err(CompositionError::Ambiguous) => ambiguous = true,
            Err(CompositionError::ResourceLimit) => return Err(CompositionError::ResourceLimit),
            Err(_) => {}
        }
        if matches.len() > MAX_COMPOSITION_MATCHES {
            return Err(CompositionError::ResourceLimit);
        }
    }
    for rule in registry.query_rules() {
        match apply_query_rule(registry, &lattice, rule) {
            Ok(mut found) => matches.append(&mut found),
            Err(CompositionError::Ambiguous) => ambiguous = true,
            Err(CompositionError::ResourceLimit) => return Err(CompositionError::ResourceLimit),
            Err(_) => {}
        }
        if matches.len() > MAX_COMPOSITION_MATCHES {
            return Err(CompositionError::ResourceLimit);
        }
    }
    match matches.as_slice() {
        [frame] => Ok(frame.clone()),
        [] if ambiguous => Err(CompositionError::Ambiguous),
        [] => Err(CompositionError::NoRule),
        _ => Err(CompositionError::Ambiguous),
    }
}

fn apply_rule(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    rule: &super::CompositionRule,
) -> Result<Vec<SemanticFrame>, CompositionError> {
    Ok(match_pattern(registry, lattice, &rule.pattern)?
        .into_iter()
        .map(|matched| SemanticFrame {
            meaning: Some(substitute(&rule.output, &matched.captures)),
            goal: None,
            opposite_goal: None,
            captures: matched.captures,
            composition_rule_id: rule.rule_id.clone(),
            lexical_trace: matched.trace,
        })
        .collect())
}

fn apply_query_rule(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    rule: &super::QueryCompositionRule,
) -> Result<Vec<SemanticFrame>, CompositionError> {
    match_pattern(registry, lattice, &rule.pattern)?
        .into_iter()
        .map(|matched| {
            Ok(SemanticFrame {
                meaning: None,
                goal: Some(
                    substitute_atom(&rule.goal, &matched.captures)
                        .map_err(|_| CompositionError::NoRule)?,
                ),
                opposite_goal: rule
                    .opposite_goal
                    .as_ref()
                    .map(|goal| substitute_atom(goal, &matched.captures))
                    .transpose()
                    .map_err(|_| CompositionError::NoRule)?,
                captures: matched.captures,
                composition_rule_id: rule.rule_id.clone(),
                lexical_trace: matched.trace,
            })
        })
        .collect()
}

struct PatternMatch {
    captures: BTreeMap<String, SemanticTerm>,
    trace: Vec<LexemeTrace>,
}

fn match_pattern(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    pattern: &[CompositionPart],
) -> Result<Vec<PatternMatch>, CompositionError> {
    let captures: Vec<_> = pattern
        .iter()
        .enumerate()
        .filter_map(|(index, part)| {
            matches!(part, CompositionPart::Capture { .. }).then_some(index)
        })
        .collect();
    match captures.as_slice() {
        [] => match_complete_pattern(registry, lattice, pattern),
        [index] => match_capture_pattern(registry, lattice, pattern, *index),
        _ => Err(CompositionError::NoRule),
    }
}

fn match_complete_pattern(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    pattern: &[CompositionPart],
) -> Result<Vec<PatternMatch>, CompositionError> {
    let (end, trace) = match_senses(registry, lattice, 0, pattern)?;
    if lattice.next_non_whitespace(end) != lattice.input.len() {
        return Err(CompositionError::NoRule);
    }
    Ok(vec![PatternMatch {
        captures: BTreeMap::new(),
        trace,
    }])
}

fn match_capture_pattern(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    pattern: &[CompositionPart],
    capture_index: usize,
) -> Result<Vec<PatternMatch>, CompositionError> {
    let CompositionPart::Capture { name, sort_id } = &pattern[capture_index] else {
        return Err(CompositionError::NoRule);
    };
    let (start, prefix) = match_senses(registry, lattice, 0, &pattern[..capture_index])?;
    let suffix = &pattern[capture_index + 1..];
    let ends = suffix_start_positions(lattice, suffix);
    if ends.len() > MAX_CAPTURE_SPANS {
        return Err(CompositionError::ResourceLimit);
    }
    let mut matches = Vec::new();
    for end in ends {
        let parsed = match parse_capture(registry, lattice, start, end, sort_id) {
            Ok(parsed) => parsed,
            Err(ExpressionError::Ambiguous) => return Err(CompositionError::Ambiguous),
            Err(ExpressionError::ResourceLimit) => return Err(CompositionError::ResourceLimit),
            Err(_) => continue,
        };
        let (suffix_end, suffix_trace) = match match_senses(registry, lattice, end, suffix) {
            Ok(result) => result,
            Err(CompositionError::Ambiguous) => return Err(CompositionError::Ambiguous),
            Err(_) => continue,
        };
        if lattice.next_non_whitespace(suffix_end) != lattice.input.len() {
            continue;
        }
        matches.push(captured_match(
            registry,
            name,
            parsed,
            prefix.clone(),
            suffix_trace,
        ));
    }
    if matches.is_empty() {
        Err(CompositionError::NoRule)
    } else {
        Ok(matches)
    }
}

fn captured_match(
    registry: &KnowledgeRegistry,
    name: &str,
    parsed: super::ParsedExpression,
    prefix: Vec<LexemeTrace>,
    suffix: Vec<LexemeTrace>,
) -> PatternMatch {
    let mut captures = BTreeMap::new();
    captures.insert(name.into(), parsed.term);
    let mut trace = prefix;
    trace.extend(
        parsed
            .selected_lexemes
            .iter()
            .map(|item| trace_entry(registry, item, None)),
    );
    trace.extend(suffix);
    PatternMatch {
        captures,
        trace: expand_components(registry, trace),
    }
}

fn parse_capture(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    start: usize,
    end: usize,
    expected_sort: &str,
) -> Result<super::ParsedExpression, ExpressionError> {
    match parse_expression(registry, lattice, start, end) {
        Ok(parsed) => {
            let actual =
                sort_of(registry, &parsed.term).map_err(|_| ExpressionError::TypeMismatch)?;
            if is_subsort(registry, &actual, expected_sort) {
                Ok(parsed)
            } else {
                Err(ExpressionError::TypeMismatch)
            }
        }
        Err(ExpressionError::Ambiguous) => Err(ExpressionError::Ambiguous),
        Err(ExpressionError::ResourceLimit) => Err(ExpressionError::ResourceLimit),
        Err(_) => parse_lexical_capture(registry, lattice, start, end, expected_sort),
    }
}

fn parse_lexical_capture(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    start: usize,
    end: usize,
    expected_sort: &str,
) -> Result<super::ParsedExpression, ExpressionError> {
    let candidates: Vec<_> = lattice
        .arcs_at(lattice.next_non_whitespace(start))
        .filter(|arc| arc.byte_end <= end && lattice.input[arc.byte_end..end].trim().is_empty())
        .flat_map(|arc| {
            arc.candidates.iter().filter_map(move |candidate| {
                let term = SemanticTerm::Apply {
                    concept_id: candidate.concept_id.clone(),
                    arguments: vec![],
                };
                let actual = sort_of(registry, &term).ok()?;
                is_subsort(registry, &actual, expected_sort).then_some((arc, candidate, term))
            })
        })
        .collect();
    let [(arc, candidate, term)] = candidates.as_slice() else {
        return Err(if candidates.is_empty() {
            ExpressionError::NoRule
        } else {
            ExpressionError::Ambiguous
        });
    };
    Ok(super::ParsedExpression {
        term: term.clone(),
        selected_lexemes: vec![selected(arc, candidate)],
    })
}

fn suffix_start_positions(lattice: &TokenLattice, suffix: &[CompositionPart]) -> Vec<usize> {
    let Some(CompositionPart::Sense { sense_id }) = suffix.first() else {
        return vec![lattice.input.len()];
    };
    lattice
        .arcs
        .iter()
        .filter(|arc| {
            arc.candidates
                .iter()
                .any(|candidate| candidate.sense_id == *sense_id)
        })
        .map(|arc| arc.byte_start)
        .collect()
}

fn match_senses(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    start: usize,
    pattern: &[CompositionPart],
) -> Result<(usize, Vec<LexemeTrace>), CompositionError> {
    let mut position = lattice.next_non_whitespace(start);
    let mut trace = Vec::new();
    for part in pattern {
        let CompositionPart::Sense { sense_id } = part else {
            return Err(CompositionError::NoRule);
        };
        let candidates: Vec<_> = lattice
            .arcs_at(position)
            .filter_map(|arc| {
                arc.candidates
                    .iter()
                    .find(|candidate| candidate.sense_id == *sense_id)
                    .map(|candidate| (arc, candidate))
            })
            .collect();
        let [(arc, candidate)] = candidates.as_slice() else {
            return Err(if candidates.is_empty() {
                CompositionError::NoRule
            } else {
                CompositionError::Ambiguous
            });
        };
        trace.push(trace_entry(registry, &selected(arc, candidate), None));
        position = lattice.next_non_whitespace(arc.byte_end);
    }
    Ok((position, trace))
}

fn selected(arc: &LexicalArc, candidate: &LexicalCandidate) -> SelectedLexeme {
    SelectedLexeme {
        byte_start: arc.byte_start,
        byte_end: arc.byte_end,
        surface: arc.surface.clone(),
        sense_id: candidate.sense_id.clone(),
        concept_id: candidate.concept_id.clone(),
    }
}

fn trace_entry(
    registry: &KnowledgeRegistry,
    selected: &SelectedLexeme,
    component_of: Option<String>,
) -> LexemeTrace {
    let context_tags = registry
        .lexeme(&selected.sense_id)
        .map(|sense| sense.context_tags.clone())
        .unwrap_or_default();
    LexemeTrace {
        byte_start: selected.byte_start,
        byte_end: selected.byte_end,
        surface: selected.surface.clone(),
        sense_id: selected.sense_id.clone(),
        concept_id: selected.concept_id.clone(),
        context_tags,
        component_of,
    }
}

fn expand_components(registry: &KnowledgeRegistry, trace: Vec<LexemeTrace>) -> Vec<LexemeTrace> {
    let mut expanded = Vec::new();
    for entry in trace {
        let components = registry
            .lexeme(&entry.sense_id)
            .map(|sense| sense.component_senses.clone())
            .unwrap_or_default();
        let mut offset = entry.byte_start;
        expanded.push(entry.clone());
        for component_id in components {
            let Some(component) = registry.lexeme(&component_id) else {
                continue;
            };
            let end = (offset + component.surface.len()).min(entry.byte_end);
            let selected = SelectedLexeme {
                byte_start: offset,
                byte_end: end,
                surface: component.surface.clone(),
                sense_id: component.sense_id.clone(),
                concept_id: component.concept_id.clone(),
            };
            expanded.push(trace_entry(
                registry,
                &selected,
                Some(entry.sense_id.clone()),
            ));
            offset = end;
        }
    }
    expanded.sort_by_key(|entry| (entry.byte_start, entry.component_of.is_some()));
    expanded
}

fn substitute(term: &SemanticTerm, captures: &BTreeMap<String, SemanticTerm>) -> SemanticTerm {
    match term {
        SemanticTerm::Variable { name, .. } => {
            captures.get(name).cloned().unwrap_or_else(|| term.clone())
        }
        SemanticTerm::Apply {
            concept_id,
            arguments,
        } => SemanticTerm::Apply {
            concept_id: concept_id.clone(),
            arguments: arguments
                .iter()
                .map(|argument| substitute(argument, captures))
                .collect(),
        },
        _ => term.clone(),
    }
}
