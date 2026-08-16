//! Kotlin adapter: grammar loader + node-type lowering rules.

use super::{NameSource, NodeRule};
use crate::symbol::SymbolKind;
use tree_sitter::Language;

pub fn language() -> Language {
    tree_sitter_kotlin::LANGUAGE.into()
}

pub const RULES: &[NodeRule] = &[
    NodeRule {
        node_type: "class_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::FirstIdentifier,
    },
    NodeRule {
        node_type: "object_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::FirstIdentifier,
    },
    NodeRule {
        node_type: "function_declaration",
        kind: SymbolKind::Function,
        name_source: NameSource::FirstIdentifier,
    },
    NodeRule {
        node_type: "import_header",
        kind: SymbolKind::Import,
        name_source: NameSource::Whole,
    },
];
