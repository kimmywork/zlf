---
status: done
scope_type: standalone
created: 2026-07-15
version: 2
---

# Change Note v2 — Challenge Corrections

## What changed

Two demonstrated defects found by the post-delivery challenge (`/challenge`) and fixed:

1. **`-0.0` normalization removed.** The store previously normalized `-0.0` to `0.0` before hashing and persisting. Because WAM constant unification is string-strict over type-tagged encodings (`$f:-0` != `$f:0`), querying the exact written literal `? a(-0.0, b, c).` returned no answer. Terms are now stored bit-exactly (non-finite floats still rejected), so `-0.0` and `0.0` are distinct facts and each matches only its own literal.
2. **Deduplication moved from JSON rendering to term level.** `ZlfDatabase::execute_terms` deduped rows by their rendered JSON, which collapsed distinct `Term::Atom("x")` and `Term::String("x")` bindings into one answer even though two facts were stored. Solutions are now deduped on the canonical serialization of their `Term` bindings before JSON rendering (`helpers::dedupe_solutions`), so atom/string facts both answer while genuine duplicates still collapse.

## Affected surfaces

- `crates/zlf-prolog/src/wam/storage/fact_store.rs` (`normalize_term` -> `validate_finite`, bit-exact storage)
- `crates/zlf-query/src/helpers.rs` (`dedupe_solutions` replaces `dedupe_results`) and `lib.rs` (`execute_terms`)
- Tests: `fact_store.rs` (bit-exact negative-zero + non-finite rejection), new `crates/zlf-query/tests/fact_store_edge.rs` (bound compound/object, atom-vs-string dedupe, int/float strictness, -0.0 round-trip, object key order)
- Design: `solution-design-v1.md` D2 updated

## Evidence

- `cargo test -p zlf-query --test fact_store_edge` — 5/5
- `cargo test -p zlf-prolog --test fact_store` — 16/16; `--test fact_store_wam` — 10/10
- Full gates re-run: `cargo fmt --all`, `check-rust-size.py`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (see delivery record v1 addendum)
