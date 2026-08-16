//! Optional, versioned, provenance-bearing semantic enrichers.

use crate::discovery::FileRef;
use crate::symbol::CodeSymbol;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A semantic enricher augments syntax-only extraction with tool-derived
/// symbols (build system, dependency graph, compiler, or LSP results).
///
/// Enrichers are optional and must never be required for indexing: a missing
/// or failing enricher degrades to the syntax-only baseline without labeling
/// the semantic generation complete.
pub trait Enricher: Send + Sync {
    /// Capability tags this enricher provides (e.g. `["build","deps"]`).
    fn capabilities(&self) -> &[&'static str];
    /// Tool identity `(name, version)` recorded as provenance.
    fn tool_identity(&self) -> (&'static str, &'static str);
    /// Produce additional symbols for a file. Errors are non-fatal.
    fn enrich(&self, file: &FileRef, source: &[u8]) -> Result<Vec<CodeSymbol>, EnrichError>;
}

/// Non-fatal enrichment error. Callers must fall back to syntax-only.
#[derive(Debug, Error)]
pub enum EnrichError {
    #[error("enricher '{0}' unavailable: {1}")]
    Unavailable(&'static str, String),
    #[error("enricher '{0}' failed: {1}")]
    Failed(&'static str, String),
}

/// Provenance recorded for one enricher's contribution to a generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnrichmentRecord {
    pub tool: String,
    pub version: String,
    pub capabilities: Vec<String>,
    pub symbol_count: usize,
}
