---
status: in_progress
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-15-01-code-indexing
version: 1
---

# Stage 4 — Code Indexing Benchmark: Solution Design

## Goal

Validate extraction, lifecycle, lexical relevance, graph composition, and scale on reproducible public/generated repositories — no vector embedding required.

## Components

| Component | Location | Responsibility |
|---|---|---|
| Corpus manifest | `bench/frozen-repos.json` | frozen revisions, licenses, checksums |
| Correctness fixtures | `bench/fixtures/` | source-range + relationship oracles |
| Runner | `bench/runner.rs` (ignored test) | parse/index/query, incremental, reopen, rebuild |
| Reporter | `bench/report.rs` | machine-readable JSON report |

## Report schema

```json
{
  "schema_version": 1, "commit": "...", "dataset": "...",
  "files": 0, "symbols": 0, "edges": 0,
  "initial_build_ms": 0, "incremental_ms": 0, "rebuild_ms": 0,
  "query_p50_ms": 0, "query_p99_ms": 0,
  "peak_rss_kib": 0, "disk_bytes": 0,
  "stale_records_after_convergence": 0,
  "correctness": { "source_range": "n/total", "relationships": "n/total" },
  "bounded_query_quality": { "path_hits": 0, "caller_precision": 0.0 }
}
```

## Design decisions

- **D1 Frozen corpora**: public evidence (frozen revisions + checksums) separated from generated correctness fixtures; never overclaim compiler precision.
- **D2 Equivalence**: initial build vs incremental change/delete vs full rebuild converge to the same logical index; stale-record count must be 0 after convergence + reopen.
- **D3 Scale tiers**: smoke (1K files) → mid (10K) → target (100K / 1M symbols / 3M edges), gated by short deterministic tiers before larger runs.

## Verification

- The runner is env-gated/ignored (like the S0 harness); it produces the report and asserts correctness ratios + convergence.
- Full gates + S0-style baseline comparison.

## Risks

- Corpus licensing/reproducibility → frozen manifests + checksums.
- Benchmark noise → report variance, no absolute latency assertions (correctness + convergence are the hard gates).
