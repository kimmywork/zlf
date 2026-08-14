# Delivery Record v1: General Prolog Fact Store

## Summary

Delivered the durable `FactStore` for unreserved ground Prolog facts of arity >= 3, per `requirements-v1.md` and `solution-design-v1.md`. Writes, queries, and retraction route through a single syntactic routing table; facts are content-addressed under `fact:v1:{len}:{name}/{arity}:{identity}` in the existing RocksDB database and served through the existing single WAM runtime via a read-only `FactStoreProvider`. The former `P/3` edge shortcut with properties is removed (canonical `edge/4` only); JSON/HTTP bare-fact statements now land in the FactStore; bulk packs remain graph-only and reject P/3+ loudly. Design gate and implementation gate both passed independent review (no critical/major).

## Source Artifacts

- Requirements: `docs/track/2026-07-15-03-general-fact-store/requirements-v1.md` (3 contract clarifications confirmed with the author)
- Solution design: `solution-design-v1.md`; design review: `review-feedback-design-v1.md` (PASSED)
- Implementation review: `review-feedback-impl-v1.md` (PASSED; 2 minors fixed, 3 documented)
- Change note: `change-note-v1-p3-edge-shortcut.md`

## Changed Areas

- `zlf-prolog`: new `wam/storage/fact_store.rs`, `fact_match.rs`, `fact_routing.rs`, `wam/providers/fact_store_provider.rs`; edited `fact_key.rs`, `fact_lowering.rs`, `storage_writer.rs`, `storage_retract.rs`, `builtins/dynamic.rs`, `metadata/predicate_registry.rs`, `providers/introspection.rs`, `tabling/{mod,terms}.rs`, `engine/error.rs`, `wam/mod.rs`
- `zlf-query`: `lib.rs` (provider wiring + D9 RuleDef routing), `proof.rs`, `registry.rs`
- `zlf-cli`: REPL help examples
- Docs: `docs/usage-guide.md` (logical facts section), `AGENTS.md`
- Tests: `crates/zlf-prolog/tests/fact_store.rs` (15), `fact_store_wam.rs` (10), updated `storage_wam_provider.rs` + `bulk_pack.rs`, `crates/zlf-query/tests/fact_store_e2e.rs` (8)

## Acceptance Results

| Acceptance | Result | Evidence |
|---|---|---|
| 1. `impart/3` persists, exact + partial queries, survives reopen | pass | `fact_store_e2e.rs::impart_persists_queries_and_survives_reopen`; `fact_store.rs::facts_survive_reopen` |
| 2. `a(b,b,d)` vs `a(b,d,b)` distinct; duplicate re-insert = one answer | pass | `fact_store.rs::distinct_identities_do_not_collide`, `fact_store_e2e.rs::distinct_facts_stay_distinct_and_duplicates_give_one_answer`, `fact_store_wam.rs::duplicate_assert_yields_single_answer` |
| 3. Nested/scalar terms round-trip | pass | `fact_store.rs::nested_terms_round_trip` (compound/list/object/atom-vs-string/int-vs-float), `fact_store_e2e.rs::nested_terms_round_trip_through_json` |
| 4. `retract(impart(...))` removes; absent after reopen | pass | `fact_store_e2e.rs::retract_removes_fact_and_stays_absent_after_reopen`, `fact_store.rs::delete_*` |
| 5. `node(zlf).` / `knows(zlf, tongtong).` keep node/edge semantics | pass | `fact_store_e2e.rs::graph_shortcuts_keep_node_and_edge_semantics`, `fact_store_wam.rs::graph_shortcuts_preserved_for_unary_and_binary`, existing suites |
| 6. `edge/4` with props creates property edge; `knows/3` with props does not | pass | `fact_store_wam.rs::r5_shortcut_with_props_is_logical_fact_not_edge`, `fact_store_e2e.rs::edge4_creates_property_edge_but_shortcut_with_props_does_not`, rewritten `storage_wam_provider.rs` |
| 7. Storage/provider tests: direct writes, asserta/assertz, retraction, reopen, duplicates, malformed/non-ground, no-unrelated-scan | pass | `fact_store.rs` (non-ground/reserved/arity/corruption/mismatched-identity/adversarial-name prefix tests), `fact_store_wam.rs` (asserta/assertz, retract/retractall, wildcard consistency, loud errors), `bulk_pack.rs::compiler_rejects_logical_facts` |

