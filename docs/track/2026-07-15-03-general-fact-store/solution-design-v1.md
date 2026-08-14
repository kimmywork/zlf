---
status: done
scope_type: standalone
created: 2026-07-15
version: 1
---

# General Prolog Fact Store — Solution Design

## Goal and source requirements

Source: `requirements-v1.md` (status `in_progress`, clarified with the author on 2026-07-15).
Deliver a durable `FactStore` for unreserved ground Prolog facts of arity >= 3, preserving graph-native semantics for unary labels and binary relationships, through the single existing WAM runtime and RocksDB storage.

The three contract clarifications confirmed with the author are binding:

1. retract/retractall narrow candidates by predicate key, match by structural unification, `retract/1` removes the first match in canonical key order, `retractall/1` removes all matches.
2. `(name, arity)` pairs registered as builtin / index / graph-algorithm / graph-view predicates (plus the canonical graph names `node`/`label`/`property`/`edge` at any arity) are reserved; writing a logical fact that collides is rejected with a clear error.
3. `asserta`/`assertz` store logical facts by identity with no clause-order semantics; iteration order is canonical key order (documented).

## Design principles

1. **Syntactic determinism.** Routing depends only on the fact term, never on current database content or write order.
2. **One write choke point.** All write/retract routing happens inside the `StorageFactWriter` surface (`apply_fact` / `retract_fact`); REPL, CLI, and WAM `asserta`/`assertz`/`retract` already funnel through it.
3. **Identity-first.** Fact identity is a versioned, content-derived canonical encoding; re-applying an identical fact is a no-op.
4. **No silent traps.** Non-ground facts and reserved-name collisions fail loudly with dedicated errors.
5. **Read side stays passive.** `FactProvider` remains read-only; mutations go through existing writer hooks and invalidation.
6. **Reuse repository conventions.** RocksDB raw key API with `scan_prefix`, `bincode` serialization, the FNV-1a `stable_id` fingerprint convention, rule-store-shaped store objects, prefix-isolated keys.
7. **Bounded reads.** Provider lookup narrows by predicate key prefix before any term matching (R6).

## Design decisions and rationale

### D1. Storage location and key layout — chosen

Facts live in the existing RocksDB database, keyed under a versioned prefix:

```text
fact:v1:{name_len}:{name}/{arity}:{identity:016x}
```

- `{name_len}` is the UTF-8 byte length of the predicate name in decimal. It makes the predicate prefix unambiguous even when a predicate name itself contains `/` or `:` (e.g. `foo/3:x/1` cannot be confused with `foo/3`), so `scan_prefix` can never leak a neighbouring predicate (R6).
- `{identity:016x}` is the FNV-1a fingerprint of `bincode::serialize(&normalized_term)`, reusing the repository's `stable_id` convention from `wam/metadata/proof.rs`.
- `v1` versions the encoding so a future track can migrate the canonical form without ambiguity.
- Value bytes: `bincode::serialize(&normalized_term)` — the complete ordered term tree including predicate functor and arity.

Rejected:
- Sequential/timestamp ids (rule-store style): not content-derived; breaks R2's deterministic identity for re-apply and retract.
- Storing each fact as a compiled WAM program clause: heavier, couples identity to codegen, and rule clauses already have their own semantics.
- A single global facts bucket scanned in full: violates R6.

Hash-collision safety (R2 "must not collide"): the key fingerprint is only a placement hint. On write, if the key exists, the stored term is deserialized and compared: equal => idempotent no-op; different => error (identity collision, never silent overwrite). On read, entries whose key fingerprint does not match the recomputed fingerprint are skipped. Semantic equality is therefore exact, not probabilistic.

### D2. Canonical term identity — chosen

- Encoding is the type-tagged, order-preserving `bincode` serialization of the `Term` tree: `Atom` vs `String` vs `Integer` vs `Float` vs `Compound` vs `List` vs `Object` are distinct variants, so `a("x")` != `a(x)` and `a(1)` != `a(1.0)`.
- Argument order and repeated arguments are preserved by construction: `a(b, b, d).` and `a(b, d, b).` have distinct identities.
- Terms are stored bit-exactly — no value normalization (challenge correction, 2026-07-15: the earlier `-0.0 -> 0.0` normalization was removed because WAM unification is string-strict over type-tagged constants, so a normalized store made the exact literal `? a(-0.0, b, c).` miss the fact written as `a(-0.0, b, c).`). `-0.0` and `0.0` are distinct facts and each matches only its own literal. Non-finite floats are rejected.
- Ground enforcement: any `Term::Variable` at any depth rejects the write (R1). Objects and lists round-trip structurally, including order.

