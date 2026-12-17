use serde::{Deserialize, Serialize};

pub const LEGACY_KNOWLEDGE_SCHEMA_VERSION: u16 = 1;
pub const KNOWLEDGE_SCHEMA_VERSION: u16 = 2;
pub const MAX_PACKAGE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PACKAGE_ITEMS: usize = 16_384;
pub const MAX_ID_BYTES: usize = 96;
pub const MAX_SURFACE_BYTES: usize = 128;
pub const MAX_RULE_PARTS: usize = 64;
pub const MAX_COMPONENTS: usize = 64;
pub const MAX_RULE_PREMISES: usize = 16;
pub const MAX_CASE_INPUT_BYTES: usize = 1024;
pub const MAX_TOTAL_PACKAGE_ITEMS: usize = 65_536;
pub const MAX_SEMANTIC_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageDependency {
    pub package_id: String,
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeSource {
    pub source_id: String,
    pub description: String,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticSort {
    pub sort_id: String,
    pub parent_sorts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConceptKind {
    Primitive {
        result_sort: String,
    },
    Constructor {
        argument_sorts: Vec<String>,
        result_sort: String,
    },
    Predicate {
        argument_sorts: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConceptDefinition {
    pub concept_id: String,
    pub kind: ConceptKind,
    pub definition: Option<SemanticTerm>,
    pub source_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LexemeLevel {
    Character,
    Morpheme,
    Word,
    Symbol,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LexemeSense {
    pub sense_id: String,
    pub surface: String,
    pub level: LexemeLevel,
    pub concept_id: String,
    pub component_senses: Vec<String>,
    pub context_tags: Vec<String>,
    pub source_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SemanticTerm {
    Variable {
        name: String,
        sort_id: String,
    },
    Integer {
        value: i64,
        sort_id: String,
    },
    Text {
        value: String,
        sort_id: String,
    },
    Apply {
        concept_id: String,
        arguments: Vec<SemanticTerm>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CompositionPart {
    Sense { sense_id: String },
    Capture { name: String, sort_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompositionRule {
    pub rule_id: String,
    pub pattern: Vec<CompositionPart>,
    pub output: SemanticTerm,
    pub source_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleAtom {
    pub predicate_id: String,
    pub arguments: Vec<SemanticTerm>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeFact {
    pub fact_id: String,
    pub atom: RuleAtom,
    pub source_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InferenceRule {
    pub rule_id: String,
    pub premises: Vec<RuleAtom>,
    pub conclusion: RuleAtom,
    pub source_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RewriteRule {
    pub rule_id: String,
    pub left: SemanticTerm,
    pub right: SemanticTerm,
    pub source_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VerificationExpectation {
    Semantic { term: SemanticTerm },
    Derived { atom: RuleAtom },
    Abstain { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerificationCase {
    pub case_id: String,
    pub input: String,
    #[serde(default)]
    pub facts: Vec<RuleAtom>,
    pub expected: VerificationExpectation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgePackage {
    pub schema_version: u16,
    pub package_id: String,
    pub version: String,
    pub parent_fingerprint: Option<String>,
    pub dependencies: Vec<PackageDependency>,
    pub sources: Vec<KnowledgeSource>,
    pub sorts: Vec<SemanticSort>,
    pub concepts: Vec<ConceptDefinition>,
    pub lexemes: Vec<LexemeSense>,
    pub composition_rules: Vec<CompositionRule>,
    pub inference_rules: Vec<InferenceRule>,
    pub rewrite_rules: Vec<RewriteRule>,
    pub verification_cases: Vec<VerificationCase>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<KnowledgeFact>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub query_rules: Vec<QueryCompositionRule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueryCompositionRule {
    pub rule_id: String,
    pub pattern: Vec<CompositionPart>,
    pub goal: RuleAtom,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opposite_goal: Option<RuleAtom>,
    pub source_id: String,
}
