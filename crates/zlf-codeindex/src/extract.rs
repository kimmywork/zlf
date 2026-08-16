//! Lower a parsed tree-sitter tree into syntax-backed symbols.

use crate::parse::adapters::{NameSource, NodeRule};
use crate::symbol::{CodeSymbol, SourcePosition, SourceRange, SymbolKind};
use tree_sitter::Node;

/// Extract symbols from a parsed tree using a language rule table.
pub fn extract_symbols(
    tree: &tree_sitter::Tree,
    source: &[u8],
    rules: &[NodeRule],
) -> Vec<CodeSymbol> {
    let mut out = Vec::new();
    let mut scope: Vec<String> = Vec::new();
    visit(tree.root_node(), source, rules, &mut scope, &mut out);
    out
}

fn visit(
    node: Node,
    source: &[u8],
    rules: &[NodeRule],
    scope: &mut Vec<String>,
    out: &mut Vec<CodeSymbol>,
) {
    let mut pushed = false;
    if let Some(rule) = rules.iter().find(|r| r.node_type == node.kind()) {
        if let Some(name) = derive_name(node, source, rule.name_source) {
            let range = range_of(node);
            let enclosing_scope = scope.last().cloned();
            out.push(CodeSymbol {
                kind: rule.kind,
                name: name.clone(),
                range,
                enclosing_scope,
            });
            if is_scope_kind(rule.kind) {
                scope.push(name);
                pushed = true;
            }
        }
    }

    let mut cursor = node.walk();
    let children: Vec<Node> = node.children(&mut cursor).collect();
    for child in children {
        visit(child, source, rules, scope, out);
    }

    if pushed {
        scope.pop();
    }
}

fn is_scope_kind(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Module | SymbolKind::Type | SymbolKind::Function | SymbolKind::Method
    )
}

pub(crate) fn range_of(node: Node) -> SourceRange {
    let s = node.start_position();
    let e = node.end_position();
    SourceRange {
        start: SourcePosition {
            byte: node.start_byte(),
            line: s.row + 1,
            column: s.column + 1,
        },
        end: SourcePosition {
            byte: node.end_byte(),
            line: e.row + 1,
            column: e.column + 1,
        },
    }
}

fn derive_name(node: Node, source: &[u8], ns: NameSource) -> Option<String> {
    let raw: Option<&str> = match ns {
        NameSource::Field(field) => node
            .child_by_field_name(field)
            .and_then(|n| n.utf8_text(source).ok()),
        NameSource::FieldPath(fields) => {
            let mut cur = node;
            for field in fields {
                cur = cur.child_by_field_name(field)?;
            }
            cur.utf8_text(source).ok()
        }
        NameSource::FirstIdentifier => first_identifier(node, source),
        NameSource::ChildText(kind) => {
            let mut cursor = node.walk();
            let direct = node
                .children(&mut cursor)
                .find(|c| c.kind() == kind)
                .and_then(|c| c.utf8_text(source).ok());
            direct.or_else(|| node.utf8_text(source).ok())
        }
        NameSource::Whole => node.utf8_text(source).ok(),
    };
    raw.map(clean_name).filter(|s| !s.is_empty())
}

fn clean_name(raw: &str) -> String {
    let mut s = raw.trim().trim_end_matches(';').trim().to_string();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 {
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        let quoted = (first == b'"' && last == b'"')
            || (first == b'\'' && last == b'\'')
            || (first == b'`' && last == b'`');
        if quoted {
            s = s[1..s.len() - 1].to_string();
        }
    }
    s
}

fn first_identifier<'src>(node: Node<'_>, source: &'src [u8]) -> Option<&'src str> {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if is_identifier_kind(n.kind()) {
            if let Ok(text) = n.utf8_text(source) {
                return Some(text);
            }
        }
        let mut cursor = n.walk();
        let children: Vec<Node> = n.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
    None
}

fn is_identifier_kind(kind: &str) -> bool {
    kind == "identifier"
        || kind == "type_identifier"
        || kind == "field_identifier"
        || kind == "property_identifier"
        || kind == "shorthand_property_identifier"
        || kind == "simple_identifier"
        || kind == "declaration_identifier"
        || kind == "name_identifier"
}
