---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S1 — Stratified Negation: Solution Design

## Goal and source requirements

Source: child `requirements-v1.md` (review passed, author decision recorded: tabled negation enabled with a lower-stratum table-completion gate). Deliver a static stratification guarantee: signed dependency extraction, SCC/stratum computation, atomic rejection of non-stratified rule artifacts with structured diagnostics, persisted metadata with mutation/restart consistency, and the tabled-negation lift — all on the existing WAM/table execution path, no second evaluator.

## Design decisions

### D1. Extraction module — chosen

New `wam/storage/stratification.rs` owns polarity-aware extraction, independent of storage:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Polarity { Positive, Negative }
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SignedDependency { pub predicate: PredicateKey, pub polarity: Polarity }
pub fn extract_signed_dependencies(rule: &PrologRule) -> WamResult<Vec<SignedDependency>>;
```

The walker carries a parity bit and descends through meta-call wrappers at every depth:

- `\+`/1: walk argument with flipped parity.
- `call`/1, `once`/1: walk argument with unchanged parity; a **non-ground** argument is `WamError::NonGroundMetaCall` (new variant) — dynamic dispatch cannot be stratified statically (query-time `call/N` unaffected; no stored rules in the test suite use non-ground `call`).
- `,`/2, `;`/2: walk every component with unchanged parity (conjunction, disjunction).
- `->`/2: walk condition and then-branch with unchanged parity (stdlib `->`/2 is arity 2 — condition/then, no else branch).
- Other compounds: emit `SignedDependency { predicate, parity }` for the goal's predicate key.
- Atoms (P/0 goals): emit a P/0 dependency key (rules are P/1+ heads, so P/0 never matches a user head and is filtered below).
- Variables outside `call`: impossible in stored rules today (rules are stored as-is; a bare variable goal is currently compilable? if present, treat as non-ground meta-call error — same rule).

### D2. Graph, SCC, strata — chosen

New `wam/storage/strata.rs`:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NegativeCycle { pub predicates: Vec<PredicateKey>, pub clauses: Vec<String> }
pub struct StratificationReport {
    pub strata: BTreeMap<PredicateKey, usize>,
    pub violations: Vec<NegativeCycle>,
}
pub fn analyze(rules: &[CompiledRuleArtifact]) -> WamResult<StratificationReport>;
```

- Build the **signed** predicate graph from `extract_signed_dependencies` over all artifacts. Edge filtering: only predicates that have a user-rule clause participate (S1.1); edges to builtins/providers/introspection/graph-algorithm keys are dropped at graph build.
- Tarjan SCC over the filtered graph (predicates only). Any SCC with an internal negative edge produces a `NegativeCycle` (predicates in the SCC + clause ids of the involved artifacts). Multiple cycles are all reported, not just the first.
- Strata: condensation DAG over SCCs; `stratum = 0` if no negative outgoing edges, else `1 + max(stratum of negative targets)`. Reported per predicate.
- Extraction errors (non-ground meta-call) surface as `WamError::NonGroundMetaCall` (distinct from stratification violations — it is a per-rule syntax error, not a cycle).

### D3. Atomic enforcement — chosen

Enforcement lives at the single persistence choke point `StorageRuleStore::add_compiled_rule` (and `add_rule`):

1. Load existing artifacts (`all_rules`) + the candidate.
2. `analyze(all + candidate)`.
3. Non-empty violations → `WamError::NonStratified { cycles: Vec<NegativeCycle> }` — **nothing is written** (the existing code already writes only after successful serialization; the analysis runs before the put).
4. Extraction errors → `NonGroundMetaCall` — nothing is written.

Per-artifact enforcement means adding a rule that completes a negative cycle with existing rules fails atomically. Existing databases may already contain unstratified rules (no migration: enforcement applies to new writes only; `analyze_rules` exposes them). Removing a rule recomputes nothing eagerly — strata are derived on demand from persisted signed deps, and the existing `invalidate_predicates` path refreshes affected tables.

### D4. Persisted metadata — chosen

- Signed dependencies persist per artifact under `strat:{rule-storage-key}` — i.e. the rule record's own unique storage key (`rule:{name}/{arity}:{nanos}`) with the `rule:` prefix replaced by `strat:`. This pairs one-to-one with the rule record even when two identical rules share a stable clause id but have distinct nanos keys (review finding 5).
- The rule record and its strat record are written in the **same atomic batch** (`write_raw_batch` — already available in `Storage::raw`); `add_compiled_rule`'s single `put_raw` is converted to that batch, and `remove_rule`/`remove_rules_for` convert their per-key `delete_raw` loops to one batch including the paired `strat:` deletions (review finding 6 — an explicit conversion, not incidental). Strata are derived on demand and not persisted.
- Reopen: deps are read when analysis runs; a reopened store yields the same strata assignment (derived deterministically from identical inputs).
- `CompiledRuleArtifact` schema is untouched (no bincode migration risk).

### D5. Public API and diagnostics — chosen

- `ZlfDatabase::analyze_rules() -> Result<StratificationReport>` computes over the current store (read-only).
- `WamError::NonStratified { cycles }` and `WamError::NonGroundMetaCall` carry structured data; CLI/REPL surface them through the existing error printing (`Display` impls listing predicates and clause ids).
- Introspection extension (`rule_depends_on/2` polarity) is deferred — not required by the child acceptance.

### D6. Tabled negation lift — chosen

