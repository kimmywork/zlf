//! Env-gated benchmark runner: correctness fixtures, corpus build, incremental
//! convergence, reopen, full-rebuild equivalence, and a machine-readable
//! report. Run with `cargo test -p zlf-codeindex --test bench_runner --ignored
//! -- --nocapture` and `ZLF_BENCH_TIER=smoke|mid|target`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use zlf_codeindex::bench::corpus::{
    corpus_checksum, corpus_name, generate_corpus, CorpusFile, CorpusTier,
};
use zlf_codeindex::bench::fixtures::load_fixtures;
use zlf_codeindex::bench::manifest::load_manifest;
use zlf_codeindex::bench::report::{BenchReport, Correctness};
use zlf_codeindex::bench::verify::{
    dir_size, fixture_query_quality, logical_set, query_bench, stale_records, verify_ranges,
    verify_relationships, REPO,
};
use zlf_codeindex::{CodeGraph, FileRef, IndexLifecycle, Language};

const SEED: u64 = 42;

#[test]
#[ignore = "benchmark runner; requires ZLF_BENCH_TIER=smoke|mid|target"]
fn benchmark_runner() {
    let Some(tier) = CorpusTier::from_env() else {
        eprintln!("ZLF_BENCH_TIER unset; skipping benchmark");
        return;
    };
    let report = run_bench(tier);
    let json = report.to_json_pretty();
    println!("{json}");
    if let Ok(path) = std::env::var("ZLF_BENCH_REPORT") {
        std::fs::write(path, &json).expect("write report");
    }
    assert_eq!(
        report.stale_records_after_convergence, 0,
        "no stale records after convergence + reopen"
    );
    assert_eq!(
        report.correctness.source_range, "6/6",
        "all range oracles hold"
    );
    assert_eq!(
        report.correctness.relationships, "6/6",
        "all relationship oracles hold"
    );
}

#[allow(clippy::too_many_lines)]
fn run_bench(tier: CorpusTier) -> BenchReport {
    let (range_hits, range_total) = verify_ranges(&load_fixtures().0);
    let (rel_hits, rel_total) = {
        let dir = tempfile::tempdir().expect("tempdir");
        verify_relationships(&load_fixtures().1, dir.path())
    };
    let query_quality = {
        let dir = tempfile::tempdir().expect("tempdir");
        fixture_query_quality(dir.path())
    };

    let root = tempfile::tempdir().expect("tempdir");
    let work = root.path().join("work");
    let mut corpus = generate_corpus(tier, SEED);
    verify_frozen_manifest(tier, &corpus);

    let started = Instant::now();
    let (mut life, graph) = build_all(&work, &corpus);
    let initial_build_ms = started.elapsed().as_millis() as u64;

    let (p50, p99) = query_bench(&graph);

    let (changed, deleted) = mutate_corpus(&mut corpus, tier.file_count());
    write_corpus(&work, &corpus);
    for rel in &changed {
        reimport(&mut life, &work, rel);
    }
    for rel in &deleted {
        life.delete_file(Path::new(rel)).expect("delete");
    }
    let started = Instant::now();
    graph.sync(REPO, &life).expect("incremental sync");
    let incremental_ms = started.elapsed().as_millis() as u64;

    drop(life);
    drop(graph);
    let life2 = IndexLifecycle::open(work.join("index")).expect("reopen lifecycle");
    let graph2 = CodeGraph::open(&work).expect("reopen graph");
    let stale = stale_records(&graph2);
    let converged = rebuild_equivalent(&corpus, &graph2);

    let disk_bytes = dir_size(&work.join("storage"));
    let symbols = graph2
        .storage()
        .get_nodes_by_label("code_symbol")
        .unwrap()
        .len();
    let edges = graph2
        .storage()
        .get_edges_by_type("code_calls")
        .unwrap()
        .len();

    let report = BenchReport {
        schema_version: 1,
        commit: std::env::var("ZLF_BENCH_COMMIT").unwrap_or_default(),
        dataset: corpus_name(tier, SEED),
        tier: tier.name().to_string(),
        files: corpus.len(),
        symbols,
        edges,
        initial_build_ms,
        incremental_ms,
        rebuild_ms: rebuild_ms(&corpus),
        query_p50_ms: p50,
        query_p99_ms: p99,
        peak_rss_kib: peak_rss_kib(),
        disk_bytes,
        stale_records_after_convergence: stale,
        correctness: Correctness {
            source_range: format!("{range_hits}/{range_total}"),
            relationships: format!("{rel_hits}/{rel_total}"),
        },
        bounded_query_quality: query_quality,
    };
    assert!(converged, "incremental index equals full rebuild");
    let _ = life2;
    report
}

