# Delivery record v1: S4a Insert-Delta Incremental Maintenance

## Outcome

Accepted and delivered (increment S4a).

On a fact insert, directly-affected tabled tables now resume from their persisted complete answers seeded with the current provider facts (which include the insert), propagating only newly-derived answers through the existing semi-naive fixpoint — instead of recomputing from scratch. Deletes and rule changes keep the full-recompute fallback (they remove the table entry). Metrics `delta_resumes` / `full_recomputes` record the path taken.

Correctness rests on monotonicity: inserts only grow the fact set, so base answers stay valid and the seeded fixpoint reaches the same fixpoint as a fresh recompute.

## Evidence (fresh)

- `crates/zlf-prolog/tests/delta_maintenance.rs` 2/2 — insert delta resume (answers + `delta_resumes==1`) and delete fallback (`full_recomputes==1`), both oracle-equivalent.
- Full gates: fmt / rust-size / clippy `-D warnings` / `cargo test --workspace` exit 0 (86 suites).

## Review

Design self-reviewed (user instruction: no subagents); see `review-feedback-design-v1.md`.

## Follow-ups

- [ ] S4b: delete support/provenance counts (remove only unsupported answers), still full-recompute-fallbacked.
- [ ] Extend incremental to transitive table-dependents (currently those full-recompute).
