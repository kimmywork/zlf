# S5–S11 Detailed Design and Necessity Analysis

Companion to `plan-v1.md` slices S5–S11. Each entry records: **necessity** (observed demand vs roadmap priority), **design approach**, **dependencies**, **risks**, and a **recommendation**. These are optional modules; none ships without its own child track.

## S5 — Order-sorted types

**Necessity: low-to-medium.** Roadmap V3 lists it as a production-reliability item, but no user scenario in this repo currently demands typed predicates. The value is compile-time misuse prevention for large rule sets; untyped unification must stay the default (R11). Recommend **defer** until a rule set shows real type-drift pain.

**Design.** Versioned subtype-DAG metadata (`meta:type:...`) separate from ordinary terms; declarations `:- type(...)`. Compile-time DAG cycle detection + rule-signature diagnostics before publication. Runtime typed matching is opt-in per predicate/module; no change to canonical term identity or the global unifier. Files: `wam/metadata/types.rs`, `zlf-query/src/types.rs`, a `type/…` introspection predicate.

**Dependencies:** none (independent optional module).

**Risks:** contaminating ordinary unification with type checks; subtype-DAG cycle edge cases. Mitigation: opt-in only, separate metadata, oracle over a typed-rule corpus.

## S6 — CLP(B)

**Necessity: low.** Boolean constraint solving has no current demand; it is the foundation for CLP(FD) and a good first constraint module. Recommend **build only if CLP(FD) is wanted** (CLP(B) is S6→S7 prerequisite).

**Design.** A query-local, trailed constraint store (`ConstraintStore { variable_attributes, propagator_queue, trail_checkpoint }`). Attributed variables hook into binding; only attributed variables trigger hooks. CLP(B) subset: reified Boolean ops + propagation. Files: `wam/constraints/mod.rs`, `clpb.rs`. Enabled via the S0 `Capability::ConstraintB` flag.

**Dependencies:** S0 capability convention (delivered).

**Risks:** constraint state leaking across backtracking; hook overhead on ordinary unification. Mitigation: query-local store, trail-checkpointed, disabled-by-default with baseline.

## S7 — CLP(FD)

**Necessity: low.** Finite-domain solving (optimization/scheduling) is the only scenario that would justify the constraint stack. Recommend **defer** until a concrete FD use case appears.

**Design.** Interval/domain representation, arithmetic/comparison propagators, deterministic labeling choice points, on top of S6's store. Independent oracle (e.g. a small brute-force enumerator) for differential tests. Files: `wam/constraints/clpfd.rs`.

**Dependencies:** S6 infrastructure review.

**Risks:** propagator soundness, labeling explosion. Mitigation: small documented operator subset, bounds, oracle.

## S8 — Probabilistic proof facade

**Necessity: low.** No demand; roadmap V4 "optional". Recommend **defer**; the proof facade and limits (S3b) are the useful groundwork already in place.

**Design.** Probability metadata attaches to stable fact/rule clause ids; a facade enumerates proofs (bounded by S3b) and applies an explicit aggregation model with documented independence/duplicate-proof semantics (the parent review flagged these must be pinned first). No probabilistic state in the WAM loop. Files: `zlf-query/src/probability.rs`.

**Dependencies:** S0 proof baseline (delivered), S3b proof limits (delivered).

**Risks:** proof explosion (mitigated by S3b), unclear duplicate-proof semantics (must be decided in child requirements).

## S9 — MIL (meta-interpretive rule learning)

**Necessity: low.** A knowledge-base authoring aid; roadmap V4 "optional". Recommend **defer**; the review-queue/emit-only contract is the key safety property.

**Design.** Bounded candidate generation over metarules + examples + a background-predicate allowlist; candidates validated through ordinary WAM queries and emitted into a review queue — never auto-written to `StorageRuleStore`. Files: `zlf-query/src/mil.rs`.

**Dependencies:** S8 proof/count contracts.

**Risks:** candidate explosion (bounds required), accidental rule promotion (emit-only + explicit promotion).

## S10 — WFS (well-founded semantics)

**Necessity: low now, high if negative recursion must be three-valued.** S1 gave two-valued stratified negation; WFS adds `undefined` truth and delayed literals. This is the largest, highest-risk slice. Recommend **defer** until a real need for three-valued negation appears.

**Design.** Full SLG producer/consumer suspension, delayed negative literals, unfounded-set handling, three-valued answers (`Truth = True|False|Undefined`), and a **separately versioned** table kind (`WfsComplete`) so positive and WFS tables can never be confused. Interrupted evaluation restarts stale. Files: `wam/tabling/wfs.rs`, separately-versioned table metadata.

**Dependencies:** S1 stratification + producer/consumer tabling prerequisites (both partially delivered).

**Risks:** silent conflation of two-valued and three-valued results; suspension deadlocks. Mitigation: separate table format, differential testing against a trusted WFS implementation.

## S11 — Research spikes (closures, AC, linear logic, parallelism)

**Necessity: very low.** These are roadmap P3 "远期探索". Recommend **research spikes only** — no active-runtime changes without a separate approved slice.

- **Predicate closures** beyond `call/N`: no general closure system; `call/1..8` exists.
- **AC unification** / **linear logic**: no demand; would touch the core unifier.
- **Query-level parallelism**: deployment-level research; never kernel OR-parallel by default.
- **Persistent virtual addresses**: evidence-gated by S3 (no measured retention source yet).

## Summary recommendation

| Slice | Necessity | Recommendation |
|---|---|---|
| S5 | low-medium | defer |
| S6 | low | only if CLP(FD) wanted |
| S7 | low | defer |
| S8 | low | defer (groundwork delivered) |
| S9 | low | defer |
| S10 | low (high conditional) | defer |
| S11 | very low | spikes only |

S1–S4 remain the production-foundation slices; S5–S11 are scenario-gated optional modules. No further implementation without a concrete demand signal or a user request.
