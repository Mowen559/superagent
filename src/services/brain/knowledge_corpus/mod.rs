pub mod extractors;
pub mod runtime;
pub mod types;

pub use runtime::{KnowledgeCorpusRuntime, shared_runtime};
pub use types::{
    IngestDisposition, IngestReceipt, KnowledgeCorpusError, KnowledgeHit, RebuildReceipt,
};

#[cfg(test)]
pub(crate) use extractors::{
    DocumentExtractor, DocxDocumentAdapter, PdfDocumentAdapter, parse_docx_xml,
};
#[cfg(test)]
pub(crate) use types::ExtractedContent;

#[cfg(test)]
mod tests;
