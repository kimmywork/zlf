---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S2 — Modes and Storage Cursors: Solution Design

## Goal and source requirements

Source: child `requirements-v1.md`. This delivery is increment **S2a (Modes)**; S2b (cursors) is the next delivery. Deliver mode declarations, conservative inference, three-state argument modes with origin, introspection, and the safety invariant — without changing runtime pushdown (which is already literal-only and safe).

## Design decisions

### D1. Shared mode types — chosen

New `zlf-prolog/src/wam/metadata/modes.rs` (shared by zlf-prolog and zlf-query):

```rust
pub enum ArgumentMode { In, Out, Unknown }
pub enum ModeOrigin { Declared, Inferred }
pub struct PredicateMode {
    pub predicate: PredicateKey,
    pub arguments: Vec<ArgumentMode>,
    pub origin: ModeOrigin,
}
pub fn infer_modes(rules: &[CompiledRuleArtifact]) -> BTreeMap<PredicateKey, Vec<ArgumentMode>>;
pub fn parse_mode_spec(term: &Term) -> Option<Vec<ArgumentMode>>; // atoms in/out/unknown
```

### D2. Conservative inference — chosen

`infer_modes` computes, per predicate key and argument position, `In` iff the argument is **ground** (no variables) in every clause head; otherwise `Unknown`. Inference never emits `Out`. Declared modes override per argument; undeclared arguments fall back to the inferred value.

This is sound by construction: an argument can only be reported `In` when every clause supplies a ground term for it, so no `In` can arise from a merely-possible binding.

### D3. Declarations — chosen

- Directive `:- mode(p(in, out, unknown)).`, handled by `apply_directive` (`table.rs`), persists to `meta:mode:{name}/{arity}` (bincode `Vec<ArgumentMode>`).
- Re-declaration replaces. An arity mismatch against a stored rule is a write-time error.
- `mode` is added to the reserved-name set (`fact_store.rs::is_reserved`), so stored `mode/…` facts can never shadow the directive or the `mode/3` introspection predicate.

### D4. Introspection and explain — chosen

- `IntrospectionProvider::new` gains a `modes: &[PredicateMode]` parameter; it answers `mode/3` with `(indicator, [modes...], origin-atom)` rows, built from declared-over-inferred modes.
- `explain.rs` `ArgumentMode` is replaced by the shared three-state enum; call-site bound maps to `In`, free maps to `Unknown`. `PlannedGoal` gains `origins: Vec<ModeOrigin>` (per argument: `Declared` if a declaration exists, else `Inferred`). `AccessPath` selection stays keyed on call-site `In` vs `Unknown` — unchanged logic, now type-checked against the safe enum.

### D5. Wiring — chosen

Modes are **computed fresh per query** (no cache invalidation surface): `ZlfDatabase::execute_terms` already loads rules and builds providers per query; `zlf-query/src/modes.rs` reads declared modes from storage and overlays inference, feeding the `IntrospectionProvider` and `explain`. Runtime pushdown (`facts_for_bound_goal`) is untouched.

## Deliverable structure

| Component | File | Change |
|---|---|---|
| Shared types + inference + spec parse | `zlf-prolog/src/wam/metadata/modes.rs` | new |
| Exports | `zlf-prolog/src/wam/mod.rs` | edit |
| Reserve `mode` | `zlf-prolog/src/wam/storage/fact_store.rs` | edit (CANONICAL_NAMES) |
| Introspection | `zlf-prolog/src/wam/providers/introspection.rs` | edit (constructor + `mode/3`) |
| Directive handling | `zlf-query/src/table.rs` | edit (`mode` arm) |
| Declared/inferred assembly | `zlf-query/src/modes.rs` | new |
| Wiring | `zlf-query/src/lib.rs`, `src/proof.rs` | edit (pass modes) |
| Explain | `zlf-query/src/explain.rs` | edit (3-state + origins) |
| Tests | `zlf-prolog/tests/modes.rs`, `zlf-query/tests/modes_e2e.rs`, update `query_plan.rs` | new/update |

## Verification methods

- Unit: `parse_mode_spec` vectors; `infer_modes` vectors (ground vs variable vs conflict).
- Storage: declaration persist/replace/reopen; arity-mismatch error.
- Facade: `mode/3` rows; `explain_prolog` three-state modes + origins; reserved `mode` fact rejection.
- Regression: `query_plan.rs` updated; runtime pushdown untouched (existing provider tests); full gates + S0 baseline.

## Task increments (strict chain)

- **S2I1 — Shared types + inference + reserve** (risk: low): `modes.rs`, exports, `is_reserved`, unit tests. Verify: `cargo test -p zlf-prolog --test modes`.
- **S2I2 — Declarations + introspection + explain** (risk: medium; enum rename + new directive): `modes.rs` (zlf-query), directive arm, introspection, wiring, explain, e2e tests + query_plan update. Verify: `cargo test -p zlf-query --test modes_e2e --test query_plan`, full suites.

## Acceptance mapping

| Criterion | Verified by |
|---|---|
| 1. declared mode persists + `mode/3` origin Declared | modes_e2e |
| 2–3. inference constant/conflict | `zlf-prolog/tests/modes.rs` |
| 4–5. explain safety (free vs literal bound) | `query_plan.rs` (updated) + modes_e2e |
| 6. arity-mismatch error | modes_e2e |
| 7. workspace unchanged | full gates + S0 baseline |

## Risks and rollback

- **Enum rename** (`Bound`/`Free` -> `In`/`Out`/`Unknown`) is a contained breaking change to the non-persisted explain API; update `query_plan.rs`, note in change note.
- **Unsafe inference** is excluded by the ground-only rule; any body-dataflow extension needs its own proof.
- **Rollback** → `meta:mode:` records are inert without the reader; revert the directive arm and introspection param.
