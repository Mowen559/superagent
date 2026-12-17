use super::{
    ConceptKind, KnowledgeRegistry, LexicalArc, LexicalCandidate, SemanticTerm, SenseResolution,
    TokenLattice, resolve_sense,
};

const MAX_EXPRESSION_TOKENS: usize = 256;
const MAX_NATURAL_VALUE: u64 = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpressionError {
    NoRule,
    Ambiguous,
    TypeMismatch,
    ResourceLimit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedLexeme {
    pub byte_start: usize,
    pub byte_end: usize,
    pub surface: String,
    pub sense_id: String,
    pub concept_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedExpression {
    pub term: SemanticTerm,
    pub selected_lexemes: Vec<SelectedLexeme>,
}

#[derive(Debug, Clone)]
struct Operator {
    concept_id: String,
    precedence: u8,
    right_associative: bool,
    arguments: [String; 2],
    result_sort: String,
    lexeme: SelectedLexeme,
}

pub fn parse_expression(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    start: usize,
    end: usize,
) -> Result<ParsedExpression, ExpressionError> {
    let mut position = lattice.next_non_whitespace(start);
    let mut expecting_operand = true;
    let mut values: Vec<(SemanticTerm, String)> = Vec::new();
    let mut operators: Vec<Operator> = Vec::new();
    let mut selected_lexemes = Vec::new();
    let mut token_count = 0;
    while position < end {
        token_count += 1;
        if token_count > MAX_EXPRESSION_TOKENS {
            return Err(ExpressionError::ResourceLimit);
        }
        let arc = choose_arc(registry, lattice, position, end, expecting_operand)?;
        if expecting_operand {
            let (value, sort, next_position, mut lexemes) =
                read_operand(registry, lattice, &arc, end)?;
            values.push((value, sort));
            selected_lexemes.append(&mut lexemes);
            position = lattice.next_non_whitespace(next_position);
            expecting_operand = false;
        } else {
            let operator = read_operator(registry, &arc)?;
            selected_lexemes.push(operator.lexeme.clone());
            reduce_before(&mut values, &mut operators, &operator)?;
            position = lattice.next_non_whitespace(arc.byte_end);
            operators.push(operator);
            expecting_operand = true;
        }
    }
    if expecting_operand || values.is_empty() {
        return Err(ExpressionError::NoRule);
    }
    while let Some(operator) = operators.pop() {
        reduce_one(&mut values, operator)?;
    }
    if values.len() != 1 {
        return Err(ExpressionError::NoRule);
    }
    let (term, _) = values.pop().expect("one expression value");
    Ok(ParsedExpression {
        term,
        selected_lexemes,
    })
}

fn choose_arc<'a>(
    registry: &KnowledgeRegistry,
    lattice: &'a TokenLattice,
    position: usize,
    end: usize,
    expecting_operand: bool,
) -> Result<&'a LexicalArc, ExpressionError> {
    let mut matches = Vec::new();
    for arc in lattice.arcs_at(position).filter(|arc| arc.byte_end <= end) {
        let valid = arc.candidates.iter().any(|candidate| {
            if expecting_operand {
                resolve_sense(arc, &["numeric_operand"])
                    == SenseResolution::Selected(candidate.clone())
                    && is_numeric_concept(registry, candidate)
            } else {
                candidate
                    .context_tags
                    .iter()
                    .any(|tag| tag == "infix_operator")
            }
        });
        if valid {
            matches.push(arc);
        }
    }
    match matches.as_slice() {
        [arc] => Ok(*arc),
        [] => Err(ExpressionError::NoRule),
        _ => Err(ExpressionError::Ambiguous),
    }
}

fn is_numeric_concept(registry: &KnowledgeRegistry, candidate: &LexicalCandidate) -> bool {
    registry
        .concept(&candidate.concept_id)
        .is_some_and(|concept| matches!(&concept.kind, ConceptKind::Primitive { .. }))
}

fn read_operand(
    registry: &KnowledgeRegistry,
    lattice: &TokenLattice,
    arc: &LexicalArc,
    end: usize,
) -> Result<(SemanticTerm, String, usize, Vec<SelectedLexeme>), ExpressionError> {
    let first = select_candidate(arc, "numeric_operand")?;
    let Some(first_digit) = digit_value(&first.concept_id) else {
        return Err(ExpressionError::NoRule);
    };
    let ascii = arc.surface.len() == 1 && arc.surface.as_bytes()[0].is_ascii_digit();
    let mut value = first_digit;
    let mut cursor = arc.byte_end;
    let mut lexemes = vec![selected(arc, first)];
    if ascii {
        loop {
            let Some(next_arc) = lattice
                .arcs_at(cursor)
                .find(|candidate| candidate.surface.len() == 1 && candidate.byte_end <= end)
            else {
                break;
            };
            let Ok(next) = select_candidate(next_arc, "numeric_operand") else {
                break;
            };
            let Some(digit) = digit_value(&next.concept_id) else {
                break;
            };
            value = value
                .checked_mul(10)
                .and_then(|number| number.checked_add(digit))
                .ok_or(ExpressionError::ResourceLimit)?;
            cursor = next_arc.byte_end;
            lexemes.push(selected(next_arc, next));
            if lexemes.len() > MAX_EXPRESSION_TOKENS {
                return Err(ExpressionError::ResourceLimit);
            }
        }
    }
    if value > MAX_NATURAL_VALUE {
        return Err(ExpressionError::ResourceLimit);
    }
    let term = natural_term(registry, value)?;
    Ok((term, "nat".into(), cursor, lexemes))
}