### D3. Routing contract — chosen

New `wam/storage/fact_routing.rs` owns the entire syntactic routing table; `fact_lowering.rs` keeps only graph lowering. Routing:

| Form | Route |
|---|---|
| `node/1..3`, `property/3`, `edge/3..4` | graph storage (unchanged) |
| unreserved `P/1` | label shortcut (unchanged) |
| `prop_*/2` | property shortcut (unchanged) |
| unreserved `P/2` | edge shortcut (unchanged) |
| unreserved ground `P/N`, `N >= 3` | `FactStore` logical fact |
| non-ground `P/N` (any form) | explicit error (R1) |
| reserved `(name, arity)` on the logical branch (builtin/index/graph-algorithm/graph-view registrations + `node`/`label`/`property`/`edge` names at arity >= 3) | explicit error (clarification 2) |

Note on canonical names in shortcut positions (implementation refinement, 2026-07-15): the reserved check applies only to the logical branch (`N >= 3`). P/1 and P/2 shortcut writes keep their pre-existing behavior byte-for-byte, including `edge(a, b).` (edge type `"edge"` — relied on by the tabling test suite) and the `label(a, b).` fall-through (edge type `"label"`). Those are preserved legacy graph shortcuts, not logical facts, so clarification 2 is not violated (it governs logical fact writes). Canonical names at arity >= 3 without a canonical arm (`node/4+`, `label/3+`, `property/4+`, `edge/5+`) are rejected as reserved.

Removed behaviour (R5): the arm `(name, [source, target, props]) => edge` in `lower_fact` is deleted; `knows(alice, bob, { since: 2024 }).` is now a logical fact, never an edge. Property-bearing edges use only canonical `edge/4`.

Reserved set construction: `builtin_predicates()` ∪ `index_predicates()` ∪ `graph_algorithm_predicates()` ∪ `graph_view_predicates()` by exact `(name, arity)`, plus the four canonical names at any arity. This covers `edge_id/4`, `bm25/3`, `vector_similar/3`, `temporal_between/3`, `functor/3`, `append/3`, `call/3..8`, `set_node_property/3`, `set_edge_property/3`, and blocks confusing `node/4+` facts.

### D4. Retract routing — chosen

Single classifier: `route_retract(term)` is the only entry point used by `StorageFactWriter::retract_fact`. For graph forms it delegates to the existing `term_to_delete_pattern`; for unreserved `P/N, N >= 3` it returns `RetractRoute::Logical { key, pattern }` (with the reserved check applied first). `DeletePattern` stays as the graph-only vocabulary; the `Logical` pattern is carried inside `RetractRoute` in `fact_routing.rs`, so there are no two parallel classifiers to drift apart. Verified: `StorageFactWriter::retract_fact` is the only production caller of `term_to_delete_pattern` today.

For logical routes, `StorageFactStore::delete_fact(pattern, remove_all)`:

- Candidates = `scan_prefix` of the predicate's key prefix only (R6).
- `match_pattern` performs structural matching with `_` and named-variable consistency within the pattern (e.g. `a(X, X)` matches `a(b, b)` but not `a(b, c)`); caller registers are not instantiated, matching the existing graph-retract convention.
- `retract/1` deletes the first match in canonical key order and fails if none; `retractall/1` deletes all matches (clarification 1). The builtin wiring is explicit: `retract_term` already passes `always_succeed` (true for `retractall`); the logical arm maps it to `delete_fact(pattern, remove_all = always_succeed)`.

### D5. Read path — chosen

New `FactStoreProvider` implements `FactProvider::facts_for(key)` and delegates to `StorageFactStore::facts_for(key)`, which scans only the predicate's key prefix, deserializes, and returns the stored ground terms. Arity < 3 and reserved keys return empty. The WAM engine already consults the composite provider for predicates without a compiled clause (`dispatch_call` -> `try_provider_call`), so bound and partially bound goals unify through the existing machinery — no engine changes. Per-argument narrowing beyond the predicate prefix is deferred (not required; R6 satisfied).

Pre-existing shadowing semantics are preserved, not changed: a compiled rule for `P/N` takes precedence over provider facts for the same key (`program.entry` is tried first in `dispatch_call`), exactly as it already does for graph-backed facts. Rules calling `P/N` in their bodies still see provider facts.

### D6. Invalidation and introspection — chosen

