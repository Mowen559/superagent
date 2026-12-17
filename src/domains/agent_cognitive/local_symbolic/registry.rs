use super::{KnowledgePackage, ValidatedKnowledge, validate_packages};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct KnowledgeRegistry {
    validated: ValidatedKnowledge,
    concepts_by_id: HashMap<String, (usize, usize)>,
    sorts_by_id: HashMap<String, (usize, usize)>,
    lexemes_by_id: HashMap<String, (usize, usize)>,
    lexemes_by_surface: HashMap<String, Vec<(usize, usize)>>,
}

impl KnowledgeRegistry {
    pub fn load(packages: Vec<KnowledgePackage>) -> Result<Self, &'static str> {
        let validated = validate_packages(packages)?;
        let mut concepts_by_id = HashMap::new();
        let mut sorts_by_id = HashMap::new();
        let mut lexemes_by_id = HashMap::new();
        let mut lexemes_by_surface: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
        for (package_index, package) in validated.packages.iter().enumerate() {
            for (sort_index, sort) in package.sorts.iter().enumerate() {
                sorts_by_id.insert(sort.sort_id.clone(), (package_index, sort_index));
            }
            for (concept_index, concept) in package.concepts.iter().enumerate() {
                concepts_by_id.insert(concept.concept_id.clone(), (package_index, concept_index));
            }
            for (lexeme_index, lexeme) in package.lexemes.iter().enumerate() {
                lexemes_by_id.insert(lexeme.sense_id.clone(), (package_index, lexeme_index));
                lexemes_by_surface
                    .entry(lexeme.surface.clone())
                    .or_default()
                    .push((package_index, lexeme_index));
            }
        }
        Ok(Self {
            validated,
            concepts_by_id,
            sorts_by_id,
            lexemes_by_id,
            lexemes_by_surface,
        })
    }

    pub fn fingerprint(&self) -> &str {
        &self.validated.fingerprint
    }

    pub fn packages(&self) -> &[KnowledgePackage] {
        &self.validated.packages
    }

    pub fn concept(&self, id: &str) -> Option<&super::ConceptDefinition> {
        let (package_index, concept_index) = self.concepts_by_id.get(id)?;
        self.validated.packages[*package_index]
            .concepts
            .get(*concept_index)
    }

    pub fn sort(&self, id: &str) -> Option<&super::SemanticSort> {
        let (package_index, sort_index) = self.sorts_by_id.get(id)?;
        self.validated.packages[*package_index]
            .sorts
            .get(*sort_index)
    }

    pub fn lexemes_for_surface<'a>(
        &'a self,
        surface: &'a str,
    ) -> impl Iterator<Item = &'a super::LexemeSense> + 'a {
        self.lexemes_by_surface
            .get(surface)
            .into_iter()
            .flatten()
            .filter_map(|(package_index, lexeme_index)| {
                self.validated.packages[*package_index]
                    .lexemes
                    .get(*lexeme_index)
            })
    }

    pub fn lexeme(&self, sense_id: &str) -> Option<&super::LexemeSense> {
        let (package_index, lexeme_index) = self.lexemes_by_id.get(sense_id)?;
        self.validated.packages[*package_index]
            .lexemes
            .get(*lexeme_index)
    }

    pub fn surfaces_matching_prefix<'a>(&'a self, prefix: &str) -> Vec<&'a str> {
        let mut surfaces = Vec::new();
        for (byte_offset, character) in prefix.char_indices() {
            if byte_offset > super::MAX_SURFACE_BYTES {
                break;
            }
            let end = byte_offset + character.len_utf8();
            if let Some((surface, _)) = self.lexemes_by_surface.get_key_value(&prefix[..end]) {
                surfaces.push(surface.as_str());
            }
        }
        surfaces
    }

    pub fn composition_rules(&self) -> impl Iterator<Item = &super::CompositionRule> {
        self.validated
            .packages
            .iter()
            .flat_map(|package| &package.composition_rules)
    }

    pub fn inference_rules(&self) -> impl Iterator<Item = &super::InferenceRule> {
        self.validated
            .packages
            .iter()
            .flat_map(|package| &package.inference_rules)
    }

    pub fn facts(&self) -> impl Iterator<Item = (&str, &super::KnowledgeFact)> {
        self.validated.packages.iter().flat_map(|package| {
            package
                .facts
                .iter()
                .map(move |fact| (package.package_id.as_str(), fact))
        })
    }

    pub fn query_rules(&self) -> impl Iterator<Item = &super::QueryCompositionRule> {
        self.validated
            .packages
            .iter()
            .flat_map(|package| &package.query_rules)
    }

    pub fn rewrite_rules(&self) -> impl Iterator<Item = &super::RewriteRule> {
        self.validated
            .packages
            .iter()
            .flat_map(|package| &package.rewrite_rules)
    }
}
