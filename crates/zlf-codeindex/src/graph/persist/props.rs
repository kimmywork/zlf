//! Property helpers for canonical graph node/edge records.

use super::{err, GResult, GraphStats, OWNED_BY};
use crate::graph::model::{
    Certainty, CodeEdge, CodeNodeRecord, EdgeKind, EvidenceRecord, FileGraph, LABEL_EXTERNAL,
    LABEL_FILE, LABEL_MODULE, LABEL_SYMBOL,
};
use crate::symbol::SourceRange;
use std::collections::{HashMap, HashSet};
use zlf_core::{Edge, Node, Value};
use zlf_storage::Storage;

/// Write an occurrence edge if its identity is not yet present.
pub(super) fn create_edge_if_absent(storage: &Storage, edge: &CodeEdge) -> GResult<GraphStats> {
    if storage.get_edge(&edge.id).map_err(err)?.is_some() {
        return Ok(GraphStats {
            edges_skipped: 1,
            ..Default::default()
        });
    }
    ensure_endpoint(storage, &edge.source)?;
    ensure_endpoint(storage, &edge.target)?;
    storage
        .create_edge(Edge::with_id(
            edge.id.clone(),
            edge.kind.edge_type().to_string(),
            edge.source.clone(),
            edge.target.clone(),
            edge_props(edge),
        ))
        .map_err(err)?;
    Ok(GraphStats {
        edges_written: 1,
        ..Default::default()
    })
}

fn ensure_endpoint(storage: &Storage, id: &str) -> GResult<()> {
    if storage.get_node(id).map_err(err)?.is_some() {
        return Ok(());
    }
    // Fallback: an external node for an id not listed by any file.
    let labels = vec![LABEL_EXTERNAL.to_string()];
    let props = vec![("name".into(), Value::String(String::new()))]
        .into_iter()
        .collect();
    storage
        .create_node(Node::with_id(id.to_string(), labels, props))
        .map_err(err)?;
    Ok(())
}

pub(super) fn file_node(file: &crate::graph::model::FileRecord) -> CodeNodeRecord {
    CodeNodeRecord::new(file.id.clone(), vec![LABEL_FILE.to_string()])
        .with("rel_path", &file.rel_path)
        .with("repo_id", &file.repo_id)
        .with("language", file.language.map(|l| l.name()).unwrap_or(""))
        .with("fingerprint", &file.fingerprint)
        .with("revision", &file.revision.to_string())
        .with(OWNED_BY, &file.id)
}

pub(super) fn module_node(file: &FileGraph) -> CodeNodeRecord {
    let name = crate::path_stem(&file.file.rel_path);
    CodeNodeRecord::new(file.module_id.clone(), vec![LABEL_MODULE.to_string()])
        .with("name", &name)
        .with("file_id", &file.file.id)
        .with(OWNED_BY, &file.file.id)
}

pub(super) fn symbol_node(sym: &crate::graph::model::SymbolRecord) -> CodeNodeRecord {
    CodeNodeRecord::new(sym.id.clone(), vec![LABEL_SYMBOL.to_string()])
        .with("simple_name", &sym.simple_name)
        .with("qualified_name", &sym.qualified_name)
        .with("kind", sym.kind.name())
        .with("signature", &sym.signature)
        .with("file_id", &sym.file_id)
        .with("overload_index", &sym.overload_index.to_string())
        .with(OWNED_BY, &sym.file_id)
}

pub(super) fn edge_props(edge: &CodeEdge) -> HashMap<String, Value> {
    let mut props = HashMap::new();
    if let Some(range) = &edge.range {
        props.insert("range".into(), range_value(range));
    }
    props.insert(
        "certainty".into(),
        Value::String(edge.certainty.as_str().into()),
    );
    props.insert("provider".into(), Value::String(edge.provider.clone()));
    props.insert(
        "provider_version".into(),
        Value::String(edge.provider_version.clone()),
    );
    if let Some(rule) = &edge.extraction_rule {
        props.insert("extraction_rule".into(), Value::String(rule.clone()));
    }
    props.insert("history".into(), history_value(&edge.history));
    if !edge.owner.is_empty() {
        props.insert(OWNED_BY.into(), Value::String(edge.owner.clone()));
    }
    props
}

