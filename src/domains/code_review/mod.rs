pub mod engine;
pub mod rules;
pub mod types;

#[cfg(test)]
mod tests;

pub use engine::CodeReviewEngine;
pub use rules::RuleRegistry;
pub use types::{
    ReviewCategory, ReviewComment, ReviewReport, ReviewRule, ReviewSeverity, ReviewStats,
};