fn natural_term(registry: &KnowledgeRegistry, value: u64) -> Result<SemanticTerm, ExpressionError> {
    let mut term = SemanticTerm::Apply {
        concept_id: "nat.0".into(),
        arguments: vec![],
    };
    let zero_definition = registry
        .concept("nat.0")
        .ok_or(ExpressionError::NoRule)?
        .definition
        .clone();
    if let Some(definition) = zero_definition {
        term = definition;
    }
    for _ in 0..value {
        term = SemanticTerm::Apply {
            concept_id: "nat.successor".into(),
            arguments: vec![term],
        };
    }
    Ok(term)
}

fn read_operator(
    registry: &KnowledgeRegistry,
    arc: &LexicalArc,
) -> Result<Operator, ExpressionError> {
    let candidate = arc
        .candidates
        .iter()
        .filter(|candidate| {
            candidate
                .context_tags
                .iter()
                .any(|tag| tag == "infix_operator")
        })
        .collect::<Vec<_>>();
    let [candidate] = candidate.as_slice() else {
        return Err(if candidate.is_empty() {
            ExpressionError::NoRule
        } else {
            ExpressionError::Ambiguous
        });
    };
    let Some(concept) = registry.concept(&candidate.concept_id) else {
        return Err(ExpressionError::NoRule);
    };
    let ConceptKind::Constructor {
        argument_sorts,
        result_sort,
    } = &concept.kind
    else {
        return Err(ExpressionError::TypeMismatch);
    };
    let [left, right] = argument_sorts.as_slice() else {
        return Err(ExpressionError::TypeMismatch);
    };
    let precedence = candidate
        .context_tags
        .iter()
        .find_map(|tag| tag.strip_prefix("precedence:"))
        .and_then(|value| value.parse::<u8>().ok())
        .ok_or(ExpressionError::NoRule)?;
    let right_associative = candidate
        .context_tags
        .iter()
        .any(|tag| tag == "associativity:right");
    let left_associative = candidate
        .context_tags
        .iter()
        .any(|tag| tag == "associativity:left");
    if right_associative == left_associative {
        return Err(ExpressionError::NoRule);
    }
    Ok(Operator {
        concept_id: candidate.concept_id.clone(),
        precedence,
        right_associative,
        arguments: [left.clone(), right.clone()],
        result_sort: result_sort.clone(),
        lexeme: selected(arc, candidate),
    })
}

fn reduce_before(
    values: &mut Vec<(SemanticTerm, String)>,
    operators: &mut Vec<Operator>,
    current: &Operator,
) -> Result<(), ExpressionError> {
    while operators.last().is_some_and(|top| {
        top.precedence > current.precedence
            || (top.precedence == current.precedence && !current.right_associative)
    }) {
        reduce_one(values, operators.pop().expect("operator exists"))?;
    }
    Ok(())
}

fn reduce_one(
    values: &mut Vec<(SemanticTerm, String)>,
    operator: Operator,
) -> Result<(), ExpressionError> {
    if values.len() < 2 {
        return Err(ExpressionError::NoRule);
    }
    let (right, right_sort) = values.pop().expect("checked right operand");
    let (left, left_sort) = values.pop().expect("checked left operand");
    if left_sort != operator.arguments[0] || right_sort != operator.arguments[1] {
        return Err(ExpressionError::TypeMismatch);
    }
    values.push((
        SemanticTerm::Apply {
            concept_id: operator.concept_id,
            arguments: vec![left, right],
        },
        operator.result_sort,
    ));
    Ok(())
}

fn digit_value(concept_id: &str) -> Option<u64> {
    concept_id
        .strip_prefix("nat.")?
        .parse()
        .ok()
        .filter(|value| *value <= 9)
}

fn select_candidate<'a>(
    arc: &'a LexicalArc,
    context_tag: &str,
) -> Result<&'a LexicalCandidate, ExpressionError> {
    match resolve_sense(arc, &[context_tag]) {
        SenseResolution::Selected(candidate) => arc
            .candidates
            .iter()
            .find(|item| item.sense_id == candidate.sense_id)
            .ok_or(ExpressionError::NoRule),
        SenseResolution::Ambiguous(_) => Err(ExpressionError::Ambiguous),
        SenseResolution::NoMatch => Err(ExpressionError::NoRule),
    }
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
