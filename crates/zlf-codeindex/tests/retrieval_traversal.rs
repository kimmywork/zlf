//! Bounded traversal: caller/callee sets, shortest simple paths, Top-N
//! deterministic ordering, cycles, contract-edge opt-in, and exhaustion.

use std::path::Path;
use zlf_codeindex::graph::contract::{ContractManifest, ContractMapping};
use zlf_codeindex::{CodeBudgets, CodeGraph, CodeRetrieval, FileRef, IndexLifecycle, Language};

fn build(dir: &std::path::Path, files: &[(&str, &str)]) -> CodeGraph {
    let mut life = IndexLifecycle::open(dir.join("index")).unwrap();
    for (rel, src) in files {
        let f = FileRef {
            rel_path: Path::new(rel).to_path_buf(),
            language: Some(Language::Python),
            size_bytes: 0,
        };
        life.import_file(&f, src.as_bytes(), &[]).unwrap();
    }
    let graph = CodeGraph::open(dir).unwrap();
    graph.sync("repo", &life).unwrap();
    graph
}

fn symbol_id(graph: &CodeGraph, name: &str) -> String {
    graph
        .storage()
        .get_nodes_by_label("code_symbol")
        .unwrap()
        .into_iter()
        .find_map(|n| {
            let matches = n
                .get_property("simple_name")
                .and_then(|v| v.as_string())
                .map(|s| s == name)
                .unwrap_or(false);
            if matches {
                Some(n.id)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("symbol {name} not found"))
}

#[test]
fn caller_and_callee_reachability() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(
        dir.path(),
        &[(
            "main.py",
            "def a():\n    pass\n\ndef b():\n    a()\n\ndef c():\n    b()\n",
        )],
    );
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();
    let (a, c) = (symbol_id(&graph, "a"), symbol_id(&graph, "c"));

    let callers = retrieval.callers(&a, CodeBudgets::default()).answers;
    assert_eq!(callers.len(), 2, "b and c transitively call a");
    assert!(callers.contains(&symbol_id(&graph, "b")));
    assert!(callers.contains(&c));

    let callees = retrieval.callees(&c, CodeBudgets::default()).answers;
    assert_eq!(callees.len(), 2, "c calls b which calls a");
    assert!(callees.contains(&symbol_id(&graph, "b")));
    assert!(callees.contains(&a));
}

#[test]
fn shortest_paths_top_n_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(
        dir.path(),
        &[(
            "main.py",
            "def end():\n    pass\n\ndef m1():\n    end()\n\ndef m2():\n    end()\n\ndef start():\n    m1()\n    m2()\n",
        )],
    );
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();
    let start = symbol_id(&graph, "start");
    let end = symbol_id(&graph, "end");
    let m1 = symbol_id(&graph, "m1");
    let m2 = symbol_id(&graph, "m2");

    let paths = retrieval
        .paths(&start, &end, 8, CodeBudgets::default(), false)
        .answers;
    assert_eq!(paths.len(), 2);
    assert_eq!(
        paths[0],
        vec![start.clone(), m1.clone(), end.clone()],
        "lexicographically first shortest path"
    );
    assert_eq!(paths[1], vec![start.clone(), m2.clone(), end.clone()]);

    // Top-N truncates deterministically.
    let paths = retrieval
        .paths(&start, &end, 1, CodeBudgets::default(), false)
        .answers;
    assert_eq!(paths.len(), 1);
    assert_eq!(paths[0], vec![start, m1, end]);
}

#[test]
fn cycles_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(
        dir.path(),
        &[("main.py", "def x():\n    y()\n\ndef y():\n    x()\n")],
    );
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();
    let x = symbol_id(&graph, "x");
    let y = symbol_id(&graph, "y");

    let cycles = retrieval.cycles(&x, CodeBudgets::default()).answers;
    assert_eq!(cycles.len(), 1, "one simple cycle containing x");
    assert_eq!(cycles[0], vec![x, y]);
}

#[test]
fn depth_budget_exhaustion_is_explicit() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(
        dir.path(),
        &[("main.py", "def a():\n    pass\n\ndef b():\n    a()\n")],
    );
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();
    let a = symbol_id(&graph, "a");

    let result = retrieval.callers(
        &a,
        CodeBudgets {
            depth: 0,
            ..Default::default()
        },
    );
    assert_eq!(result.answers.len(), 0, "depth 0 visits nothing");
    assert!(
        result.exhausted.contains(&zlf_codeindex::Exhaustion::Depth),
        "depth exhaustion explicit"
    );
}

#[allow(clippy::too_many_lines)]
#[test]
fn contract_edges_are_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path().join("index")).unwrap();
    for (rel, src) in [
        ("client.py", "def api_call():\n    pass\n"),
        ("server.py", "def handle():\n    pass\n"),
    ] {
        let f = FileRef {
            rel_path: Path::new(rel).to_path_buf(),
            language: Some(Language::Python),
            size_bytes: 0,
        };
        life.import_file(&f, src.as_bytes(), &[]).unwrap();
    }
    let graph = CodeGraph::open(dir.path()).unwrap();
    graph.sync("repoA", &life).unwrap();
    graph
        .resolve_contracts(&ContractManifest {
            version: "1".to_string(),
            mappings: vec![ContractMapping {
                contract: "acme-api".to_string(),
                kind: "http-op".to_string(),
                clients: vec!["api_call".to_string()],
                implementations: vec!["handle".to_string()],
            }],
        })
        .unwrap();
    graph.rebuild_adjacency().unwrap();
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();
    let client = symbol_id(&graph, "api_call");
    let server = symbol_id(&graph, "handle");

    let default = retrieval
        .paths(&client, &server, 8, CodeBudgets::default(), false)
        .answers;
    assert!(default.is_empty(), "contract links excluded by default");

    let opted = retrieval
        .paths(&client, &server, 8, CodeBudgets::default(), true)
        .answers;
    assert_eq!(opted.len(), 1, "contract links traversed when opted in");
    assert_eq!(opted[0].len(), 3, "client -> contract -> implementation");
}

#[test]
fn expand_returns_adjacent_symbols() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(
        dir.path(),
        &[("main.py", "def a():\n    pass\n\ndef b():\n    a()\n")],
    );
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();
    let b = symbol_id(&graph, "b");

    let expanded = retrieval.expand(&[b], &[], CodeBudgets::default()).answers;
    assert!(expanded.contains(&symbol_id(&graph, "a")), "b expands to a");
}
