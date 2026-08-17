//! Machine-readable benchmark report schema.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Correctness {
    pub source_range: String,
    pub relationships: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct QueryQuality {
    pub path_hits: usize,
    pub caller_precision: f64,
}

/// One reproducible benchmark run's report.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BenchReport {
    pub schema_version: u32,
    pub commit: String,
    pub dataset: String,
    pub tier: String,
    pub files: usize,
    pub symbols: usize,
    pub edges: usize,
    pub initial_build_ms: u64,
    pub incremental_ms: u64,
    pub rebuild_ms: u64,
    pub query_p50_ms: f64,
    pub query_p99_ms: f64,
    pub peak_rss_kib: u64,
    pub disk_bytes: u64,
    pub stale_records_after_convergence: usize,
    pub correctness: Correctness,
    pub bounded_query_quality: QueryQuality,
}

impl BenchReport {
    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).expect("report serializes")
    }
}
