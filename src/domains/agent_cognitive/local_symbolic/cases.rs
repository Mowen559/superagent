use super::{
    CompositionError, KnowledgePackage, KnowledgeRegistry, ReasoningBudget,
    VerificationExpectation, compose_request, derive,
};

pub(super) fn verify_package_cases(
    registry: &KnowledgeRegistry,
    package: &KnowledgePackage,
) -> Result<(), &'static str> {
    for case in &package.verification_cases {
        let valid = match &case.expected {
            VerificationExpectation::Semantic { term } => compose_request(registry, &case.input)
                .is_ok_and(|frame| frame.meaning.as_ref() == Some(term)),
            VerificationExpectation::Derived { atom } => {
                derive(registry, &case.facts, atom, ReasoningBudget::default())
                    .is_ok_and(|proof| proof.is_some())
            }
            VerificationExpectation::Abstain { .. } => matches!(
                compose_request(registry, &case.input),
                Err(CompositionError::NoRule
                    | CompositionError::Ambiguous
                    | CompositionError::Lexical(_))
            ),
        };
        if !valid {
            return Err("knowledge_verification_case_failed");
        }
    }
    Ok(())
}