pub(super) fn range_value(range: &SourceRange) -> Value {
    let mut map = HashMap::new();
    map.insert("start_byte".into(), Value::Number(range.start.byte as f64));
    map.insert("end_byte".into(), Value::Number(range.end.byte as f64));
    map.insert("start_line".into(), Value::Number(range.start.line as f64));
    map.insert(
        "start_column".into(),
        Value::Number(range.start.column as f64),
    );
    map.insert("end_line".into(), Value::Number(range.end.line as f64));
    map.insert("end_column".into(), Value::Number(range.end.column as f64));
    Value::Object(map)
}

pub(super) fn history_value(history: &[EvidenceRecord]) -> Value {
    Value::Array(
        history
            .iter()
            .map(|h| {
                let mut map = HashMap::new();
                map.insert(
                    "certainty".into(),
                    Value::String(h.certainty.as_str().into()),
                );
                map.insert("provider".into(), Value::String(h.provider.clone()));
                map.insert(
                    "provider_version".into(),
                    Value::String(h.provider_version.clone()),
                );
                Value::Object(map)
            })
            .collect(),
    )
}

pub(super) fn string_props(pairs: &[(String, String)]) -> HashMap<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.clone(), Value::String(v.clone())))
        .collect()
}

pub(super) fn properties_equal(
    existing: &HashMap<String, Value>,
    want: &HashMap<String, Value>,
) -> bool {
    existing == want
}

pub(super) fn owned_by_any(props: &HashMap<String, Value>, ids: &HashSet<&str>) -> bool {
    props
        .get(OWNED_BY)
        .and_then(|v| v.as_string())
        .map(|s| ids.contains(s))
        .unwrap_or(false)
}

pub(super) fn string_prop(props: &HashMap<String, Value>, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| v.as_string())
        .unwrap_or("")
        .to_string()
}

pub(super) fn certainty_of(props: &HashMap<String, Value>) -> Certainty {
    parse_certainty(&string_prop(props, "certainty"))
}

pub(super) fn history_of(props: &HashMap<String, Value>) -> Vec<EvidenceRecord> {
    let mut out = Vec::new();
    let Some(Value::Array(items)) = props.get("history") else {
        return out;
    };
    for item in items {
        if let Value::Object(map) = item {
            out.push(EvidenceRecord {
                certainty: parse_certainty(&string_prop(map, "certainty")),
                provider: string_prop(map, "provider"),
                provider_version: string_prop(map, "provider_version"),
            });
        }
    }
    out
}

/// Deduplicated `(source, kind, target, count)` rows from occurrence edges.
pub(super) fn adjacency_rows(storage: &Storage) -> GResult<Vec<(String, String, String, usize)>> {
    let kinds = [
        EdgeKind::Calls,
        EdgeKind::References,
        EdgeKind::Imports,
        EdgeKind::Extends,
        EdgeKind::Implements,
        EdgeKind::Links,
    ];
    let mut counts: std::collections::BTreeMap<(String, String, String), usize> =
        std::collections::BTreeMap::new();
    for kind in kinds {
        for edge in storage.get_edges_by_type(kind.edge_type()).map_err(err)? {
            let key = (edge.source, kind.as_str().to_string(), edge.target);
            *counts.entry(key).or_insert(0) += 1;
        }
    }
    Ok(counts
        .into_iter()
        .map(|((s, k, t), c)| (s, k, t, c))
        .collect())
}

fn parse_certainty(s: &str) -> Certainty {
    match s {
        "resolved" => Certainty::Resolved,
        "specified" => Certainty::Specified,
        "declared" => Certainty::Declared,
        "inferred" => Certainty::Inferred,
        _ => Certainty::Unresolved,
    }
}
