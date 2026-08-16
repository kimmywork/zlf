---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S3 — Memory Lifecycle

## Elevator pitch

Bound the memory cost of long-running query workloads with explicit, typed limit outcomes, starting with the largest and most tractable source: the external-provider answer set materialized at a choice point.

## Current-state facts (verified against code)

- External provider answers are fully materialized into a `Vec<Vec<Term>>` at the choice point (`external_provider.rs::provider_answers` + `install_external_choices`), with no bound.
- The index provider already has `IndexAnswerLimits`/`IndexAnswerMetrics` (candidate/answer budgets, peak materialized answers); the general provider path has no equivalent.
- Proof capture (`ProofState`) is opt-in and currently unbounded.
- S0 delivered a long-running harness with a machine-readable report (wall time, peak RSS, table metrics, provider answer counts, proof nodes) and a disabled-feature baseline.

## Scope

Increment **S3a — bounded external answer materialization** (this delivery):

- A per-runtime external answer limit with a typed `ExternalAnswerLimit` error outcome (never silent truncation).
- Configurable via `WamRuntime::set_external_answer_limit`; the outcome is explicit and query-visible.

Increment **S3b — proof-node bound** (next): bound proof capture with a typed `ProofLimit` outcome.

Increment **S3c — memory metrics + stress tiers** (next): expose peak materialized answers / proof nodes through metrics and run the S0 harness against a bounded-vs-unbounded comparison.

## Non-goals

- No streaming provider cursor (that is S2b — the true streaming memory bound; S3a bounds the choice-point set and gives explicit outcomes, not early termination inside the provider scan).
- No GC, arenas, or safe points in this increment.
- No truncation-with-flag: exceeding the limit is an error, never a silently partial answer set.

## Requirements

### S3a.1 External answer limit

- `WamRuntime` carries an `external_answer_limit` (default `100_000`); `set_external_answer_limit` configures it.
- When a provider resolves more than `external_answer_limit` answers for a goal, evaluation fails with `WamError::ExternalAnswerLimit { predicate, limit }`.

## Acceptance criteria (Given/When/Then)

1. Given a runtime with `external_answer_limit = 10` and 20 stored nodes, when querying `? node(X).`, then the query fails with an `ExternalAnswerLimit` error naming `node/1` and the limit.
2. Given the same store with `external_answer_limit = 100`, then `? node(X).` returns all 20 answers.
3. Given the default limit, existing suites are unchanged (no spurious limit errors).

## Verification plan

- Unit/integration: bounded-vs-unbounded provider queries through `WamRuntime` + `StorageFactProvider`.
- Regression: full workspace gates + S0 baseline.

## Risks and rollback

- **Erroring large scans** may surface in existing workloads → the default (100 000) is high; the error is typed and actionable.
- **Rollback** → remove the check and the runtime field; no data change.
