//! Go adapter: grammar loader + node-type lowering rules.

use super::{NameSource, NodeRule};
use crate::symbol::SymbolKind;
use tree_sitter::Language;

pub fn language() -> Language {
    tree_sitter_go::LANGUAGE.into()
}

pub const RULES: &[NodeRule] = &[
    NodeRule {
        node_type: "function_declaration",
        kind: SymbolKind::Function,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "method_declaration",
        kind: SymbolKind::Method,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "type_spec",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "import_spec",
        kind: SymbolKind::Import,
        name_source: NameSource::Field("path"),
    },
];
