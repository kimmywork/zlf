//! Verification helpers used by the benchmark runner (correctness oracles,
//! query quality, convergence checks, and metric collection).

use crate::bench::fixtures::{ExpectedEdge, RangeFixture, RelationshipFixture};
use crate::bench::report::QueryQuality;
use crate::graph::identity;
use crate::parse::registry::{extract, parse};
use crate::{CodeGraph, CodeRetrieval, FileRef, IndexLifecycle, Language, SearchFilters};
use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

pub const REPO: &str = "bench-repo";

/// Source-range correctness: independent hand-written oracle positions.
pub fn verify_ranges(fixtures: &[RangeFixture]) -> (usize, usize) {
    let mut hits = 0;
    let mut total = 0;
    for f in fixtures {
        let lang = Language::ALL
            .iter()
            .copied()
            .find(|l| l.name() == f.language)
            .expect("fixture language");
        let Ok(tree) = parse(lang, f.source.as_bytes()) else {
            continue;
        };
        let syms = extract(lang, &tree, f.source.as_bytes());
        for expected in &f.expected {
            total += 1;
            let matched = syms
                .iter()
                .find(|s| s.name == expected.name)
                .is_some_and(|s| {
                    s.range.start.line == expected.start_line
                        && s.range.start.column == expected.start_column
                });
            if matched {
                hits += 1;
            }
        }
    }
    (hits, total)
}

/// Relationship correctness: expected edges present in a built graph.
pub fn verify_relationships(fixtures: &[RelationshipFixture], dir: &Path) -> (usize, usize) {
    let mut life = IndexLifecycle::open(dir.join("index")).expect("lifecycle");
    for f in fixtures {
        let file = FileRef {
            rel_path: std::path::PathBuf::from(&f.file),
            language: Language::detect(std::path::Path::new(&f.file), b""),
            size_bytes: 0,
        };
        life.import_file(&file, f.source.as_bytes(), &[])
            .expect("import");
    }
    let graph = CodeGraph::open(dir).expect("graph");
    graph.sync(REPO, &life).expect("sync");
    let mut hits = 0;
    let mut total = 0;
    for f in fixtures {
        for e in &f.edges {
            total += 1;
            if edge_present(&graph, f, e) {
                hits += 1;
            }
        }
    }
    (hits, total)
}

/// Query quality on fixtures: path hit + caller precision.
pub fn fixture_query_quality(dir: &Path) -> QueryQuality {
    let mut life = IndexLifecycle::open(dir.join("index")).expect("lifecycle");
    let file = FileRef {
        rel_path: std::path::PathBuf::from("main.py"),
        language: Some(Language::Python),
        size_bytes: 0,
    };
    let src = "def greet(name):\n    return name\n\ndef main():\n    greet(\"x\")\n";
    life.import_file(&file, src.as_bytes(), &[])
        .expect("import");
    let graph = CodeGraph::open(dir).expect("graph");
    graph.sync(REPO, &life).expect("sync");
    let retrieval = CodeRetrieval::new(graph.storage()).expect("retrieval");
    let main = resolve("main.py", "main", &graph).expect("main id");
    let greet = resolve("main.py", "greet", &graph).expect("greet id");
    let paths = retrieval
        .paths(&main, &greet, 8, Default::default(), false)
        .answers;
    let callers = retrieval.callers(&greet, Default::default()).answers;
    let precision = if callers == vec![main.clone()] {
        1.0
    } else {
        0.0
    };
    QueryQuality {
        path_hits: usize::from(!paths.is_empty()),
        caller_precision: precision,
    }
}

fn edge_present(graph: &CodeGraph, f: &RelationshipFixture, e: &ExpectedEdge) -> bool {
    let source = resolve(&f.file, &e.source, graph);
    let target = resolve(&f.file, &e.target, graph);
    let (Some(source), Some(target)) = (source, target) else {
        return false;
    };
    let edge_type = format!("code_{}", e.kind);
    graph
        .storage()
        .get_edges_by_type(&edge_type)
        .expect("edges")
        .iter()
        .any(|edge| edge.source == source && edge.target == target)
}

/// Resolve a fixture name (`_module` or a simple symbol name) to a node id.
pub fn resolve(file: &str, name: &str, graph: &CodeGraph) -> Option<String> {
    if name == "_module" {
        return Some(identity::module_id(REPO, file));
    }
    graph
        .storage()
        .get_nodes_by_label("code_symbol")
        .expect("symbols")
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
}

/// Search-latency samples -> p50/p99 in milliseconds.
pub fn query_bench(graph: &CodeGraph) -> (f64, f64) {
    let retrieval = CodeRetrieval::new(graph.storage()).expect("retrieval");
    let mut samples = Vec::new();
    for i in 0..200 {
        let started = Instant::now();
        let _ = retrieval.search(&format!("fn_0_{i}_1"), 10, &SearchFilters::default(), 1_000);
        samples.push(started.elapsed().as_micros() as f64 / 1_000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).expect("cmp"));
    let p50 = samples[samples.len() / 2];
    let p99 = samples[samples.len() * 99 / 100];
    (p50, p99)
}

/// Symbols whose file node no longer exists (must be zero after convergence).
pub fn stale_records(graph: &CodeGraph) -> usize {
    let file_ids: HashSet<String> = graph
        .storage()
        .get_nodes_by_label("code_file")
        .expect("files")
        .into_iter()
        .map(|n| n.id)
        .collect();
    graph
        .storage()
        .get_nodes_by_label("code_symbol")
        .expect("symbols")
        .into_iter()
        .filter(|n| {
            let fid = n
                .get_property("file_id")
                .and_then(|v| v.as_string())
                .unwrap_or("");
            !file_ids.contains(fid)
        })
        .count()
}

/// Sorted logical index (symbol ids + call-edge ids) for equivalence checks.
pub fn logical_set(graph: &CodeGraph) -> Vec<String> {
    let mut ids: Vec<String> = graph
        .storage()
        .get_nodes_by_label("code_symbol")
        .expect("symbols")
        .into_iter()
        .map(|n| n.id)
        .collect();
    ids.extend(
        graph
            .storage()
            .get_edges_by_type("code_calls")
            .expect("calls")
            .into_iter()
            .map(|e| e.id),
    );
    ids.sort();
    ids
}

/// Recursive directory size in bytes.
pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).expect("read dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                total += entry.metadata().expect("metadata").len();
            }
        }
    }
    total
}
