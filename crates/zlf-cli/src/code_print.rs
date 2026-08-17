use zlf_codeindex::graph::CodeGraph;
use zlf_codeindex::retrieval::symbol_meta::SymbolMeta;
use zlf_codeindex::QueryResult;

pub fn print_search(result: &QueryResult<zlf_codeindex::retrieval::search::Hit>) {
    print_result(serde_json::json!({
        "op": "search",
        "answers": result.answers.iter().map(|h| serde_json::json!({
            "symbol_id": h.symbol_id, "score": h.score,
            "name": h.name, "kind": h.kind, "language": h.language, "path": h.path,
            "qualified_name": h.qualified_name,
        })).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
}

pub(crate) fn print_reach(op: &str, result: &QueryResult<String>, graph: &CodeGraph) {
    let meta = SymbolMeta::lookup_many(graph.storage(), &result.answers);
    let meta_map: std::collections::HashMap<&str, &SymbolMeta> =
        meta.iter().map(|m| (m.symbol_id.as_str(), m)).collect();
    print_result(serde_json::json!({
        "op": op,
        "answers": result.answers.iter().map(|id| {
            if let Some(m) = meta_map.get(id.as_str()) {
                serde_json::json!({"symbol_id": m.symbol_id, "node_label": m.node_label, "name": m.name, "kind": m.kind, "language": m.language, "path": m.path, "qualified_name": m.qualified_name})
            } else {
                serde_json::json!({"symbol_id": id})
            }
        }).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
}

pub(crate) fn print_paths(result: &QueryResult<Vec<String>>, graph: &CodeGraph) {
    let all_ids: std::collections::HashSet<String> =
        result.answers.iter().flatten().cloned().collect();
    let all_ids: Vec<String> = all_ids.into_iter().collect();
    let meta = SymbolMeta::lookup_many(graph.storage(), &all_ids);
    let meta_map: std::collections::HashMap<&str, &SymbolMeta> =
        meta.iter().map(|m| (m.symbol_id.as_str(), m)).collect();
    let sym_meta = |id: &str| -> serde_json::Value {
        if let Some(m) = meta_map.get(id) {
            serde_json::json!({"symbol_id": m.symbol_id, "node_label": m.node_label, "name": m.name, "kind": m.kind, "language": m.language, "path": m.path, "qualified_name": m.qualified_name})
        } else {
            serde_json::json!({"symbol_id": id})
        }
    };
    print_result(serde_json::json!({
        "op": "path",
        "answers": result.answers.iter().map(|p| serde_json::json!({"path": p.iter().map(|id| sym_meta(id)).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
}

pub(crate) fn print_cycles(result: &QueryResult<Vec<String>>, graph: &CodeGraph) {
    let all_ids: std::collections::HashSet<String> =
        result.answers.iter().flatten().cloned().collect();
    let all_ids: Vec<String> = all_ids.into_iter().collect();
    let meta = SymbolMeta::lookup_many(graph.storage(), &all_ids);
    let meta_map: std::collections::HashMap<&str, &SymbolMeta> =
        meta.iter().map(|m| (m.symbol_id.as_str(), m)).collect();
    let sym_meta = |id: &str| -> serde_json::Value {
        if let Some(m) = meta_map.get(id) {
            serde_json::json!({"symbol_id": m.symbol_id, "node_label": m.node_label, "name": m.name, "kind": m.kind, "language": m.language, "path": m.path, "qualified_name": m.qualified_name})
        } else {
            serde_json::json!({"symbol_id": id})
        }
    };
    print_result(serde_json::json!({
        "op": "cycle",
        "answers": result.answers.iter().map(|c| serde_json::json!({"cycle": c.iter().map(|id| sym_meta(id)).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "exhausted": exhaustion_json(&result.exhausted),
    }));
}

pub(crate) fn print_result(value: serde_json::Value) {
    println!("{}", serde_json::to_string_pretty(&value).unwrap());
}

pub(crate) fn exhaustion_json(exhausted: &[zlf_codeindex::Exhaustion]) -> Vec<serde_json::Value> {
    exhausted
        .iter()
        .map(|e| serde_json::json!(e.as_str()))
        .collect()
}
