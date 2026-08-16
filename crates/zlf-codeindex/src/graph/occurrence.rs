//! Occurrence extraction: call sites and inheritance bases per language.

use crate::extract::range_of;
use crate::graph::model::EdgeKind;
use crate::language::Language;
use crate::parse::registry;
use crate::symbol::SourceRange;
use crate::tree_sitter::Node;

/// One call-site rule: node type + field holding the callee expression.
pub struct CallRule {
    pub node_type: &'static str,
    pub function_field: &'static str,
}

/// How base class names are located for an inheritance rule.
#[derive(Debug, Clone, Copy)]
pub enum BaseStrategy {
    /// A named field (single type or comma-separated class list).
    Field(&'static str),
    /// The `argument_list` child of a class declaration (Python bases).
    ArgumentList,
}

/// One inheritance rule.
pub struct BaseRule {
    pub node_type: &'static str,
    pub strategy: BaseStrategy,
    pub implements: bool,
}

/// A single evidence occurrence (call, extends, implements).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    pub kind: EdgeKind,
    /// Simple name of the target (last identifier segment).
    pub name: String,
    pub range: SourceRange,
    pub extraction_rule: String,
}

/// Extract call/inheritance occurrences for a language source buffer.
/// Parsing failures degrade to no occurrences (syntax-only baseline).
pub fn extract_occurrences(language: Language, source: &[u8]) -> Vec<Occurrence> {
    let Ok(tree) = registry::parse(language, source) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        collect_calls(node, language, source, &mut out);
        collect_bases(node, language, source, &mut out);
        let mut cursor = node.walk();
        let children: Vec<Node> = node.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
    out
}

fn collect_calls(node: Node, language: Language, source: &[u8], out: &mut Vec<Occurrence>) {
    let Some(rule) = call_rules(language)
        .iter()
        .find(|r| r.node_type == node.kind())
    else {
        return;
    };
    let Some(name) = callee_name(node, source, rule.function_field) else {
        return;
    };
    out.push(Occurrence {
        kind: EdgeKind::Calls,
        name,
        range: range_of(node),
        extraction_rule: node.kind().to_string(),
    });
}

fn collect_bases(node: Node, language: Language, source: &[u8], out: &mut Vec<Occurrence>) {
    let Some(rule) = base_rules(language)
        .iter()
        .find(|r| r.node_type == node.kind())
    else {
        return;
    };
    for base in base_names(node, source, rule) {
        out.push(Occurrence {
            kind: if rule.implements {
                EdgeKind::Implements
            } else {
                EdgeKind::Extends
            },
            name: base,
            range: range_of(node),
            extraction_rule: node.kind().to_string(),
        });
    }
}

fn callee_name(node: Node, source: &[u8], field: &str) -> Option<String> {
    let callee = node
        .child_by_field_name(field)
        .or_else(|| first_callee_child(node))?;
    let text = callee.utf8_text(source).ok()?;
    Some(clean_identifier(text))
}

fn first_callee_child(node: Node) -> Option<Node> {
    let mut cursor = node.walk();
    let children: Vec<Node> = node.children(&mut cursor).collect();
    children.into_iter().find(|c| {
        matches!(
            c.kind(),
            "identifier" | "attribute" | "expression" | "field_expression"
        )
    })
}

fn base_names(node: Node, source: &[u8], rule: &BaseRule) -> Vec<String> {
    let mut out = Vec::new();
    match rule.strategy {
        BaseStrategy::Field(field) => {
            if let Some(field_node) = node.child_by_field_name(field) {
                collect_names(field_node, source, &mut out);
            }
        }
        BaseStrategy::ArgumentList => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if child.kind() == "argument_list" {
                    collect_identifiers(child, source, &mut out);
                }
            }
        }
    }
    out
}

fn collect_names(node: Node, source: &[u8], out: &mut Vec<String>) {
    let text = node.utf8_text(source).unwrap_or("");
    for part in text.split(',') {
        let name = clean_identifier(part);
        if !name.is_empty() {
            out.push(name);
        }
    }
}

fn collect_identifiers(node: Node, source: &[u8], out: &mut Vec<String>) {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if matches!(n.kind(), "identifier" | "type_identifier") {
            if let Ok(text) = n.utf8_text(source) {
                let name = clean_identifier(text);
                if !name.is_empty() {
                    out.push(name);
                }
            }
        }
        let mut cursor = n.walk();
        let children: Vec<Node> = n.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
}

/// Last non-empty `.`/`::`-separated identifier segment, cleaned.
fn clean_identifier(raw: &str) -> String {
    raw.trim()
        .split(['.', ':'])
        .filter(|s| !s.is_empty())
        .next_back()
        .unwrap_or("")
        .trim_end_matches("()")
        .to_string()
}

fn call_rules(language: Language) -> &'static [CallRule] {
    match language {
        Language::Java => &[CallRule {
            node_type: "method_invocation",
            function_field: "name",
        }],
        Language::Python => &[CallRule {
            node_type: "call",
            function_field: "function",
        }],
        _ => &[CallRule {
            node_type: "call_expression",
            function_field: "function",
        }],
    }
}

fn base_rules(language: Language) -> &'static [BaseRule] {
    match language {
        Language::Python => &[BaseRule {
            node_type: "class_definition",
            strategy: BaseStrategy::ArgumentList,
            implements: false,
        }],
        Language::Java => &[
            BaseRule {
                node_type: "class_declaration",
                strategy: BaseStrategy::Field("superclass"),
                implements: false,
            },
            BaseRule {
                node_type: "class_declaration",
                strategy: BaseStrategy::Field("interfaces"),
                implements: true,
            },
        ],
        Language::JavaScript | Language::TypeScript => &[BaseRule {
            node_type: "class_declaration",
            strategy: BaseStrategy::Field("superclass"),
            implements: false,
        }],
        _ => &[],
    }
}
