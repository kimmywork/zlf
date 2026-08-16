//! Versioned parser registry: language id -> adapter, with clear failures.

use super::adapters::{self, LanguageAdapter};
use super::error::{ParseDiagnostic, ParseError, MAX_DIAGNOSTICS};
use super::Adapter;
use crate::extract::extract_symbols;
use crate::language::Language;
use crate::symbol::CodeSymbol;
use tree_sitter::Node;

impl Adapter for LanguageAdapter {
    fn language(&self) -> Language {
        self.language
    }

    fn parse(&self, source: &[u8]) -> Result<tree_sitter::Tree, ParseError> {
        let language = (self.language_fn)();
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language).map_err(|e| ParseError {
            language: self.language,
            diagnostics: vec![ParseDiagnostic {
                node_type: format!("language-error: {e}"),
                start_byte: 0,
                end_byte: 0,
            }],
        })?;
        let tree = parser.parse(source, None).ok_or(ParseError {
            language: self.language,
            diagnostics: Vec::new(),
        })?;
        if tree.root_node().has_error() {
            return Err(ParseError {
                language: self.language,
                diagnostics: collect_diagnostics(tree.root_node()),
            });
        }
        Ok(tree)
    }

    fn extract(&self, tree: &tree_sitter::Tree, source: &[u8]) -> Vec<CodeSymbol> {
        extract_symbols(tree, source, self.rules)
    }
}

/// The rule table for a language (used by tests and downstream stages).
pub fn rules(language: Language) -> &'static [adapters::NodeRule] {
    adapter(language)
        .map(|a| a.rules)
        .expect("every supported language has an adapter")
}

/// Resolve the grammar [`tree_sitter::Language`] for a language id.
pub fn language_for(language: Language) -> tree_sitter::Language {
    (lookup(language).language_fn)()
}

/// Look up the versioned adapter for a language.
pub fn adapter(language: Language) -> Result<&'static LanguageAdapter, UnsupportedLanguage> {
    Ok(lookup(language))
}

/// Convenience parse for tests and tools.
pub fn parse(language: Language, source: &[u8]) -> Result<tree_sitter::Tree, ParseError> {
    lookup(language).parse(source)
}

/// Convenience extraction for tests and tools.
pub fn extract(language: Language, tree: &tree_sitter::Tree, source: &[u8]) -> Vec<CodeSymbol> {
    lookup(language).extract(tree, source)
}

fn lookup(language: Language) -> &'static LanguageAdapter {
    adapters::ALL
        .iter()
        .find(|a| a.language == language)
        .expect("every supported language has an adapter")
}

/// Error returned when a language id has no registered adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedLanguage(pub String);

impl std::fmt::Display for UnsupportedLanguage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unsupported language: {}", self.0)
    }
}

impl std::error::Error for UnsupportedLanguage {}

fn collect_diagnostics(root: Node) -> Vec<ParseDiagnostic> {
    let mut out = Vec::new();
    collect_diagnostics_inner(root, &mut out);
    out
}

fn collect_diagnostics_inner(node: Node, out: &mut Vec<ParseDiagnostic>) {
    if out.len() >= MAX_DIAGNOSTICS {
        return;
    }
    if node.is_error() || node.is_missing() {
        out.push(ParseDiagnostic {
            node_type: node.kind().to_string(),
            start_byte: node.start_byte(),
            end_byte: node.end_byte(),
        });
    }
    let mut cursor = node.walk();
    let children: Vec<Node> = node.children(&mut cursor).collect();
    for child in children {
        collect_diagnostics_inner(child, out);
        if out.len() >= MAX_DIAGNOSTICS {
            return;
        }
    }
}
