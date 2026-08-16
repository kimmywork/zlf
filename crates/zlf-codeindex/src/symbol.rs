//! Canonical symbol, source-range, and position types shared by all stages.

use serde::{Deserialize, Serialize};

/// A syntax-backed symbol kind. Language-neutral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SymbolKind {
    Module,
    Type,
    Function,
    Method,
    Variable,
    Import,
    Field,
    Constant,
    Unknown,
}

impl SymbolKind {
    pub fn name(self) -> &'static str {
        match self {
            SymbolKind::Module => "module",
            SymbolKind::Type => "type",
            SymbolKind::Function => "function",
            SymbolKind::Method => "method",
            SymbolKind::Variable => "variable",
            SymbolKind::Import => "import",
            SymbolKind::Field => "field",
            SymbolKind::Constant => "constant",
            SymbolKind::Unknown => "unknown",
        }
    }
}

/// A single source position: byte offset (0-based) plus 1-based line/column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcePosition {
    pub byte: usize,
    pub line: usize,
    pub column: usize,
}

/// A half-open `[start, end)` source range in bytes with 1-based line/column
/// endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRange {
    pub start: SourcePosition,
    pub end: SourcePosition,
}

impl SourceRange {
    pub fn byte_len(&self) -> usize {
        self.end.byte.saturating_sub(self.start.byte)
    }
}

/// A single extracted symbol with its kind, name, source range, and the
/// nearest enclosing named scope (module/type/function), if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeSymbol {
    pub kind: SymbolKind,
    pub name: String,
    pub range: SourceRange,
    pub enclosing_scope: Option<String>,
}