## Verification Evidence (fresh, 2026-07-15)

- `cargo test --workspace` — **exit 0**, 75 test-result suites all `ok`
- `cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines` — pass
- `cargo fmt --all` — pass
- `python3 scripts/check-rust-size.py` — pass (new files: fact_store.rs 244, fact_routing.rs 98, fact_match.rs 91, fact_store_provider.rs 30; tests <= 400)
- Focused re-runs: `fact_store` (15), `fact_store_wam` (10), `fact_store_e2e` (8), `storage_wam_provider` (10), `bulk_pack` (5), plus full `zlf-prolog`, `zlf-query`, `zlf-cli`, `zlf-storage` suites

## Review Results

### Spec Fit

**pass** — all 7 acceptance criteria verified; non-goals respected (no P/0–P/2 logical facts, no second evaluator, no reification, no FactStore indexes, no data migration); change note records the intentional P/3 behavior change; design refinement during implementation (reserved check narrowed to the logical branch to preserve `edge/2` shortcut writes relied on by the tabling suite) is documented in `solution-design-v1.md` D3 and `review-feedback-design-v1.md` issue 1.

### Format Fit (software)

**pass** — repo conventions followed (raw key API, bincode, FNV stable-id, prefix scans, rule-store-shaped store objects); single write choke point; read-side provider passive; file-size policy satisfied; clippy/fmt/size gates green.

## Known Risks

- None blocking. Identity uses FNV-1a placement hashes with full-term equality verification on read/write, so collisions cannot silently merge facts; the `v1` key prefix versions the encoding for future migration.

## Follow-ups

- [ ] Propagate `retractall` fact-write errors instead of `unwrap_or(false)` (pre-existing pattern in `dynamic.rs`, recorded in impl review issue 5).
- [ ] Optional: align reserved-name error type between write (`ReservedPredicate`) and retract (`Provider("unsupported storage fact")`) paths.
- [ ] Deferred per design: per-argument lookup index, caller-variable instantiation on retract, logical facts in offline bulk packs, JSON-mode alignment of graph-form bare statements, declared predicate properties (separate future track).

## Final Status

delivered

---

# Addendum — Post-delivery Challenge (`/challenge`)

The user requested an adversarial review of the delivered implementation. Two demonstrated defects were found and fixed (see `change-note-v2-challenge-corrections.md`):

1. `-0.0` normalization made the exact written literal query miss (`a(-0.0, b, c).` stored as `0.0`, query with `-0.0` returned nothing). Fixed by bit-exact storage.
2. JSON-level dedupe collapsed distinct `Atom("x")` / `String("x")` facts into one answer. Fixed by term-level dedupe (`dedupe_solutions`) before rendering.

Verified passes (fresh): bound compound/object argument matching, atom/string both answering, int/float type-strict bindings, -0.0 exact-literal round-trip, positional object key order (`crates/zlf-query/tests/fact_store_edge.rs`, 5 tests). Recorded acceptable trade-offs: rule-shadows-provider semantics (pre-existing, documented), O(total facts) registry scan per mutation (same pattern as the rule store), object key-order sensitivity (consistent with identity), retractall error-swallow (pre-existing follow-up).

Post-fix evidence (fresh): `cargo fmt --all` pass; `check-rust-size.py` pass; `cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines` pass; `cargo test --workspace` exit 0 (76 suites). Acceptance criteria 1–7 still pass.

Final status after challenge: **delivered** (corrected).
