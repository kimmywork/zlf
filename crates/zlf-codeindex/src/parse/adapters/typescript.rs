//! TypeScript adapter: grammar loader + node-type lowering rules.

use super::{NameSource, NodeRule};
use crate::symbol::SymbolKind;
use tree_sitter::Language;

pub fn language() -> Language {
    tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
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
        node_type: "type_alias_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "enum_declaration",
        kind: SymbolKind::Type,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "function_declaration",
        kind: SymbolKind::Function,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "method_definition",
        kind: SymbolKind::Method,
        name_source: NameSource::Field("name"),
    },
    NodeRule {
        node_type: "import_statement",
        kind: SymbolKind::Import,
        name_source: NameSource::ChildText("string"),
    },
];