- `FactKey::Logical { predicate: String, arity: usize, identity: String }` added; `term_to_fact_key` returns it for unreserved ground `P/3+` (the obsolete `(name, [source, target, _]) => Edge` arm is removed). Single-source identity: one `pub(crate) fn logical_identity(term: &Term) -> String` in `fact_store.rs` performs normalization + FNV-1a hash, and BOTH `StorageFactStore::put_fact` and the `term_to_fact_key` Logical arm call it — with a unit test asserting the two agree, so `invalidate_facts` can never miss on stale-string divergence. Invariant: `term_to_fact_key` returns `Some(Logical)` only when every argument is ground, so the identity is the same as at write time; non-ground retract patterns (e.g. `retract(impart(zlf, _, _))`) return `None` and fall back to predicate-level invalidation in `collect_mutation_predicates` — the existing mechanism that skips predicate invalidation only when a precise fact key exists. `ZlfDatabase::invalidate_fact` then feeds the existing `table_manager.invalidate_facts` and `invalidate_predicates` hooks unchanged — tabling reverse-dependency fingerprints serialize `FactKey` (`tabling/reverse.rs::serialized_fingerprint`), so no tabling change is needed.
- `PredicateKind::LogicalFact` added; `populate_registry` scans the `fact:` prefix for distinct `(name, arity)` pairs; `predicate_keys()` (used by `current_predicate/1`) extends with the same scan. Consistent with the rule store, which is scanned the same way.
- Indexes (BM25/vector/temporal) are non-goals over logical facts; `catch_up_indexes()` remains a no-op for them.

### D7. Reopen, transactions, errors — chosen

- Reopen: nothing special; facts are plain RocksDB records read on demand (R3/R6). Tested explicitly.
- Atomicity: one fact = one `put_raw` / `delete_raw` (single RocksDB write); a failed write leaves nothing partially visible. The `fact:` prefix is not in `validate_raw_key`'s blocked list, so the raw API accepts it.
- Errors: two dedicated `WamError` variants — `NonGroundFact` and `ReservedPredicate { name, arity }` — so CLI/REPL surfaces precise messages instead of generic provider strings.
- Ground check reuses the existing `pub(crate) is_ground` from `wam/tabling/terms.rs` (one of the three existing helpers; no new traversal code).

### D8. Bulk pack boundary — chosen

`bulk_pack` is an offline graph-bulk compiler that calls `lower_fact` directly (`bulk_pack/compiler.rs:88`) and validates record keys against a graph-only allowlist (`bulk_pack/loader.rs`). Logical facts are not part of its contract in this increment: P/3+ inputs to bulk pack fail with a clear "unsupported storage fact" error instead of silently becoming edges (the old P/3 edge arm is removed there too). Requirements R3's write surfaces (asserta/assertz, direct REPL/CLI input, retract) do not include bulk pack, so this is an explicit, loud exclusion, not a routing divergence.

Deferred: teaching bulk pack logical facts would require emitting raw `fact:` records, extending the loader key allowlist, and bumping `STORAGE_KEY_VERSION`. Revisit only when offline bulk loading of logical facts is requested.

### D9. JSON/HTTP direct fact input — chosen

`ZlfDatabase::query_prolog` currently classifies any bare `term.` statement as `Query::RuleDef` with an empty body and stores it as a compiled rule (`store_rule`) — including facts that the routing table assigns to storage. That violates R3 for the JSON-over-STDIO/HTTP surfaces: a bare `impart(zlf, katurupi, tongtong).` would become a timestamp-identity rule artifact that `retract/1` can never remove.

Chosen: in `query_prolog`, an empty-body `RuleDef` whose head is a ground unreserved `P/N, N >= 3` term routes through `apply_fact` (FactStore) instead of `store_rule`. Non-ground heads keep today's rule semantics (they are rejected by R1 as facts and only make sense as rules). This is minimal: `P/1`/`P/2`/canonical-form bare statements in JSON mode keep their pre-existing rule-store behavior, which is out of scope for this track.

Deferred: full JSON-mode alignment of `node/edge/...` bare statements with the storage-routing table (they would start creating graph entities) — a separate compatibility decision, not part of this increment.

## Deliverable structure / components

All in existing crates; no new crates, no new dependencies.

Verified call surfaces (grep over the workspace, recorded here so the table cannot silently omit a write/composite site): `lower_fact` has exactly two callers — `storage_writer.rs::apply_fact` and `bulk_pack/compiler.rs:88` (D8); production `CompositeFactProvider` builders are exactly two — `zlf-query/src/lib.rs::execute_terms` and `zlf-query/src/proof.rs` (tests build their own). Supporting claims: rule-store keys carry a nanos timestamp identity (`rule_store.rs::next_id`), tabling reverse-dependency keys fingerprint `FactKey` via `bincode` (`tabling/reverse.rs::serialized_fingerprint`), and raw `fact:` puts emit no outbox events, so `catch_up_indexes` is a no-op for logical facts.

