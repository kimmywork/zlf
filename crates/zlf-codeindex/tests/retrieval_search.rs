//! Symbol BM25 search: exact lookup, boundary-subtoken lookup, ranking,
//! filters, deterministic ordering, and symbol-hits-only.

use std::path::Path;
use zlf_codeindex::{CodeGraph, CodeRetrieval, FileRef, IndexLifecycle, Language, SearchFilters};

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

const FILES: &[(&str, &str)] = &[
    (
        "services.py",
        "def ServiceDispatcher():\n    pass\n\ndef OtherService():\n    pass\n\ndef main():\n    pass\n",
    ),
    (
        "util.py",
        "def parse_file(path):\n    pass\n\ndef main():\n    pass\n",
    ),
];

fn names(hits: &[zlf_codeindex::retrieval::search::Hit], graph: &CodeGraph) -> Vec<String> {
    hits.iter()
        .filter_map(|h| {
            graph
                .storage()
                .get_node(&h.symbol_id)
                .ok()
                .flatten()
                .and_then(|n| {
                    n.get_property("simple_name")
                        .and_then(|v| v.as_string())
                        .map(str::to_string)
                })
        })
        .collect()
}

#[test]
fn exact_and_boundary_subtoken_lookup() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(dir.path(), FILES);
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();

    // Exact identifier.
    let hits = retrieval
        .search("main", 10, &SearchFilters::default(), 100)
        .answers;
    let found = names(&hits, &graph);
    assert!(found.contains(&"main".to_string()));
    assert!(found.iter().all(|n| n == "main"), "exact match prioritized");

    // Boundary subtoken: `dispatcher` finds `ServiceDispatcher`.
    let hits = retrieval
        .search("dispatcher", 10, &SearchFilters::default(), 100)
        .answers;
    let found = names(&hits, &graph);
    assert!(
        found.contains(&"ServiceDispatcher".to_string()),
        "boundary subtoken retrieval"
    );
    assert!(!found.contains(&"OtherService".to_string()));

    // `service` matches both CamelCase identifiers.
    let hits = retrieval
        .search("service", 10, &SearchFilters::default(), 100)
        .answers;
    let found = names(&hits, &graph);
    assert!(found.contains(&"ServiceDispatcher".to_string()));
    assert!(found.contains(&"OtherService".to_string()));
}

#[test]
fn ranking_and_deterministic_order() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(dir.path(), FILES);
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();

    let one = retrieval
        .search("service dispatcher", 10, &SearchFilters::default(), 100)
        .answers;
    let two = retrieval
        .search("service dispatcher", 10, &SearchFilters::default(), 100)
        .answers;
    assert_eq!(one, two, "deterministic ordering");
    assert_eq!(one.first().map(|h| &h.symbol_id), Some(&one[0].symbol_id));
    let found = names(&one, &graph);
    assert_eq!(
        found.first().map(String::as_str),
        Some("ServiceDispatcher"),
        "best match ranked first"
    );
}

#[test]
fn filters_narrow_the_corpus() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(dir.path(), FILES);
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();

    let all = retrieval
        .search("main", 100, &SearchFilters::default(), 1000)
        .answers;
    assert_eq!(all.len(), 2, "main in both files");

    let path_filter = SearchFilters {
        path_prefix: Some("services.py".to_string()),
        ..Default::default()
    };
    let hits = retrieval.search("main", 100, &path_filter, 1000).answers;
    assert_eq!(hits.len(), 1);

    let kind_filter = SearchFilters {
        kinds: vec!["function".to_string()],
        ..Default::default()
    };
    let hits = retrieval.search("main", 100, &kind_filter, 1000).answers;
    assert_eq!(hits.len(), 2, "both symbols are functions");
}

#[test]
fn search_returns_symbol_hits_only() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(dir.path(), FILES);
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();

    let hits = retrieval
        .search("parse", 10, &SearchFilters::default(), 100)
        .answers;
    assert!(!hits.is_empty());
    for hit in &hits {
        assert!(
            hit.symbol_id.starts_with("code:symbol:"),
            "symbol hits only, no file-scope results"
        );
    }
}

#[test]
fn no_hits_for_unknown_terms() {
    let dir = tempfile::tempdir().unwrap();
    let graph = build(dir.path(), FILES);
    let retrieval = CodeRetrieval::new(graph.storage()).unwrap();
    assert!(retrieval
        .search("zzzz", 10, &SearchFilters::default(), 100)
        .answers
        .is_empty());
}
