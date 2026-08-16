# Review Feedback — S4 Design (self-performed)

## Metadata

- **Reviewer**: producer self-review (user instruction: no subagent reviews). Recorded limitation.
- **Phase reviewed**: solution-design (S4a insert-delta incremental maintenance)
- **Artifacts inspected**: S4 `requirements-v1.md`, `solution-design-v1.md`; code: `tabling/{fixpoint,delta,manager,store,evaluator,backend}.rs`, `zlf-query/src/table.rs`
- **Review date**: 2026-07-15

## Findings

1. **Correctness argument** (resolved): for monotone positive rules, an insert-only invalidation keeps all base answers valid, so seeding the semi-naive fixpoint with base + current provider facts reaches the same fixpoint as a fresh recompute. The incremental flag is only set for inserts; deletes and rule changes remove the entry (full recompute), so stale answers can never survive.
2. **Dependency granularity** (resolved): fact inserts invalidate via predicate granularity (the table reads `edge/3`, and a new edge is a new fact of that predicate), so `invalidate_facts_inserted` covers both fact-level and predicate-level dependents, and cascades table-dependents to full recompute.
3. **Metric semantics** (resolved): a fresh table records neither `delta_resumes` nor `full_recomputes`; only a stale table records one of the two.

## Verdict

**PASSED** (no critical/major). Differential oracle tests (insert delta resume, delete fallback) pass with exact metric assertions.

## Design gate decision

Proceed. S4b (delete support/provenance) remains next; it requires per-answer support counts and is explicitly deferred.
