---
status: done
scope_type: stage
created: 2026-07-15
parent_id: 2026-07-10-02-roadmap-stage9
version: 1
---

# S3 — Memory Lifecycle: Solution Design

## Goal and source requirements

Source: child `requirements-v1.md`. This delivery is increment **S3a — bounded external answer materialization**. S3b (proof-node bound) and S3c (metrics + stress tiers) follow.

## Design decisions

### D1. Limit surface — chosen

- `WamRuntime::external_answer_limit` (default `100_000`) with `set_external_answer_limit`.
- The limit is threaded into the `WamExecutor` at both query entry points (`query_all_with_facts`, `query_all_with_facts_and_proof`) via `set_external_answer_limit`.
- Enforcement lives in `external_provider.rs::provider_answers`: after `facts_for_goal` is collected and mapped, `answers.len() > limit` returns `WamError::ExternalAnswerLimit { name, arity, limit, count }`.

Rejected: truncation-with-flag (silent partial answers are unsound); a trait-wide signature change (S2b cursor work, not needed for an explicit outcome).

### D2. Outcome semantics — chosen

The limit produces an explicit, typed error — never silent truncation. The default is high enough that ordinary workloads are unaffected; the error is actionable ("provider returned N answers, exceeding limit M").

### D3. Scope honesty — recorded

S3a bounds the **choice-point answer set** and gives an explicit outcome; it does **not** stop the provider scan early (that requires the S2b streaming cursor). The memory reduction from early termination is explicitly deferred to S2b.

## Deliverable structure

| Component | File | Change |
|---|---|---|
| Error variant | `wam/engine/error.rs` | edit (`ExternalAnswerLimit`) |
| Runtime limit | `wam/runtime.rs` | edit (field + setter + wiring) |
| Executor limit | `wam/engine/executor.rs` | edit (field + setter) |
| Enforcement | `wam/engine/external_provider.rs` | edit |
| Tests | `tests/bounded_provider.rs` | new |

## Verification methods

- `tests/bounded_provider.rs`: bounded error (typed), high-limit success, default no-op.
- Full gates + S0 baseline.

## Risks and rollback

- Erroring large scans surfaces in oversized workloads → default is high; error is typed.
- Rollback: remove the check/field; no data change.