- Remove `\+` from `tabling/evaluator.rs` `UNSUPPORTED` (mutation builtins stay rejected).
- Keep the existing top-level materialization loop (`nested_table_facts`) **byte-for-byte** for positive top-level tabled goals — S1.6.4 ("tabled programs without `\+` behave as today").
- Add a `\+`-subtree pass: walk each rule body **descending only through `\+`/1** (any depth, flipping parity), and inside those subtrees descend through `call`/`once`/`;`/`->` wrappers (full walker, as in D1). For each plain tabled predicate found **outside the rule's recursive component**, force completion via `evaluate_tabled` and materialize its answers as facts into the answer runtime. Wrapper descent is confined to `\+` subtrees precisely so programs without `\+` see no change (review finding 2).
- The completion gate is an **explicit pre-check** (review finding 3): before calling `evaluate_tabled` on a negated tabled goal, look up the existing entry via `table_manager.lookup(TableKey)`; states `Evaluating` or `Failed` → error `WamError::Provider("tabling: negated table not complete: {key}")`; `Stale` or absent → proceed with normal (re)computation, exactly as the recompute path does today.
- After materialization, `\+ (Goal)` inside the answer runtime executes the existing stdlib NAF (`call(Goal), !, fail`) over the completed facts — absence semantics fall out of the current machinery. Negated **non-tabled** goals execute SLDNF over the non-tabled rules already present in the answer runtime (sound by the store-level guarantee).
- Soundness argument: store-level enforcement guarantees the negated tabled predicate is in a strictly lower stratum, hence its fixpoint terminates and completes independently; the evaluator forces that completion before the negating rule can produce answers.

### D7. Files and size budget

Implementation-time discoveries (recorded, no contract change):

- **Parser precondition**: the pest `term` grammar cannot parse `\+`/`;`/`->` in rule bodies, so negation syntax was previously query-only. `parse_rule` now falls back to the expression parser (`parse_body_terms`) only when the pest path fails — ordinary rule parsing is byte-for-byte unchanged (`parser/parser_rule.rs`).
- **Negation materialization lives in `tabling/negation.rs`** (size policy); `table_error` moved to `tabling/mod.rs`.
- **Completion gate** uses `TableManager::state()` (Complete-independent peek), since `lookup` filters to `Complete` entries.

| Component | File | Lines (est.) |
|---|---|---|
| Data types + walker | `wam/storage/stratification.rs` | ~180 (limit 300) |
| SCC/strata/report/analyze | `wam/storage/strata.rs` | ~170 (limit 300) |
| Enforcement + metadata batch helpers | `wam/storage/strata.rs` (helper fns: `strat_rule_key`, `analyze_with_candidate`, `strat_error`) | included above — keeps the `rule_store.rs` delta small (review finding 7: rule_store.rs is 266/300 lines today) |
| Enforcement + metadata call sites | `wam/storage/rule_store.rs` | edit (~15 lines: batch + analysis calls) |
| Errors | `wam/engine/error.rs` | edit (2 variants) |
| Tabled lift | `wam/tabling/evaluator.rs`, new `wam/tabling/negation.rs` | edit/new |
| Rule syntax fallback | `src/parser/parser_rule.rs` (new) | new |
| Facade | `zlf-query/src/lib.rs` (analyze_rules), `zlf-query/src/registry.rs` (unchanged) | edit |
| Tests | `crates/zlf-prolog/tests/stratification.rs`, `stratified_tabling.rs`, updated `tabling.rs`, `crates/zlf-query/tests/stratification_e2e.rs` | new/update (each ≤400) |

## Verification methods

- Unit: extraction vectors (odd/even depth, wrappers `call/once/;/->`, ground vs non-ground `call`), Tarjan/strata on small graphs, violation reporting for multiple cycles.
- Storage: atomic rejection (no record written), batch metadata pair, removal deletes pair, restart equivalence.
- WAM: non-tabled NAF unchanged; tabled negation completion gate (complete → absence; `Failed`/`Evaluating` state → error); mutation builtins still rejected in tabled bodies.
- Facade/E2E: `analyze_rules` report; the S0 negation corpus executed per entry.
- Gates: workspace fmt/size/clippy/test; S0 disabled-feature baseline unchanged.

## Task increments (strict chain)

- **S1I1 — Extraction + analysis** (risk: low): `stratification.rs`, `strata.rs`, error variants, unit tests. Verify: `cargo test -p zlf-prolog --test stratification`.
- **S1I2 — Enforcement + metadata + facade** (risk: medium; new rejections on rule writes): rule-store batching, `analyze_rules`, restart/mutation tests, e2e. Verify: stratification + rule-store + e2e suites, plus full `zlf-prolog`/`zlf-query` suites (non-ground `call` rejection surfaces loudly).
- **S1I3 — Tabled negation lift** (risk: medium; new evaluator behavior): evaluator changes + `stratified_tabling` tests + corpus execution. Verify: new suite + full gates + S0 baseline.

## Acceptance mapping

| Criterion | Verified by |
|---|---|
| 1–3. accepted/rejected NAF programs + cycle diagnostics | `stratification.rs` unit + e2e |
| 4. restart equivalence | storage tests |
| 5. tabled negation completion + absence; incomplete-state error | `stratified_tabling.rs` |
| 6. remove-then-re-add | storage/e2e tests |
| 7. S0 corpus | e2e corpus execution |
| 8. meta-call extraction + non-ground rejection | extraction unit tests |

## Risks and rollback

- **New rejections on rule writes** (non-stratified, non-ground meta-call) may surface in existing programs → loud structured diagnostics; `analyze_rules` allows pre-checking; migration note in the delivery record.
- **Tabled negation completeness gate** is new evaluator behavior → isolated behind the store-level guarantee; rollback = restore the `UNSUPPORTED` entry.
- **Analysis cost** on each rule add is O(rules+edges) → acceptable at current scale; if a profile shows it matters, cache strata with invalidation (deferred, noted).
- **Rollback overall** → revert enforcement (analysis API can remain) and restore the tabling restriction; `strat:` records are inert without the reader.
