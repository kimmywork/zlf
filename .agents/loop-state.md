# Loop State: zlf

**Updated:** 2026-07-15
**Autonomy:** full
**Current phase:** delivered (general-fact-store)

## Active Track

`docs/track/2026-07-15-03-general-fact-store/` — **DELIVERED** (`delivery-record-v1.md`, final status: delivered).

Goal: add a durable `FactStore` for ground Prolog facts that cannot be represented as the existing graph shortcuts, while preserving the graph-native meaning of unary labels and binary relationships.

Primary source:

- `docs/track/2026-07-15-03-general-fact-store/requirements-v1.md`

## Paused Track

`docs/track/2026-07-15-01-code-indexing/` — solution design was ready; this is the next track to resume.

## Delivery Topology (general-fact-store)

| Stage | Status | Responsibility |
|---|---|---|
| solution-design | done | canonical term identity encoding, RocksDB key layout, write/read/retract routing, provider wiring, invalidation, introspection |
| implementation | done | FactStore storage + provider + routing + tests |
| delivery-acceptance | done | all 7 acceptance criteria verified; full workspace gates green; delivery record written |

## Next Action

None for the general-fact-store track. Resume `docs/track/2026-07-15-01-code-indexing/` (solution design ready) when starting new work.

## Deferred / Non-goals (general-fact-store)

- Arbitrary logical `P/0`, `P/1`, or `P/2` facts.
- A second Prolog evaluator, an AST-rule runtime, or runtime-only fact storage.
- Automatic reification of every fact as user-visible graph nodes/edges.
- BM25, vector, temporal, or graph traversal indexes over `FactStore` terms.
- Declared predicate properties (separate future track).

## Follow-ups (from delivery record)

- [ ] Propagate `retractall` fact-write errors instead of `unwrap_or(false)` (pre-existing pattern in `dynamic.rs`).
- [ ] Optional: align reserved-name error type between write and retract paths.
- [ ] Deferred: per-argument lookup index, caller-variable instantiation on retract, logical facts in offline bulk packs, JSON-mode alignment of graph-form bare statements.

## Challenge outcome (2026-07-15)

Post-delivery `/challenge` found two demonstrated defects; both fixed and re-verified (`change-note-v2-challenge-corrections.md`, delivery record addendum): -0.0 normalization removed (bit-exact storage), term-level dedupe replaces JSON-level dedupe. Full gates re-run green (workspace tests exit 0, 76 suites). Track remains delivered.
