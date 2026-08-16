//! Persistence: idempotent re-import, occurrence traceability + deduplicated
//! adjacency projection, file supersession, revision convergence, and
//! certainty upgrades that preserve provenance history.

use std::path::Path;
use zlf_codeindex::graph::model::Certainty;
use zlf_codeindex::graph::persist::{GraphWriter, UpgradeOutcome};
use zlf_codeindex::{CodeGraph, FileGeneration, FileRef, IndexLifecycle, Language};

fn generation(rel: &str, lang: Option<Language>, src: &str) -> FileGeneration {
    let tree = if let Some(lang) = lang {
        zlf_codeindex::parse::registry::parse(lang, src.as_bytes()).ok()
    } else {
        None
    };
    let symbols = match (&tree, lang) {
        (Some(tree), Some(lang)) => {
            zlf_codeindex::parse::registry::extract(lang, tree, src.as_bytes())
        }
        _ => Vec::new(),
    };
    FileGeneration {
        rel_path: rel.to_string(),
        language: lang,
        blob_id: "blob".to_string(),
        fingerprint: "fp".to_string(),
        revision: 1,
        complete: true,
        symbols,
        enrichment: Vec::new(),
    }
}

fn file(rel: &str, lang: Language) -> FileRef {
    FileRef {
        rel_path: Path::new(rel).to_path_buf(),
        language: Some(lang),
        size_bytes: 0,
    }
}

fn simple_names(graph: &CodeGraph) -> Vec<String> {
    graph
        .storage()
        .get_nodes_by_label("code_symbol")
        .unwrap()
        .into_iter()
        .filter_map(|n| {
            n.get_property("simple_name")
                .and_then(|v| v.as_string())
                .map(str::to_string)
        })
        .collect()
}

#[test]
fn ingest_is_idempotent_and_keeps_ids_stable() {
    let dir = tempfile::tempdir().unwrap();
    let graph = CodeGraph::open(dir.path()).unwrap();
    let g = generation("main.py", Some(Language::Python), "def main():\n    pass\n");
    let src = "def main():\n    pass\n";

    let first = graph.ingest_file("repo", &g, src.as_bytes()).unwrap();
    assert!(first.nodes_written >= 2, "file + module (+ symbols)");
    let before = simple_names(&graph);

    let second = graph.ingest_file("repo", &g, src.as_bytes()).unwrap();
    assert_eq!(
        second.nodes_written, 0,
        "unchanged re-import writes nothing"
    );
    assert_eq!(second.edges_written, 0);
    assert_eq!(simple_names(&graph), before, "identities stable");

    let syms = graph.storage().get_nodes_by_label("code_symbol").unwrap();
    assert_eq!(syms.len(), 1);
    assert_eq!(
        syms[0].get_property("simple_name").unwrap().as_string(),
        Some("main")
    );
}

#[test]
fn occurrence_traceability_and_dedup_projection() {
    let dir = tempfile::tempdir().unwrap();
    let graph = CodeGraph::open(dir.path()).unwrap();
    let src = "def helper():\n    pass\n\ndef main():\n    helper()\n    helper()\n";
    let g = generation("main.py", Some(Language::Python), src);
    graph.ingest_file("repo", &g, src.as_bytes()).unwrap();

    let calls = graph.storage().get_edges_by_type("code_calls").unwrap();
    assert_eq!(calls.len(), 2, "two independent occurrences");
    assert_ne!(
        calls[0].id, calls[1].id,
        "occurrence identities independent"
    );

    let written = graph.rebuild_adjacency().unwrap();
    assert!(written >= 1, "projection written");
    let adj = graph.storage().get_edges_by_type("code_adj").unwrap();
    assert_eq!(adj.len(), 1, "deduplicated tuple visited once");
    assert_ne!(adj[0].source, adj[0].target, "main -> helper projection");
    let count = adj[0]
        .get_property("occurrence_count")
        .and_then(|v| v.as_number())
        .unwrap();
    assert_eq!(count, 2.0, "occurrence count recorded");
}

#[test]
fn inferred_edges_name_rule_range_and_certainty() {
    let dir = tempfile::tempdir().unwrap();
    let graph = CodeGraph::open(dir.path()).unwrap();
    let src = "def helper():\n    pass\n\ndef main():\n    helper()\n";
    let g = generation("main.py", Some(Language::Python), src);
    graph.ingest_file("repo", &g, src.as_bytes()).unwrap();

    let calls = graph.storage().get_edges_by_type("code_calls").unwrap();
    assert_eq!(calls.len(), 1);
    let edge = &calls[0];
    assert_eq!(
        edge.get_property("certainty").unwrap().as_string(),
        Some("inferred")
    );
    assert_eq!(
        edge.get_property("extraction_rule").unwrap().as_string(),
        Some("call")
    );
    assert_eq!(
        edge.get_property("provider").unwrap().as_string(),
        Some("tree-sitter")
    );
    let range = edge.get_property("range").unwrap().as_object().unwrap();
    assert!(range.contains_key("start_byte"));
}

