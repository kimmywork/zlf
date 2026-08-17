//! Symbol metadata resolution: look up human-readable metadata for symbol ids.
//!
//! Handles both `code_symbol` (rich: simple_name, kind, language, etc.) and
//! `code_external` / `code_contract` nodes (lean: `name` property only).

use zlf_core::Node;
use zlf_storage::Storage;

/// Human-readable metadata for a graph node.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SymbolMeta {
    pub symbol_id: String,
    pub node_label: String,
    pub name: String,
    pub kind: String,
    pub language: String,
    pub path: String,
    pub qualified_name: String,
}

impl SymbolMeta {
    /// Look up a single node's metadata from storage.
    pub fn lookup(storage: &Storage, id: &str) -> Option<Self> {
        let node = storage.get_node(id).ok()??;
        Some(Self::from_node(&node, storage))
    }

    /// Look up multiple nodes in a single pass (dedup by id).
    pub fn lookup_many(storage: &Storage, ids: &[String]) -> Vec<Self> {
        let mut seen = std::collections::HashSet::new();
        ids.iter()
            .filter_map(|id| {
                if seen.insert(id.clone()) {
                    Self::lookup(storage, id)
                } else {
                    None
                }
            })
            .collect()
    }

    fn from_node(node: &Node, storage: &Storage) -> Self {
        let label = primary_label(node);
        let is_ext = is_external(label);
        SymbolMeta {
            symbol_id: node.id.clone(),
            node_label: label.to_string(),
            name: node_name(node, is_ext),
            kind: node_kind(node, label, is_ext),
            language: node_prop(node, "language"),
            path: node_path(node, is_ext, storage),
            qualified_name: if is_ext {
                String::new()
            } else {
                node_prop(node, "qualified_name")
            },
        }
    }
}

fn is_external(label: &str) -> bool {
    label == crate::graph::model::LABEL_EXTERNAL || label == crate::graph::model::LABEL_CONTRACT
}

fn node_prop(node: &Node, key: &str) -> String {
    node.get_property(key)
        .and_then(|v| v.as_string())
        .unwrap_or("")
        .to_string()
}

fn node_name(node: &Node, is_ext: bool) -> String {
    if is_ext {
        node_prop(node, "name")
    } else {
        node_prop(node, "simple_name")
    }
}

fn node_kind(node: &Node, label: &str, is_ext: bool) -> String {
    if is_ext {
        label.to_string()
    } else {
        node_prop(node, "kind")
    }
}

fn node_path(node: &Node, is_ext: bool, storage: &Storage) -> String {
    if is_ext {
        String::new()
    } else {
        path_from_file(storage, &node_prop(node, "file_id"))
    }
}

fn primary_label(node: &Node) -> &str {
    node.labels.first().map(String::as_str).unwrap_or("")
}

fn path_from_file(storage: &Storage, file_id: &str) -> String {
    if file_id.is_empty() {
        return String::new();
    }
    storage
        .get_node(file_id)
        .ok()
        .flatten()
        .and_then(|f| {
            f.get_property("rel_path")
                .and_then(|v| v.as_string())
                .map(str::to_string)
        })
        .unwrap_or_default()
}
