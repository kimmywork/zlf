//! Parser registry and the language-neutral adapter contract.

pub mod adapters;
pub mod error;
pub mod registry;

pub use error::{ParseDiagnostic, ParseError, MAX_DIAGNOSTICS};
pub use registry::{adapter, extract, language_for, parse, rules};

use crate::language::Language;
use crate::symbol::CodeSymbol;

/// A language adapter: parse a source buffer (bounded diagnostics) and lower a
/// parsed tree into syntax-backed symbols.
pub trait Adapter: Send + Sync {
    fn language(&self) -> Language;
    fn parse(&self, source: &[u8]) -> Result<tree_sitter::Tree, ParseError>;
    fn extract(&self, tree: &tree_sitter::Tree, source: &[u8]) -> Vec<CodeSymbol>;
}
