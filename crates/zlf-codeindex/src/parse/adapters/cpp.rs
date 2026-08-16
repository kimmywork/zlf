//! C++ adapter: grammar loader + node-type lowering rules.

use super::{NameSource, NodeRule};
use crate::symbol::SymbolKind;
use tree_sitter::Language;

pub fn language() -> Language {
    tree_sitter_cpp::LANGUAGE.into()
}

pub const RULES: &[NodeRule] = &[
    NodeRule {
        node_type: "function_definition",
        kind: SymbolKind::Function,
        name_source: NameSource::FieldPath(&["declarator", "declarator"]),
    },
    NodeRule {
        node_type: "class_specifier",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "struct_specifier",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "enum_specifier",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "namespace_definition",
        kind: SymbolKind::Module,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "preproc_include",
        kind: SymbolKind::Import,
        name_source: NameSource::Field("path"),
    },
];
