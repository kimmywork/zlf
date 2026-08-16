//! Per-language adapter rule tables, grammar loaders, and the registry table.

pub mod c;
pub mod cpp;
pub mod go;
pub mod java;
pub mod javascript;
pub mod kotlin;
pub mod python;
pub mod rust;
pub mod swift;
pub mod typescript;

use crate::language::Language;
use crate::symbol::SymbolKind;

/// How a matched node's symbol name is derived.
#[derive(Debug, Clone, Copy)]
pub enum NameSource {
    /// `node.child_by_field_name(field)` text.
    Field(&'static str),
    /// Descend `child_by_field_name` through each field, then use the text.
    FieldPath(&'static [&'static str]),
    /// Text of the first descendant whose kind is an identifier.
    FirstIdentifier,
    /// Text of the first direct child of the given kind, else trimmed whole.
    ChildText(&'static str),
    /// Trimmed text of the node itself.
    Whole,
}

/// One lowering rule: tree-sitter node type -> symbol kind + name source.
#[derive(Debug, Clone, Copy)]
pub struct NodeRule {
    pub node_type: &'static str,
    pub kind: SymbolKind,
    pub name_source: NameSource,
}

/// A concrete, versioned adapter for one language.
#[derive(Debug, Clone, Copy)]
pub struct LanguageAdapter {
    pub language: Language,
    pub(crate) language_fn: fn() -> tree_sitter::Language,
    pub(crate) rules: &'static [NodeRule],
}

/// The versioned registry table, one entry per supported language.
pub const ALL: &[LanguageAdapter] = &[
    LanguageAdapter {
        language: Language::Java,
        language_fn: java::language,
        rules: java::RULES,
    },
    LanguageAdapter {
        language: Language::C,
        language_fn: c::language,
        rules: c::RULES,
    },
    LanguageAdapter {
        language: Language::Cpp,
        language_fn: cpp::language,
        rules: cpp::RULES,
    },
    LanguageAdapter {
        language: Language::Python,
        language_fn: python::language,
        rules: python::RULES,
    },
    LanguageAdapter {
        language: Language::Rust,
        language_fn: rust::language,
        rules: rust::RULES,
    },
    LanguageAdapter {
        language: Language::JavaScript,
        language_fn: javascript::language,
        rules: javascript::RULES,
    },
    LanguageAdapter {
        language: Language::TypeScript,
        language_fn: typescript::language,
        rules: typescript::RULES,
    },
    LanguageAdapter {
        language: Language::Kotlin,
        language_fn: kotlin::language,
        rules: kotlin::RULES,
    },
    LanguageAdapter {
        language: Language::Go,
        language_fn: go::language,
        rules: go::RULES,
    },
    LanguageAdapter {
        language: Language::Swift,
        language_fn: swift::language,
        rules: swift::RULES,
    },
];
