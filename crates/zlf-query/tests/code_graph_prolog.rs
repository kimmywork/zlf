//! Code-graph fixtures verified through ordinary zlf-Prolog queries: label
//! shortcuts, edge-type shortcuts, property shortcuts, and a bounded
//! reachability traversal over the deduplicated adjacency projection.

use std::path::Path;
use zlf_codeindex::{CodeGraph, FileRef, IndexLifecycle, Language};
use zlf_query::ZlfDatabase;

const REPO: &str = "demo-repo";

fn build_graph(dir: &std::path::Path, src: &str) {
    let mut life = IndexLifecycle::open(dir.join("index")).unwrap();
    let f = FileRef {
        rel_path: Path::new("calc.py").to_path_buf(),
        language: Some(Language::Python),
        size_bytes: 0,
    };
    life.import_file(&f, src.as_bytes(), &[]).unwrap();
    let graph = CodeGraph::open(dir).unwrap();
    let stats = graph.sync(REPO, &life).unwrap();
    assert!(stats.added >= 1, "file ingested");
    graph.rebuild_adjacency().unwrap();
    // Drop the graph (and lifecycle) so RocksDB releases its lock before the
    // query database opens the same storage directory.
    drop(graph);
    drop(life);
}

#[test]
fn code_graph_facts_are_queryable_via_prolog() {
    let dir = tempfile::tempdir().unwrap();
    build_graph(
        dir.path(),
        "def helper():\n    pass\n\ndef main():\n    helper()\n    helper()\n",
    );

    let db = ZlfDatabase::open_existing(dir.path()).unwrap();

    // Label shortcut: every definition is a code_symbol.
    let rows = db.query_prolog("? code_symbol(X).").unwrap();
    assert_eq!(rows.len(), 2, "helper + main definitions");

    // Property shortcut: find the symbol by simple name (double-quoted:
    // stored property values are string terms, string-strict unification).
    let rows = db.query_prolog("? prop_simple_name(X, \"main\").").unwrap();
    assert_eq!(rows.len(), 1);
    let main_id = rows[0]["X"].as_str().unwrap().to_string();

    // Edge-type shortcut: the pair is reported once (answer-set semantics
    // deduplicate identical ground answers)...
    let rows = db.query_prolog("? code_calls(A, B).").unwrap();
    assert_eq!(rows.len(), 1, "deduplicated pair via code_calls/2");
    assert_eq!(rows[0]["A"].as_str().unwrap(), main_id.as_str());

    // ...while occurrence edges remain independently traceable by id.
    let rows = db
        .query_prolog("? edge_id(A, 'code_calls', B, Id).")
        .unwrap();
    assert_eq!(rows.len(), 2, "both occurrences independently traceable");
    assert_ne!(rows[0]["Id"], rows[1]["Id"], "independent edge identities");
    assert_eq!(rows[0]["A"].as_str().unwrap(), main_id.as_str());

    // Deduplicated adjacency projection: traversal visits the pair once.
    let rows = db.query_prolog("? code_adj(A, B).").unwrap();
    assert_eq!(rows.len(), 1, "deduplicated adjacency visited once");
}

#[test]
fn bounded_traversal_over_adjacency() {
    let dir = tempfile::tempdir().unwrap();
    build_graph(
        dir.path(),
        "def a():\n    pass\n\ndef b():\n    a()\n\ndef c():\n    b()\n",
    );

    let db = ZlfDatabase::open_existing(dir.path()).unwrap();

    // c -> b -> a reachability through the deduplicated projection with an
    // explicit depth bound.
    let rows = db
        .query_prolog(
            "? code_adj(C, B), code_adj(B, A), prop_simple_name(A, \"a\"), prop_simple_name(C, \"c\").",
        )
        .unwrap();
    assert_eq!(rows.len(), 1, "bounded traversal finds c -> b -> a");
    assert_ne!(rows[0]["A"], rows[0]["C"], "distinct symbols");
}
