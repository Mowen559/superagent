mod answer;
mod builtins;
mod cases;
mod compose;
mod expression;
mod reasoner;
mod registry;
mod schema;
mod store;
mod store_fs;
mod tokenize;
mod validation;
mod validation_graph;
mod validation_rules;
mod validation_terms;

pub use answer::{LocalAnswer, answer};
pub use builtins::{built_in_packages, built_in_registry};
pub use compose::{
    CalculationRequest, CompositionError, LexemeTrace, SemanticFrame, compose_request,
};
pub use expression::{ExpressionError, ParsedExpression, SelectedLexeme, parse_expression};
pub use reasoner::{
    DEFAULT_INFERENCE_BRANCH_LIMIT, DEFAULT_INFERENCE_FACT_LIMIT, DEFAULT_INFERENCE_STEP_LIMIT,
    DEFAULT_REWRITE_STEP_LIMIT, DerivationProof, InferenceStep, ReasoningBudget, ReasoningError,
    RewriteProof, RewriteStep, derive, normalize, verify_derivation, verify_rewrite,
};
pub use registry::KnowledgeRegistry;
pub use schema::*;
pub use store::{KnowledgeCandidateInfo, KnowledgeInventory, KnowledgeStore, LoadedKnowledge};
pub use tokenize::{
    LexicalArc, LexicalCandidate, MAX_INPUT_BYTES, MAX_LEXICAL_ARCS, MAX_SENSES_PER_ARC,
    SenseResolution, TokenLattice, TokenizeError, resolve_sense, tokenize,
};
pub use validation::{ValidatedKnowledge, validate_json, validate_packages};

#[cfg(test)]
mod lexical_reasoning_tests;
#[cfg(test)]
mod tests;
