# Delivery record v1: S3a Bounded External Answer Materialization

## Outcome

Accepted and delivered (increment S3a).

A per-runtime external answer limit (`WamRuntime::set_external_answer_limit`, default `100_000`) bounds the provider answer set materialized at a choice point and fails with a typed `WamError::ExternalAnswerLimit { name, arity, limit, count }` — never silent truncation. The limit threads into the executor at both query entry points.

Scope honesty: S3a bounds the choice-point answer set and gives an explicit outcome; it does **not** stop the provider scan early (that requires the S2b streaming cursor, which is next).

## Evidence (fresh)

- `crates/zlf-prolog/tests/bounded_provider.rs` 3/3 (typed error, high-limit success, default no-op)
- Full gates: fmt / rust-size / clippy `-D warnings` / `cargo test --workspace` exit 0 (85 suites)

## Review

Design self-reviewed (user instruction: no subagents); see `review-feedback-design-v1.md`.

## Follow-ups

- [ ] S2b: streaming provider cursor (the true memory bound; early termination inside the provider scan).
- [ ] S3b: proof-node bound with typed `ProofLimit`.
- [ ] S3c: memory metrics (peak materialized answers / proof nodes) + stress tiers.