#[allow(clippy::too_many_lines)]
#[test]
fn upgrade_preserves_provenance_history() {
    let dir = tempfile::tempdir().unwrap();
    let graph = CodeGraph::open(dir.path()).unwrap();
    let src = "def helper():\n    pass\n\ndef main():\n    helper()\n";
    let g = generation("main.py", Some(Language::Python), src);
    graph.ingest_file("repo", &g, src.as_bytes()).unwrap();
    let edge_id = graph.storage().get_edges_by_type("code_calls").unwrap()[0]
        .id
        .clone();

    let writer = GraphWriter::new(graph.storage());
    let outcome = writer
        .upgrade_relation(&edge_id, Certainty::Resolved, "lsp", "1.0")
        .unwrap();
    assert_eq!(outcome, UpgradeOutcome::Upgraded);

    let edge = graph.storage().get_edge(&edge_id).unwrap().unwrap();
    assert_eq!(
        edge.get_property("certainty").unwrap().as_string(),
        Some("resolved")
    );
    let history = edge.get_property("history").unwrap().as_array().unwrap();
    assert_eq!(history.len(), 1, "prior evidence retained");
    let prior = history[0].as_object().unwrap();
    assert_eq!(
        prior.get("certainty").unwrap().as_string(),
        Some("inferred")
    );
    assert_eq!(
        prior.get("provider").unwrap().as_string(),
        Some("tree-sitter")
    );

    // Downgrade attempts are rejected.
    let outcome = writer
        .upgrade_relation(&edge_id, Certainty::Inferred, "lsp", "1.0")
        .unwrap();
    assert_eq!(outcome, UpgradeOutcome::NoChange);
}

#[allow(clippy::too_many_lines)]
#[test]
fn file_update_and_delete_supersede_owned_records() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    let f = file("main.py", Language::Python);

    life.import_file(&f, b"def old():\n    pass\n", &[])
        .unwrap();
    let graph = CodeGraph::open(dir.path()).unwrap();
    graph.sync("repo", &life).unwrap();
    assert!(simple_names(&graph).contains(&"old".to_string()));

    life.import_file(&f, b"def new():\n    pass\n", &[])
        .unwrap();
    graph.sync("repo", &life).unwrap();
    let names = simple_names(&graph);
    assert!(
        names.contains(&"new".to_string()),
        "changed file re-indexed"
    );
    assert!(
        !names.contains(&"old".to_string()),
        "stale symbol superseded"
    );

    life.delete_file(Path::new("main.py")).unwrap();
    graph.sync("repo", &life).unwrap();
    assert!(simple_names(&graph).is_empty(), "all owned records removed");
    assert!(graph
        .storage()
        .get_nodes_by_label("code_file")
        .unwrap()
        .is_empty());
    assert!(graph
        .storage()
        .get_edges_by_type("code_calls")
        .unwrap()
        .is_empty());
}

#[allow(clippy::too_many_lines)]
#[test]
fn revision_replacement_converges_to_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let mut life = IndexLifecycle::open(dir.path()).unwrap();
    let a = file("a.py", Language::Python);
    let b = file("b.py", Language::Python);
    life.import_file(&a, b"def alpha():\n    pass\n", &[])
        .unwrap();
    life.import_file(&b, b"def beta():\n    pass\n", &[])
        .unwrap();

    let graph = CodeGraph::open(dir.path()).unwrap();
    let stats = graph.sync("repo", &life).unwrap();
    assert_eq!(stats.added, 2);
    assert_eq!(
        graph
            .storage()
            .get_nodes_by_label("code_file")
            .unwrap()
            .len(),
        2
    );

    // Remove b from the revision: a full rebuild leaves only a's records.
    life.delete_file(Path::new("b.py")).unwrap();
    let stats = graph.sync("repo", &life).unwrap();
    assert_eq!(stats.removed, 1);
    let names = simple_names(&graph);
    assert!(names.contains(&"alpha".to_string()));
    assert!(!names.contains(&"beta".to_string()), "no stale definitions");
    assert_eq!(
        graph
            .storage()
            .get_nodes_by_label("code_file")
            .unwrap()
            .len(),
        1
    );
}
