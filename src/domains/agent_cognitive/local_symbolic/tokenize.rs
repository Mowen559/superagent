use super::{KnowledgeRegistry, LexemeLevel};

pub const MAX_INPUT_BYTES: usize = 4096;
pub const MAX_LEXICAL_ARCS: usize = 8192;
pub const MAX_SENSES_PER_ARC: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexicalCandidate {
    pub sense_id: String,
    pub concept_id: String,
    pub level: LexemeLevel,
    pub component_senses: Vec<String>,
    pub context_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexicalArc {
    pub byte_start: usize,
    pub byte_end: usize,
    pub surface: String,
    pub candidates: Vec<LexicalCandidate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenLattice {
    pub input: String,
    pub arcs: Vec<LexicalArc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SenseResolution {
    Selected(LexicalCandidate),
    Ambiguous(Vec<String>),
    NoMatch,
}

pub fn resolve_sense(arc: &LexicalArc, required_context_tags: &[&str]) -> SenseResolution {
    let matches: Vec<_> = arc
        .candidates
        .iter()
        .filter(|candidate| {
            required_context_tags.iter().all(|tag| {
                candidate
                    .context_tags
                    .iter()
                    .any(|value| value.as_str() == *tag)
            })
        })
        .collect();
    match matches.as_slice() {
        [candidate] => SenseResolution::Selected((*candidate).clone()),
        [] => SenseResolution::NoMatch,
        candidates => SenseResolution::Ambiguous(
            candidates
                .iter()
                .map(|candidate| candidate.sense_id.clone())
                .collect(),
        ),
    }
}

impl TokenLattice {
    pub fn arcs_at(&self, byte_start: usize) -> impl Iterator<Item = &LexicalArc> {
        let first = self.arcs.partition_point(|arc| arc.byte_start < byte_start);
        let last = first + self.arcs[first..].partition_point(|arc| arc.byte_start == byte_start);
        self.arcs[first..last].iter()
    }

    pub fn next_non_whitespace(&self, mut byte_offset: usize) -> usize {
        while byte_offset < self.input.len() {
            let Some(ch) = self.input[byte_offset..].chars().next() else {
                break;
            };
            if !ch.is_whitespace() {
                break;
            }
            byte_offset += ch.len_utf8();
        }
        byte_offset
    }

    pub fn covered(&self) -> bool {
        self.coverage_end() == self.input.len()
    }

    fn coverage_end(&self) -> usize {
        let mut reachable = vec![false; self.input.len() + 1];
        reachable[self.next_non_whitespace(0)] = true;
        let mut furthest = 0;
        for position in 0..self.input.len() {
            if !reachable[position] {
                continue;
            }
            furthest = furthest.max(position);
            for arc in self.arcs_at(position) {
                let end = self.next_non_whitespace(arc.byte_end);
                reachable[end] = true;
                furthest = furthest.max(end);
            }
        }
        if reachable[self.input.len()] {
            self.input.len()
        } else {
            furthest
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenizeError {
    InputTooLong,
    UnknownSurface { byte_offset: usize },
    ArcLimit,
    SenseLimit { surface: String },
}

pub fn tokenize(registry: &KnowledgeRegistry, input: &str) -> Result<TokenLattice, TokenizeError> {
    if input.len() > MAX_INPUT_BYTES {
        return Err(TokenizeError::InputTooLong);
    }
    let mut arcs = Vec::new();
    for (byte_start, initial) in input.char_indices() {
        if initial.is_whitespace() {
            continue;
        }
        let tail = &input[byte_start..];
        for surface in registry.surfaces_matching_prefix(tail).into_iter().rev() {
            let candidates: Vec<_> = registry
                .lexemes_for_surface(surface)
                .take(MAX_SENSES_PER_ARC + 1)
                .map(|sense| LexicalCandidate {
                    sense_id: sense.sense_id.clone(),
                    concept_id: sense.concept_id.clone(),
                    level: sense.level,
                    component_senses: sense.component_senses.clone(),
                    context_tags: sense.context_tags.clone(),
                })
                .collect();
            if candidates.len() > MAX_SENSES_PER_ARC {
                return Err(TokenizeError::SenseLimit {
                    surface: surface.to_string(),
                });
            }
            arcs.push(LexicalArc {
                byte_start,
                byte_end: byte_start + surface.len(),
                surface: surface.to_string(),
                candidates,
            });
            if arcs.len() > MAX_LEXICAL_ARCS {
                return Err(TokenizeError::ArcLimit);
            }
        }
    }
    arcs.sort_by_key(|arc| {
        (
            arc.byte_start,
            std::cmp::Reverse(arc.byte_end.saturating_sub(arc.byte_start)),
        )
    });
    let lattice = TokenLattice {
        input: input.to_string(),
        arcs,
    };
    if !lattice.covered() {
        return Err(TokenizeError::UnknownSurface {
            byte_offset: lattice.coverage_end(),
        });
    }
    Ok(lattice)
}
