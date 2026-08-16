//! Swift adapter: grammar loader + node-type lowering rules.

use super::{NameSource, NodeRule};
use crate::symbol::SymbolKind;
use tree_sitter::Language;

pub fn language() -> Language {
    tree_sitter_swift::LANGUAGE.into()
}

pub const RULES: &[NodeRule] = &[
    NodeRule {
        node_type: "class_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "struct_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "enum_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "protocol_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "function_declaration",
        kind: SymbolKind::Function,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "import_declaration",
        kind: SymbolKind::Import,
        name_source: NameSource::FirstIdentifier,
    },
];