| Component | File | Change |
|---|---|---|
| Canonical encoding + store | `crates/zlf-prolog/src/wam/storage/fact_store.rs` | new: `StorageFactStore` (put/facts_for/delete/predicate_keys), key + identity helpers |
| Routing | `crates/zlf-prolog/src/wam/storage/fact_routing.rs` | new: `route_fact_write`, `route_retract`, reserved-set + ground validation |
| Fact keys | `crates/zlf-prolog/src/wam/storage/fact_key.rs` | edit: `FactKey::Logical`, remove P/3-edge arm; `DeletePattern` stays graph-only (logical patterns live in the router) |
| Writer / retract | `crates/zlf-prolog/src/wam/storage/storage_writer.rs`, `storage_retract.rs` | edit: route through router; graph arms unchanged |
| Provider | `crates/zlf-prolog/src/wam/providers/fact_store_provider.rs` | new: `FactStoreProvider` |
| Errors | `crates/zlf-prolog/src/wam/engine/error.rs` | edit: 2 variants |
| Metadata | `crates/zlf-prolog/src/wam/metadata/predicate_registry.rs` | edit: `PredicateKind::LogicalFact` |
| Builtins | `crates/zlf-prolog/src/wam/builtins/dynamic.rs` | edit: `predicate_keys` includes fact keys |
| Exports | `crates/zlf-prolog/src/wam/mod.rs` | edit |
| Wiring | `crates/zlf-query/src/lib.rs` (execute_terms, `query_prolog` RuleDef routing per D9), `src/proof.rs`, `src/registry.rs` | edit: add provider to composites, register logical keys, route ground P/3+ RuleDefs to apply_fact |
| Bulk pack | `crates/zlf-prolog/src/bulk_pack/` | no edit: inherits `lower_fact` narrowing; P/3+ now errors loudly (D8) |
| Tests | `crates/zlf-prolog/tests/fact_store.rs`, `fact_store_wam.rs`; update `storage_wam_provider.rs`; `crates/zlf-query/tests/fact_store_e2e.rs` | new/update |
| Docs | `docs/usage-guide.md`, REPL help, `AGENTS.md` | edit: logical facts section, edge/4-only note |

## Contract-first interfaces

```rust
// fact_store.rs — the durable surface
pub struct StorageFactStore<'a> { storage: &'a Storage }
impl StorageFactStore<'_> {
    pub fn new(storage: &Storage) -> StorageFactStore<'_>;
    pub fn put_fact(&self, fact: &Term) -> WamResult<bool>;          // false = already present (idempotent)
    pub fn facts_for(&self, key: &PredicateKey) -> WamResult<Vec<Term>>;
    pub fn delete_fact(&self, pattern: &Term, remove_all: bool) -> WamResult<usize>;
    pub fn predicate_keys(&self) -> WamResult<Vec<PredicateKey>>;    // distinct (name, arity)
}
// single-source identity (normalize + FNV-1a over bincode), shared with fact_key.rs
pub(crate) fn logical_identity(term: &Term) -> String;

// fact_routing.rs — the syntactic routing table
pub enum RoutedFact { Graph(FactMutation), Logical(PredicateKey, Term) }
pub enum RetractRoute { Graph(DeletePattern), Logical(PredicateKey, Term) }
pub fn route_fact_write(term: &Term) -> WamResult<RoutedFact>;
pub fn route_retract(term: &Term) -> WamResult<RetractRoute>;        // delegates to term_to_delete_pattern for graph forms
pub fn is_reserved(key: &PredicateKey) -> bool;
pub fn is_ground(term: &Term) -> bool;
```

Behaviour contract (tested):

- `route_fact_write(impart(zlf, katurupi, tongtong))` => `Logical`.
- `route_fact_write(knows(alice, bob, { since: 2024 }))` => `Logical` (not an edge).
- `route_fact_write(edge(alice, knows, bob, { since: 2024 }))` => `Graph` edge write.
- `route_fact_write(bm25(a, b, c))` => `ReservedPredicate` error.
- `route_fact_write(impart(X, y, z))` => `NonGroundFact` error.
- `route_retract(impart(zlf, _, _))` => `Logical` wildcard pattern.

## Verification methods

