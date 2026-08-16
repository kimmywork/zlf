//! Java adapter: grammar loader + node-type lowering rules.

use super::{NameSource, NodeRule};
use crate::symbol::SymbolKind;
use tree_sitter::Language;

pub fn language() -> Language {
    tree_sitter_java::LANGUAGE.into()
}

pub const RULES: &[NodeRule] = &[
    NodeRule {
        node_type: "class_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "interface_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "enum_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "record_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "method_declaration",
        kind: SymbolKind::Method,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "constructor_declaration",
        kind: SymbolKind::Method,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "import_declaration",
        kind: SymbolKind::Import,
        name_source: NameSource::ChildText("scoped_identifier"),
    },
];
