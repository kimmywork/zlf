# Delivery record v1: Stage 4 Code indexing benchmark

## Outcome

Accepted and delivered.

A reproducible benchmark harness validates extraction correctness (independent
source-range and relationship oracles), lifecycle equivalence (initial build,
incremental change/delete, reopen, full rebuild), and scale (generated corpora:
1K smoke / 10K mid / 100K target tiers) — no vector embedding required — and
emits a machine-readable JSON report per run.

## Components

- `bench/frozen-repos.json` — frozen manifest: generated corpora record the
  generator version, seed, file count, license (MIT generated test content),
  and a sha256 content checksum. Public-repo policy documented (frozen
  revision + license + manifest + checksum required before bundling; none
  currently bundled; fetch opt-in via `ZLF_BENCH_FETCH`). The runner verifies
  the generated corpus against the recorded checksum every run.
- `bench/fixtures/source_ranges.json` + `relationships.json` — independent
  hand-written oracles (start line/column per symbol; calls/contains edges)
  across Python and Java/Rust fixtures, loaded via `src/bench/fixtures.rs`.
- `src/bench/` — `corpus.rs` (deterministic xorshift-seeded Python corpus
  generator + content checksum), `report.rs` (machine-readable report schema),
  `manifest.rs` (frozen-manifest loader), `verify.rs` (range/relationship
  oracles, query quality, stale-record count, logical-set equivalence, disk
  size, query-latency percentiles).
- `tests/bench_runner.rs` — env-gated ignored runner (`ZLF_BENCH_TIER` +
  `--ignored`): runs oracles, corpus build, query bench, incremental
  change/delete, reopen, full-rebuild equivalence, metrics; prints the report
  and writes it to `ZLF_BENCH_REPORT` when set.
- `bench/reports/report-smoke.json`, `report-mid.json` — captured evidence.

## Evidence (fresh)

- Smoke (1K files): 980 files / 2942 symbols / 1962 edges after mutation;
  initial build 6.4s, incremental 1.2s, rebuild 5.8s; query p50 1.57ms,
  p99 2.28ms; peak RSS 123 MiB; disk 15.6 MB; stale 0; oracles 6/6; checksum
  verified; incremental == full rebuild.
- Mid (10K files): 9800 files / 29475 symbols / 19675 edges; initial 98.4s,
  incremental 14.0s, rebuild 69.3s; query p50 1.55ms, p99 1.66ms; peak RSS
  463 MiB; disk 149 MB; stale 0; oracles 6/6; checksum verified; convergence.
- Target tier (100K files) is supported but not run this round (several
  minutes; explicit opt-in per the tier design).
- Full gates: fmt / size / clippy `--workspace -D warnings` / `cargo test
  --workspace` — exit 0, 456 tests, 0 failures (bench runner is `#[ignore]`).

## Acceptance mapping

- Frozen revisions/licenses/manifests/checksums — `frozen-repos.json` +
  runtime checksum verification.
- Independent source-range and relationship oracles — `bench/fixtures/*.json`
  (hand-written) measured at 6/6.
- Initial build, incremental change/delete, reopen, full-rebuild equivalence —
  runner steps + `stale_records_after_convergence == 0` + logical-set equality.
- Parse/index/query latency, RSS, disk, stale count, bounded query quality —
  report schema fields (all populated).
- Public evidence separated from generated correctness fixtures; no compiler
  precision claims — generated corpora are the reproducible default; oracle
  claims are limited to source ranges + syntax-level relationships.

## Bugs found and fixed while building the benchmark

- `lower::build_externals` created external nodes for every call-target name,
  including locally-resolved calls (~2 garbage nodes per file). Fixed to only
  externalize unresolved targets; this removed the garbage and eliminated a
  quadratic GC cascade (smoke build 276s → 6.4s).
- `GraphWriter` supersession did one full edge/node scan per deleted file and
  relied on per-node cascade scans; replaced with a two-pass batch
  (`delete_files`) over a single edge scan + single node scan using a new
  `Storage::delete_isolated_node` (incremental 90s → 1.2s on smoke).

## Notes and limitations

- The benchmark is env-gated/ignored by design; latency/RSS figures are
  machine-specific (design: no absolute latency assertions; correctness +
  convergence are the hard gates).
- The target 100K-file tier is supported but must be run explicitly.
- `Storage::delete_isolated_node` was added to `zlf-storage` (caller
  guarantees no incident edges — used only by the batch supersession path).

## Follow-ups

- Run and commit the target-tier report on a capable machine.
- Optional public-repo corpus (frozen revisions + checksums) when a specific
  repository is nominated.
- Incremental BM25 index persistence and raw-key projection storage at scale.
