use std::sync::Arc;
use std::time::Instant;

use tempfile::tempdir;
use zlf_prolog::wam::{
    PredicateKey, RocksTableBackend, StorageFactProvider, StorageFactWriter, TableManager,
    WamRuntime,
};
use zlf_prolog::{PrologParser, Term};
use zlf_storage::Storage;

/// Long-running report harness (S0.3). Ignored and env-gated:
/// `ZLF_STRESS_REPORT=<path>` — writes the machine-readable JSON report.
/// Run via `scripts/run-stress.py`; never runs in the ordinary suite.
///
/// The proof sample runs over the tabled `reachable/2` query: proof mode
/// supports top-level tabled queries via shallow `Table` proof nodes; deep
/// per-derivation provenance is an S3/S8 follow-up.
#[test]
#[ignore]
#[allow(clippy::too_many_lines)]
fn long_running_report() {
    let report_path = std::env::var("ZLF_STRESS_REPORT")
        .expect("ZLF_STRESS_REPORT must be set by the runner script");
    const N: usize = 30;

    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("db")).unwrap());
    let writer = StorageFactWriter::new(&storage);
    for i in 0..N {
        writer.apply_fact(&term(&format!("node(n{i})."))).unwrap();
        writer
            .apply_fact(&term(&format!("edge(n{i}, next, n{}).", i + 1)))
            .unwrap();
    }

    let manager = Arc::new(TableManager::with_backend(Arc::new(
        RocksTableBackend::new(Arc::clone(&storage)),
    )));
    let provider = StorageFactProvider::new(&storage);
    let runtime = rules_runtime(Arc::clone(&manager));

    eprintln!("[harness] facts written, running tabled query...");
    let started = Instant::now();
    let rows = runtime
        .query_all_with_provider_and_storage(&term("reachable(n0, X)"), &provider, &storage)
        .unwrap();
    let wall_time_ms = started.elapsed().as_millis() as u64;
    eprintln!(
        "[harness] tabled query done: {} rows in {wall_time_ms} ms",
        rows.len()
    );

    let proof_rows = runtime
        .query_all_with_provider_and_storage_with_proof(
            &term("reachable(n0, X)"),
            &provider,
            &storage,
        )
        .unwrap();
    let proof_nodes: usize = proof_rows
        .iter()
        .map(|answer| answer.proof.nodes.len())
        .sum();
    eprintln!("[harness] proof query done: {} nodes", proof_nodes);

    let metrics = manager.metrics();
    let report = serde_json::json!({
        "schema_version": 1,
        "commit": git_rev(),
        "dataset": "s0-chain-30",
        "limits": { "tables": 0, "answers": 0 },
        "wall_time_ms": wall_time_ms,
        "peak_rss_kib": peak_rss_kib(),
        "table_metrics": {
            "tables_completed": metrics.tables_completed,
            "persistent_hits": metrics.persistent_hits,
            "evictions": metrics.evictions,
        },
        "provider_answers": N,
        "proof_nodes": proof_nodes,
        "fallback_counts": { "reachable/2": 0 },
        "answers": rows.len(),
    });
    std::fs::write(&report_path, serde_json::to_string_pretty(&report).unwrap()).unwrap();
}

fn rules_runtime(manager: Arc<TableManager>) -> WamRuntime {
    let mut runtime = WamRuntime::new(64);
    runtime.set_table_manager(manager);
    runtime.add_rule(PrologParser::parse_rule("reachable(X,Y) :- edge(X, next, Y).").unwrap());
    runtime.add_rule(
        PrologParser::parse_rule("reachable(X,Y) :- reachable(X,Z), edge(Z, next, Y).").unwrap(),
    );
    runtime.declare_tabled(PredicateKey {
        name: "reachable".to_string(),
        arity: 2,
    });
    runtime
}

fn term(source: &str) -> Term {
    PrologParser::parse_term(source).unwrap()
}

fn git_rev() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string())
}

fn peak_rss_kib() -> u64 {
    unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut usage) != 0 {
            return 0;
        }
        // ru_maxrss is bytes on macOS/BSD, KiB on Linux.
        if cfg!(target_os = "macos") {
            (usage.ru_maxrss / 1024) as u64
        } else {
            usage.ru_maxrss as u64
        }
    }
}
