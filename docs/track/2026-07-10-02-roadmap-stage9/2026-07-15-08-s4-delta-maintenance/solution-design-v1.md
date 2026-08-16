---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S4 — Delta Table Maintenance: Solution Design

## Goal and source requirements

Source: child `requirements-v1.md`. Deliver increment **S4a — insert-delta incremental maintenance**; S4b (delete support) follows.

## Design decisions

### D1. Insert vs delete classification — chosen

The mutation path already distinguishes fact writes from retraction. `ZlfDatabase::apply_fact` (insert) and the retract path (delete) route through `table_manager` invalidation; S4a adds the kind to that call:

- `TableManager::invalidate_facts_inserted(&[FactKey])` — marks affected tables `Stale` and records, per table, a `pending_insert_delta: Vec<Term>` (the inserted fact terms) with `incremental = true`.
- `invalidate_facts_deleted` / rule changes — mark `Stale` with `incremental = false` (full recompute).

`TableStore`/`TableEntry` gains `pending_delta: Vec<Term>` and `incremental: bool` (default `false`), reset on `complete`.

### D2. Incremental resume — chosen

In `evaluate_tabled`, when the table is `Stale` and `incremental`:

1. Load the persisted complete answers as the **base** (from the backend, same load path `cached_rows` uses).
2. Seed the fixpoint with `base ++ pending_delta` and run the existing semi-naive `run_fixpoint` — the base answers are already fingerprint-deduped, so only genuinely new derivations propagate.
3. Publish via `complete` (same atomic path), resetting `pending_delta`/`incremental`.

Otherwise (no base, non-incremental, or delete/rule invalidation), the existing full-recompute path runs unchanged.

### D3. Oracle-equivalence and determinism — chosen

Because `run_fixpoint` is monotone and semi-naive, seeding with the base answers plus the inserted facts produces exactly the same answer set as a full recompute (same fingerprints, same deterministic insertion order). The differential tests in `stratified_tabling`-style oracles assert this. Any divergence is a bug and falls back to full recompute.

### D4. Metrics — chosen

`TableMetricsSnapshot` gains `delta_resumes: u64` and `full_recomputes: u64`, recorded at `evaluate_tabled`.

## Deliverable structure

| Component | File | Change |
|---|---|---|
| Entry kinds + pending delta | `wam/tabling/manager.rs`, `store.rs` | edit |
| Classification | `zlf-query/src/table.rs` (invalidate_fact), `zlf-query/src/lib.rs` (apply_fact), retract path | edit |
| Incremental resume | `wam/tabling/evaluator.rs` (`evaluate_tabled`) | edit |
| Metrics | `wam/tabling/manager.rs` | edit |
| Tests | `crates/zlf-prolog/tests/delta_maintenance.rs` | new |

## Verification methods

- Differential oracle: insert a fact into a tabled transitive closure; assert answers == fresh full recompute and `delta_resumes == 1`.
- Delete → `full_recomputes == 1`, answers == fresh recompute.
- Rule change → full recompute.
- Reopen + insert → oracle-equivalent.
- Full gates + S0 baseline.

## Task increments

- **S4I1 — classification + metrics + pending delta** (risk: low): manager/store fields, `invalidate_facts_inserted`, metrics, zlf-query wiring. Verify: unit tests.
- **S4I2 — incremental resume in `evaluate_tabled`** (risk: medium): base load + seeded fixpoint. Verify: differential oracle tests + full tabling suite.

## Acceptance mapping

| Criterion | Verified by |
|---|---|
| 1–2. insert → delta resume / delete → full recompute, oracle-equal | `delta_maintenance.rs` differential tests |
| 3. rule change → full recompute | ditto |
| 4. reopen + insert oracle-equal | ditto |
| 5. existing tabling tests unchanged | full gates |

## Risks and rollback

- **Unsound resume** → oracle tests gate; fallback is the existing full path.
- **Delete correctness** → out of S4a.
- **Rollback** → remove the `Stale && incremental` branch in `evaluate_tabled`; the rest is inert.
