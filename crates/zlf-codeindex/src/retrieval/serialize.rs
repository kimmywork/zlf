//! JSON serialization helpers for code-query results (with symbol metadata).

use super::symbol_meta;
use super::Exhaustion;
use crate::retrieval::ast::QueryResult;
use crate::retrieval::search::Hit;
use serde_json::{json, Value};
use zlf_storage::Storage;

pub fn search_json(result: QueryResult<Hit>) -> Value {
    json!({
        "op": "search",
        "answers": result.answers.iter().map(|h| json!({
            "symbol_id": h.symbol_id, "score": h.score,
            "name": h.name, "kind": h.kind, "language": h.language, "path": h.path,
            "qualified_name": h.qualified_name,
        })).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    })
}

pub fn reach_json(op: &str, result: QueryResult<String>, storage: &Storage) -> Value {
    let meta = symbol_meta::SymbolMeta::lookup_many(storage, &result.answers);
    let meta_map: std::collections::HashMap<&str, &symbol_meta::SymbolMeta> =
        meta.iter().map(|m| (m.symbol_id.as_str(), m)).collect();
    json!({
        "op": op,
        "answers": result.answers.iter().map(|id| {
            if let Some(m) = meta_map.get(id.as_str()) {
                json!({"symbol_id": m.symbol_id, "node_label": m.node_label, "name": m.name, "kind": m.kind, "language": m.language, "path": m.path, "qualified_name": m.qualified_name})
            } else {
                json!({"symbol_id": id})
            }
        }).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    })
}

pub fn path_json(result: QueryResult<Vec<String>>, storage: &Storage) -> Value {
    let all_ids: Vec<String> = result
        .answers
        .iter()
        .flatten()
        .cloned()
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let sym_meta = sym_meta_fn(storage, &all_ids);
    json!({
        "op": "path",
        "answers": result.answers.iter().map(|p| json!({
            "path": p.iter().map(|id| sym_meta(id)).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    })
}

pub fn cycle_json(result: QueryResult<Vec<String>>, storage: &Storage) -> Value {
    let all_ids: Vec<String> = result
        .answers
        .iter()
        .flatten()
        .cloned()
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let sym_meta = sym_meta_fn(storage, &all_ids);
    json!({
        "op": "cycle",
        "answers": result.answers.iter().map(|c| json!({
            "cycle": c.iter().map(|id| sym_meta(id)).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    })
}

pub fn expand_json(
    retrieval: &super::CodeRetrieval<'_>,
    symbols: &[String],
    edge_kinds: &[String],
    budgets: super::ast::CodeBudgets,
    storage: &Storage,
) -> Value {
    let kinds: Vec<&str> = edge_kinds.iter().map(String::as_str).collect();
    reach_json(
        "expand",
        retrieval.expand(symbols, &kinds, budgets),
        storage,
    )
}

fn sym_meta_fn<'a>(storage: &'a Storage, ids: &[String]) -> impl Fn(&str) -> Value + 'a {
    let meta = symbol_meta::SymbolMeta::lookup_many(storage, ids);
    let meta_map: std::collections::HashMap<String, symbol_meta::SymbolMeta> =
        meta.into_iter().map(|m| (m.symbol_id.clone(), m)).collect();
    move |id: &str| -> Value {
        if let Some(m) = meta_map.get(id) {
            json!({"symbol_id": m.symbol_id, "node_label": m.node_label, "name": m.name, "kind": m.kind, "language": m.language, "path": m.path, "qualified_name": m.qualified_name})
        } else {
            json!({"symbol_id": id})
        }
    }
}

pub fn exhaustion_json(exhausted: &[Exhaustion]) -> Vec<Value> {
    exhausted.iter().map(|e| json!(e.as_str())).collect()
}
