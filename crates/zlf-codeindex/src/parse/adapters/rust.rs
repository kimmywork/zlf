//! Rust adapter: grammar loader + node-type lowering rules.

use super::{NameSource, NodeRule};
use crate::symbol::SymbolKind;
use tree_sitter::Language;

pub fn language() -> Language {
    tree_sitter_rust::LANGUAGE.into()
}

pub const RULES: &[NodeRule] = &[
    NodeRule {
        node_type: "struct_item",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "enum_item",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "trait_item",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "type_item",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "union_item",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "function_item",
        kind: SymbolKind::Function,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "mod_item",
        kind: SymbolKind::Module,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "const_item",
        kind: SymbolKind::Constant,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "use_declaration",
        kind: SymbolKind::Import,
        name_source: NameSource::ChildText("scoped_identifier"),
    },
];
