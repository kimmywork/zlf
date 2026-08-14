# Result Contracts (frozen, 2026-07-15)

Verified current guarantees over result ordering and dedupe, frozen as the oracle for later slices (S4 delta maintenance must preserve them; any change requires a change note).

1. **Logical facts** (`FactStore`): iteration order = RocksDB key order = canonical identity order (`fact:v1:{len}:{name}/{arity}:{identity}`); re-applying an identical fact is a no-op (one record, one answer). See `crates/zlf-prolog/src/wam/storage/fact_store.rs`.
2. **Solution dedupe** (`ZlfDatabase::execute_terms`): dedupe happens at term level (`dedupe_solutions`, canonical serialization of non-`_` bindings) before JSON rendering, so distinct terms that render identically (Atom `x` vs String `"x"`) both answer. See `crates/zlf-query/src/helpers.rs`.
3. **Graph providers** (`StorageFactProvider`): facts materialize from storage scans; scans are prefix-ordered (RocksDB), so within a predicate the answer order is deterministic key order.
4. **Tabled answers**: fixpoint order as materialized by `run_fixpoint` into the table's answer list; persisted tables reload that order. See `crates/zlf-prolog/src/wam/tabling/`.
5. **Proof**: opt-in (`query_prolog_with_proof`); disabled by default, contributes no answers or order. Proof mode supports top-level tabled queries with one shallow `ProofKind::Table` node per answer (deep per-derivation provenance deferred to S3/S8); non-tabled queries produce full derivation trees as before.

Consumers: S1 (stratified negation must not reorder answers), S4 (delta maintenance must produce oracle-equivalent answers with deterministic order and preserve dedupe).