fn verify_frozen_manifest(tier: CorpusTier, corpus: &[CorpusFile]) {
    let dataset = corpus_name(tier, SEED);
    let manifest = load_manifest();
    let entry = manifest
        .generated_for(&dataset)
        .unwrap_or_else(|| panic!("frozen manifest missing entry for {dataset}"));
    let expected = entry.content_checksum.trim_start_matches("sha256:");
    let actual = corpus_checksum(corpus);
    assert_eq!(
        actual, expected,
        "frozen corpus checksum mismatch for {dataset}"
    );
}

fn build_all(work: &Path, corpus: &[CorpusFile]) -> (IndexLifecycle, CodeGraph) {
    write_corpus(work, corpus);
    let mut life = IndexLifecycle::open(work.join("index")).expect("lifecycle");
    for f in corpus {
        reimport(&mut life, work, &f.rel_path);
    }
    let graph = CodeGraph::open(work).expect("graph");
    graph.sync(REPO, &life).expect("initial sync");
    (life, graph)
}

fn reimport(life: &mut IndexLifecycle, work: &Path, rel: &str) {
    let file = FileRef {
        rel_path: PathBuf::from(rel),
        language: Some(Language::Python),
        size_bytes: 0,
    };
    let source = std::fs::read(work.join(rel)).expect("read corpus file");
    life.import_file(&file, &source, &[]).expect("import");
}

fn write_corpus(work: &Path, corpus: &[CorpusFile]) {
    for f in corpus {
        let path = work.join(&f.rel_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(path, &f.source).expect("write corpus file");
    }
}

fn mutate_corpus(corpus: &mut Vec<CorpusFile>, count: usize) -> (Vec<String>, Vec<String>) {
    let changed = count / 20;
    let deleted = count / 50;
    let mut touched = Vec::new();
    for file in corpus.iter_mut().take(changed) {
        file.source = file.source.replace("pass\n", "    return 1\n");
        touched.push(file.rel_path.clone());
    }
    let keep = corpus.len().saturating_sub(deleted);
    let removed: Vec<String> = corpus
        .iter()
        .skip(keep)
        .map(|f| f.rel_path.clone())
        .collect();
    corpus.truncate(keep);
    (touched, removed)
}

fn rebuild_equivalent(corpus: &[CorpusFile], incremental: &CodeGraph) -> bool {
    let root = tempfile::tempdir().expect("tempdir");
    let (_, rebuilt) = build_all(&root.path().join("rebuild"), corpus);
    logical_set(incremental) == logical_set(&rebuilt)
}

fn rebuild_ms(corpus: &[CorpusFile]) -> u64 {
    let root = tempfile::tempdir().expect("tempdir");
    let started = Instant::now();
    let _ = build_all(&root.path().join("rebuild"), corpus);
    started.elapsed().as_millis() as u64
}

#[cfg(unix)]
fn peak_rss_kib() -> u64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe {
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
    }
    #[cfg(target_os = "macos")]
    {
        usage.ru_maxrss as u64 / 1024
    }
    #[cfg(not(target_os = "macos"))]
    {
        usage.ru_maxrss as u64
    }
}

#[cfg(not(unix))]
fn peak_rss_kib() -> u64 {
    0
}
