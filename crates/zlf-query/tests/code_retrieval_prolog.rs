//! Stage-3 code-retrieval through zlf-Prolog predicates and the shared JSON
//! AST: equivalence, budgets/exhaustion, ordinary fact joins, and the
//! disabled-vector typed error.

use std::path::Path;
use zlf_codeindex::{CodeGraph, CodeRetrieval, FileRef, IndexLifecycle, Language};
use zlf_query::ZlfDatabase;

const SRC: &str = "def helper():\n    pass\n\ndef main():\n    helper()\n";

fn build_graph(dir: &std::path::Path, src: &str) {
    let mut life = IndexLifecycle::open(dir.join("index")).unwrap();
    let f = FileRef {
        rel_path: Path::new("main.py").to_path_buf(),
        language: Some(Language::Python),
        size_bytes: 0,
    };
    life.import_file(&f, src.as_bytes(), &[]).unwrap();
    let graph = CodeGraph::open(dir).unwrap();
    graph.sync("repo", &life).unwrap();
    drop(graph);
    drop(life);
}

#[test]
fn code_search_and_traversal_predicates() {
    let dir = tempfile::tempdir().unwrap();
    build_graph(dir.path(), SRC);
    let db = ZlfDatabase::open_existing(dir.path()).unwrap();

    let rows = db
        .query_prolog("? code_search(\"helper\", 10, S).")
        .unwrap();
    assert_eq!(rows.len(), 1, "boundary-subtoken search hit");
    let helper = rows[0]["S"].as_str().unwrap().to_string();
    assert!(helper.starts_with("code:symbol:"));

    let rows = db
        .query_prolog("? code_search(\"main\", 10, S), code_callees(S, C).")
        .unwrap();
    assert_eq!(rows.len(), 1, "join over search + reachability");
    assert_eq!(rows[0]["C"].as_str().unwrap(), helper.as_str());

    let rows = db
        .query_prolog(
            "? code_search(\"main\", 10, S), code_search(\"helper\", 10, T), code_path(S, T, P, R).",
        )
        .unwrap();
    assert_eq!(rows.len(), 1, "one shortest path");
    let path = rows[0]["P"].as_array().unwrap();
    assert_eq!(path.len(), 2, "main -> helper");
    assert_eq!(rows[0]["R"].as_i64(), Some(1), "rank 1");

    // Status arg reports ok when budgets hold.
    let rows = db
        .query_prolog("? code_search(\"main\", 10, S), code_callees(S, C, 32, Status).")
        .unwrap();
    assert_eq!(rows[0]["Status"].as_str().unwrap(), "ok");
}

#[test]
fn exhaustion_is_explicit_through_predicates() {
    let dir = tempfile::tempdir().unwrap();
    // a <- b <- c chain: depth 1 finds b but cannot expand to c.
    build_graph(
        dir.path(),
        "def a():\n    pass\n\ndef b():\n    a()\n\ndef c():\n    b()\n",
    );
    let db = ZlfDatabase::open_existing(dir.path()).unwrap();

    let rows = db
        .query_prolog("? code_search(\"a\", 10, S), code_callers(S, C, 1, Status).")
        .unwrap();
    assert_eq!(rows.len(), 1, "b is reachable at depth 1");
    assert!(
        rows[0]["Status"].to_string().contains("exhausted"),
        "depth exhaustion surfaced: {}",
        rows[0]["Status"]
    );
}

#[test]
fn json_and_prolog_compile_to_the_same_ast() {
    let dir = tempfile::tempdir().unwrap();
    build_graph(dir.path(), SRC);

    // JSON path (graph open), then Prolog path (graph dropped, DB open).
    let json_callees = {
        let graph = CodeGraph::open(dir.path()).unwrap();
        let retrieval = CodeRetrieval::new(graph.storage()).unwrap();
        let search = retrieval
            .execute_json(r#"{"op":"search","query":"main","top_k":10}"#)
            .unwrap();
        let main_id = search["answers"][0]["symbol_id"]
            .as_str()
            .unwrap()
            .to_string();
        let callees = retrieval
            .execute_json(&format!(r#"{{"op":"callees","symbol":"{main_id}"}}"#))
            .unwrap();
        (main_id, callees)
    };

    let db = ZlfDatabase::open_existing(dir.path()).unwrap();
    let rows = db
        .query_prolog("? code_search(\"main\", 10, S), code_callees(S, C).")
        .unwrap();
    assert_eq!(rows[0]["S"].as_str().unwrap(), json_callees.0.as_str());
    assert_eq!(
        rows[0]["C"].as_str().unwrap(),
        json_callees.1["answers"][0]["symbol_id"].as_str().unwrap(),
        "Prolog and JSON produce equivalent ordered results"
    );
    assert!(json_callees.1["exhausted"].as_array().unwrap().is_empty());
}

#[test]
fn ordinary_prolog_joins_work_on_graph_facts() {
    let dir = tempfile::tempdir().unwrap();
    build_graph(dir.path(), SRC);
    let db = ZlfDatabase::open_existing(dir.path()).unwrap();

    let rows = db
        .query_prolog(
            "? code_symbol(S), prop_simple_name(S, \"main\"), code_calls(S, T), prop_simple_name(T, \"helper\").",
        )
        .unwrap();
    assert_eq!(rows.len(), 1, "direct label/property/relationship join");
}

#[test]
fn disabled_vector_returns_typed_error() {
    let dir = tempfile::tempdir().unwrap();
    build_graph(dir.path(), SRC);
    let db = ZlfDatabase::open_existing(dir.path()).unwrap();
    let err = db
        .query_prolog("? vector_similar(any, X, S).")
        .expect_err("vector disabled -> typed index-unavailable error");
    assert!(
        err.to_string().contains("vector_embedding"),
        "shared typed index error naming the index, got: {err}"
    );
}
