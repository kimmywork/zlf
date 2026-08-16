//! Tree-sitter based code repository indexing for zlf.
//!
//! Stage 1 delivers zero-config scan-root bootstrap, a versioned parser
//! registry, safe discovery, a content-addressed blob store, and incremental
//! syntax-backed symbol/range extraction for ten languages.

pub mod blob;
pub mod discovery;
pub mod enricher;
pub mod extract;
pub mod language;
pub mod lifecycle;
pub mod parse;
pub mod symbol;

pub use tree_sitter;

pub use blob::{BlobId, BlobStore};
pub use discovery::{
    discover, DiscoveryInventory, DiscoveryOptions, DiscoveryWarning, FileRef, RepositoryId,
    WarningKind,
};
pub use enricher::{EnrichError, Enricher, EnrichmentRecord};
pub use extract::extract_symbols;
pub use language::Language;
pub use lifecycle::{
    FileGeneration, GcStats, ImportOutcome, ImportSummary, IndexError, IndexLifecycle,
};
pub use parse::error::{ParseDiagnostic, ParseError, MAX_DIAGNOSTICS};
pub use parse::registry::{adapter, language_for, rules};
pub use symbol::{CodeSymbol, SourcePosition, SourceRange, SymbolKind};
