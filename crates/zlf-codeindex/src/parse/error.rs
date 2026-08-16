//! Bounded parse diagnostics.

use crate::language::Language;

/// Upper bound on retained diagnostics per file (bounded error capture).
pub const MAX_DIAGNOSTICS: usize = 50;

/// A single syntax error or missing node, with its node type and byte range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDiagnostic {
    pub node_type: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// A parse that produced error/missing nodes. Diagnostics are bounded to
/// [`MAX_DIAGNOSTICS`]. Carries the language for clear failure reporting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub language: Language,
    pub diagnostics: Vec<ParseDiagnostic>,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: {} syntax diagnostic(s), first at byte {}",
            self.language.name(),
            self.diagnostics.len(),
            self.diagnostics.first().map(|d| d.start_byte).unwrap_or(0)
        )
    }
}

impl std::error::Error for ParseError {}