- **Storage-level integration** (`fact_store.rs`): tempdir RocksDB; write / duplicate-write / delete / reopen / malformed / non-ground / reserved / prefix-narrowing assertions against raw `scan_prefix`.
- **WAM-level integration** (`fact_store_wam.rs`): `WamRuntime` + `CompositeFactProvider`; exact and partially bound queries, `asserta`/`assertz`, `retract`, `retractall`, P/1+P/2 regression.
- **E2E** (`fact_store_e2e.rs`, `zlf-query`): `ZlfDatabase` via REPL-style fact input and `query_prolog`; covers acceptance 1–6; reopen between write and query.
- **Quality gates**: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `python3 scripts/check-rust-size.py`, `cargo test --workspace` (incl. `zlf-prolog`, `zlf-query`, `zlf-cli`, `zlf-storage`). No Ollama/wiki dependencies needed.

## Task increments

Dependency graph: I1 -> I2 -> I3 -> I4 (strict chain; each gate = its tests pass).

- **I1 — Canonical encoding + `StorageFactStore`** (risk: low). Errors variants, `fact_store.rs`, storage tests. Verify: `cargo test -p zlf-prolog --test fact_store`.
- **I2 — Routing + retract + fact keys** (risk: medium; removes P/3 edge shortcut). `fact_routing.rs`, `fact_key.rs`, writer/retract edits, update `storage_wam_provider.rs` to canonical `edge/4`; add router unit tests + WAM-level fact store tests + a bulk-pack rejection test. Verify: `cargo test -p zlf-prolog --test fact_store --test fact_store_wam --test storage_wam_provider --test bulk_pack`.
- **I3 — Provider, wiring, introspection** (risk: low). `fact_store_provider.rs`, zlf-query composite + registry + D9 RuleDef routing, `predicate_keys`, `current_predicate/1` coverage, E2E tests (including `query_prolog("impart(zlf, katurupi, tongtong).")` as the JSON/HTTP seam). Verify: `cargo test -p zlf-prolog -p zlf-query` plus new E2E.
- **I4 — Docs + full gates** (risk: low). usage-guide logical-facts section, REPL help, AGENTS.md note, compatibility change note in track folder. Verify: full quality gates above.

## Acceptance mapping

| Criterion | Verified by |
|---|---|
| 1. `impart/3` persists, exact + partial queries, survives reopen | `fact_store_e2e.rs` |
| 2. Distinctness `a(b,b,d)` vs `a(b,d,b)`, duplicate => one answer | `fact_store.rs` identity vectors + WAM dedupe test |
| 3. Nested/compound/scalar round-trip | `fact_store.rs` round-trip vectors (nested compound, list, object, atom vs string, int vs float) |
| 4. `retract(impart(...))` removes; absent after reopen | `fact_store.rs` + `fact_store_e2e.rs` |
| 5. `node(zlf).` / `knows(zlf, tongtong).` unchanged | existing suites + explicit regression in `fact_store_wam.rs` |
| 6. `edge/4` with props creates edge; `knows/3` with props does not | `fact_store_wam.rs` / `storage_wam_provider.rs` (rewritten) |
| 7. Direct writes, asserta/assertz, retraction, reopen, duplicates, malformed/non-ground, no-unrelated-scan | `fact_store.rs` + `fact_store_wam.rs` + `fact_store_e2e.rs` |

## Risks and rollback

- **P/3 shortcut behaviour change** (intentional, R5): mitigated by explicit test rewrite, usage-guide/REPL/AGENTS notes, and the change note recorded at delivery. No silent misuse path remains because the removed form still parses but lands in `FactStore`.
- **Identity collision** (theoretical): mitigated by full-term equality verification on read and write — collisions cannot silently merge facts.
- **Scan breadth**: predicate prefix narrowing is structural (length-prefixed name), verified by a dedicated test with adversarial predicate names (`foo/3` vs `foo/3:x`).
- **Rollback**: revert routing arms in `fact_routing.rs` and `fact_key.rs`; `fact:` records are isolated under their own prefix and inert without a provider. No migration of existing data is needed in either direction.

## Deferred (revisit conditions)

- Per-argument lookup index over logical facts — revisit if `facts_for` shows measurable cost with large predicate fan-out.
- Caller-variable instantiation on `retract/1` of logical facts — revisit only if ISO-dynamic compatibility work demands it.
- Logical facts in offline bulk packs (raw `fact:` records + loader allowlist + `STORAGE_KEY_VERSION` bump) — revisit if offline bulk loading of logical facts is requested.
- Declared predicate properties (logical `P/1`, `P/2`, custom graph views) — separate future track per requirements.
