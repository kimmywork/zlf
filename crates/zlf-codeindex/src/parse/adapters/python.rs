//! Python adapter: grammar loader + node-type lowering rules.

use super::{NameSource, NodeRule};
use crate::symbol::SymbolKind;
use tree_sitter::Language;

pub fn language() -> Language {
    tree_sitter_python::LANGUAGE.into()
}

pub const RULES: &[NodeRule] = &[
    NodeRule {
        node_type: "class_definition",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "function_definition",
        kind: SymbolKind::Function,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "import_statement",
        kind: SymbolKind::Import,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "import_from_statement",
        kind: SymbolKind::Import,
        name_source: NameSource::Field("module_name"),
    },
];
