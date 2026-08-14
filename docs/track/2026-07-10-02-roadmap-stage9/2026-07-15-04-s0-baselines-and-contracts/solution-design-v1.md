---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S0 — Baselines and Semantic Contracts: Solution Design

## Goal and source requirements

Source: `requirements-v1.md` (child S0, review passed). Deliver the evidence foundation the parent track's gates depend on: a feature-availability convention, committed semantic corpora, a long-running harness with a machine-readable report schema, and a disabled-feature performance baseline — with **zero change to query semantics**.

## Design decisions

### D0. User-approved addition during implementation (2026-07-15)

The harness's proof sample exposed a pre-existing gap: proof mode bypassed the table manager, so a top-level tabled query hung in infinite recursion. Per the user's request, proof mode now supports top-level tabled queries: `query_all_with_*_with_proof` routes tabled queries through the table evaluator and attaches one shallow `ProofKind::Table` node per answer (deep provenance deferred to S3/S8). This is the only behavior change in this slice (a hang becomes correct answers); recorded in the delivery record.

### D1. Capability convention — chosen

- `zlf-query` gains `Capability` — an enum listing the parent track's optional modules: `ConstraintB`, `ConstraintFd`, `OrderSortedTypes`, `Probability`, `Mil`. All disabled by default; nothing reads them yet (S5+ will).
- Enabled set is persisted per database under RocksDB keys `meta:capability:{name}` (prefix not blocked by `validate_raw_key`), written through the raw API.
- API: `ZlfDatabase::enable_capability(Capability)`, `disable_capability(Capability)`, `capabilities() -> Result<Vec<Capability>>`.
- Introspection: `IntrospectionProvider` answers `capability/1` from the enabled set. Implementation note: the provider is constructed in two production call sites (`zlf-query/src/lib.rs`, `src/proof.rs`) plus one test site (`zlf-prolog/tests/iso_dynamic.rs`), confirmed by grep; its constructor gains an enabled-capabilities parameter, supplied from the persisted set at composite build time — the provider stays storage-free.
- S0.4 baseline records the all-disabled state; a test exercises enable/disable round-trip.

Rejected: string-keyed capabilities (unchecked typos, no compiler help); capabilities in zlf-prolog (they are database-level policy, not kernel semantics).

### D2. Corpus format — chosen

Two committed corpus documents under the parent `research/` dir:

- `research/negation-corpus.md` — S1's oracle input: accepted stratified programs, rejected non-stratified programs (direct and mutual negative cycles), NAF-over-tabled cases per the pinned decision, meta-call vectors (`p :- call(\+ q).`, rejected `p :- call(X).`).
- `research/mode-corpus.md` — S2's oracle input: call sites per binding class (proven-bound / possibly-bound / unknown) with the conservative classification.

Each entry is a fenced `%%` block with a small header grammar (`id`, `class: accept|reject`, `rules:`, `queries:`, `expect:`), readable by a parser test that lives in `crates/zlf-query/tests/corpus_parse.rs` and loads the files via `CARGO_MANIFEST_DIR`-relative paths. S0's test only **parses** every entry (no oracle execution — S1/S2 own oracles, per requirements).

### D3. Harness and report schema — chosen

- An ignored, env-gated integration test `crates/zlf-query/tests/long_running_report.rs` runs a pinned small workload (the delivered NCBI stress fixture, no Ollama/wiki) and writes a JSON report to `ZLF_STRESS_REPORT`.
- Report schema (versioned):

```json
{
  "schema_version": 1,
  "commit": "<git rev>",
  "dataset": "<name>",
  "limits": { "tables": 0, "answers": 0 },
  "wall_time_ms": 0,
  "peak_rss_kib": 0,
  "table_metrics": { "tables_completed": 0, "persistent_hits": 0, "evictions": 0 },
  "provider_answers": 0,
  "proof_nodes": 0,
  "fallback_counts": {}
}
```

- Peak RSS via `getrusage` (libc is already in the workspace dependency graph through rocksdb; a direct dev-dependency is added only if not available — otherwise `/proc` or `ps` fallback), recorded in KiB.
- `scripts/run-stress.py` sets the env, runs the ignored test, and pretty-prints the report. Short deterministic tiers only; no soak tier in this slice.

### D4. Disabled-feature baseline — chosen

`scripts/record-baseline.py` runs the same pinned workload with all capabilities disabled and writes `research/baselines/{commit}.json` (same schema as D3). `scripts/diff-baseline.py` diffs two reports and fails only on schema mismatch (no absolute perf assertions — noise policy). The baseline is the R11 regression floor for later slices.

### D5. Result-contract note — chosen

The requirements freeze the existing deterministic result-ordering/dedupe contracts as the oracle for later slices. This slice writes `research/result-contracts.md` summarizing the verified current guarantees (fact-store/provider iteration = canonical key order; solution dedupe = term-level `dedupe_solutions` before JSON rendering; tabled answers = fixpoint order as materialized) with code pointers, and marks the full delta-maintenance ordering contract (S4) as the consumer. It records, it does not change.

## Deliverable structure

| Component | File | Change |
|---|---|---|
| Capability model + API | `crates/zlf-query/src/capabilities.rs` | new |
| Introspection predicate | `crates/zlf-prolog/src/wam/providers/introspection.rs` | edit: `capability/1` fed by the registry/persisted set |
| Corpora | `docs/track/2026-07-10-02-roadmap-stage9/research/{negation,mode}-corpus.md` | new |
| Result-contract note | `docs/track/2026-07-10-02-roadmap-stage9/research/result-contracts.md` | new |
| Corpus parser test | `crates/zlf-query/tests/corpus_parse.rs` | new |
| Harness test | `crates/zlf-query/tests/long_running_report.rs` | new (ignored, env-gated) |
| Scripts | `scripts/{run-stress,record-baseline,diff-baseline}.py` | new |

## Verification methods

- `cargo test -p zlf-query --test corpus_parse` — every corpus entry parses.
- Capability round-trip test: enable/disable persists across reopen; `? capability(X).` reflects state; default = empty.
- `scripts/run-stress.py` on the pinned workload → report file parses, schema fields present, two consecutive runs produce reports (values recorded, not asserted).
- Full workspace gates.

## Task increments

- **S0I1 — Capabilities** (risk: low): capabilities.rs, persistence, introspection, tests. Verify: capability tests + zlf-query suite.
- **S0I2 — Corpora + contracts note** (risk: low): corpus docs, result-contracts note, parser test. Verify: `corpus_parse` test.
- **S0I3 — Harness + baseline scripts** (risk: low): harness test, report schema, scripts. Verify: stress run produces a valid report; baseline recorded.

## Acceptance mapping

| Criterion | Verified by |
|---|---|
| 1. fresh db reports no capabilities | capability tests |
| 2–3. corpora contents | corpus docs + parser test |
| 4. harness report matches schema | stress run |
| 5. baseline recordable and diffable | scripts + recorded baseline |

## Risks and rollback

- **Benchmark noise** → no absolute assertions; reports carry commit/dataset context.
- **Scope creep into S2/S3 mechanisms** → S0 ships only measurement and conventions; any mechanism work opens its own child track.
- **Rollback** → all S0 artifacts are additive and isolated; deleting them restores prior state with no runtime impact.
