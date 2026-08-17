//! Symbol metadata resolution: look up human-readable metadata for symbol ids.

use zlf_storage::Storage;

/// Human-readable metadata for a symbol node.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SymbolMeta {
    pub symbol_id: String,
    pub name: String,
    pub kind: String,
    pub language: String,
    pub path: String,
    pub qualified_name: String,
}

impl SymbolMeta {
    /// Look up a single symbol's metadata from storage.
    pub fn lookup(storage: &Storage, symbol_id: &str) -> Option<Self> {
        let node = storage.get_node(symbol_id).ok()??;
        let props = |key: &str| {
            node.get_property(key)
                .and_then(|v| v.as_string())
                .unwrap_or("")
                .to_string()
        };
        let path_from_file = |file_id: &str| -> String {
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
        };
        let file_id = props("file_id");
        Some(SymbolMeta {
            symbol_id: symbol_id.to_string(),
            name: props("simple_name"),
            kind: props("kind"),
            language: props("language"),
            path: path_from_file(&file_id),
            qualified_name: props("qualified_name"),
        })
    }

    /// Look up multiple symbols in a single pass (dedup by id).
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
}
