---
status: done
scope_type: standalone
created: 2026-07-15
version: 1
---

# Change Note — P/3 Edge-Shortcut Removed; General FactStore Added

## What changed

1. **Removed behaviour**: the unreserved `P/3` edge shortcut with properties is no longer an edge write. `knows(alice, bob, { since: 2024 }).` previously created a graph edge with properties; it is now a durable logical fact in the general FactStore. Property-bearing edges use only the canonical form `edge(alice, knows, bob, { since: 2024 }).`
2. **Added behaviour**: unreserved ground facts of arity >= 3 (e.g. `impart(zlf, katurupi, tongtong).`) are persisted in the FactStore with content-addressed identity, idempotent re-apply, predicate-scoped queries, and `retract`/`retractall` support. They survive reopen and participate in table invalidation.
3. **Rejections**: non-ground logical facts and writes colliding with reserved `(name, arity)` pairs (builtin/index/graph-algorithm/graph-view predicates, plus `node`/`label`/`property`/`edge` names at arity >= 3) fail with dedicated errors (`NonGroundFact`, `ReservedPredicate`).
4. **Semantics documented**: `asserta`/`assertz` on logical facts have no clause-order guarantee (identity-keyed); iteration is canonical key order.

## Affected surfaces

- REPL direct fact input, `asserta/1`, `assertz/1`, `retract/1`, `retractall/1`, and JSON-over-STDIO/HTTP bare fact statements (`query_prolog` now routes ground unreserved P/3+ statements to the FactStore instead of `StorageRuleStore`).
- Offline bulk packs remain graph-only: P/3+ inputs fail loudly (`unsupported storage fact`).
- `current_predicate/1` and the predicate registry now enumerate FactStore predicates as `PredicateKind::LogicalFact`.

## Compatibility and migration

- No data migration: existing graph edges on disk stay graph edges. Callers that previously used the P/3 shortcut to create property edges must switch to canonical `edge/4`.
- Preserved unchanged: `P/1` label shortcuts, `prop_*/2` property shortcuts, `P/2` edge-type shortcuts (including `edge/2`-style shortcut writes), and all canonical `node`/`label`/`property`/`edge` forms.
- Rollback: revert the routing arms in `fact_routing.rs` and `fact_key.rs`; `fact:` records are isolated under their own prefix and inert without a provider.

## Evidence

- Design: `solution-design-v1.md` (gate passed, `review-feedback-design-v1.md`)
- Tests: `crates/zlf-prolog/tests/fact_store.rs` (14), `fact_store_wam.rs` (9), updated `storage_wam_provider.rs` and `bulk_pack.rs`, `crates/zlf-query/tests/fact_store_e2e.rs` (8).
